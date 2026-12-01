// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Bundle v1: `BILLIFY\x01`, then a mode byte (0 = plain, 1 = binary age scrypt).
//! The body, encrypted in its entirety in mode 1, is: JSON byte length (u32 BE),
//! database byte length (u64 BE), UTF-8 metadata JSON, database bytes, and a raw
//! 32-byte SHA-256 trailer. JSON contains exactly the six non-checksum fields;
//! an absent parent is encoded as `null`. The checksum is SHA-256 of the magic,
//! mode, and exact plaintext body bytes preceding the trailer, including both
//! lengths. Hashing the wire bytes unambiguously binds every field without
//! relying on JSON key order or reserialization. The API returns lowercase hex.
//! Plain bundles detect corruption, not intentional tampering.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use age::secrecy::SecretString;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use uuid::{Uuid, Variant, Version};

use super::AppError;

const MAGIC: &[u8; 8] = b"BILLIFY\x01";
const PLAIN: u8 = 0;
const ENCRYPTED: u8 = 1;
const MAX_METADATA: usize = 4096;
const MAX_DB: u64 = 8 * 1024 * 1024 * 1024;
const MAX_AGE_HEADER: u64 = 4096;
// Allow age's 16-byte tag per 64 KiB chunk plus framing and a final chunk.
const MAX_AGE_BODY: u64 = MAX_DB + (MAX_DB / (64 * 1024) + 2) * 16 + MAX_METADATA as u64 + 44;
// scrypt uses roughly 128 MiB here (N = 2^17, r = 8).
const SCRYPT_LOG_N: u8 = 17;

#[derive(Serialize, Deserialize, Clone, Debug, Type)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotMetadata {
    pub snapshot_id: String,
    pub parent_snapshot_id: Option<String>,
    pub device_id: String,
    pub schema_version: u32,
    pub app_version: String,
    pub checksum: String,
    pub created_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeaderMetadata {
    snapshot_id: String,
    // Unlike a bare Option field, this requires the key to be present.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    parent_snapshot_id: Option<String>,
    device_id: String,
    schema_version: u32,
    app_version: String,
    created_at: String,
}

impl HeaderMetadata {
    fn validate(&self) -> Result<(), AppError> {
        if !uuid_v7(&self.snapshot_id)
            || !uuid_v7(&self.device_id)
            || self
                .parent_snapshot_id
                .as_deref()
                .is_some_and(|id| id == self.snapshot_id || !uuid_v7(id))
            || self.schema_version == 0
            || !app_version(&self.app_version)
            || !(20..=40).contains(&self.created_at.len())
            || !self.created_at.is_ascii()
            || !matches!(self.created_at.as_bytes().get(10), Some(b'T' | b't'))
            || chrono::DateTime::parse_from_rfc3339(&self.created_at).is_err()
        {
            return Err(invalid_bundle());
        }
        Ok(())
    }

    fn with_checksum(self, checksum: String) -> SnapshotMetadata {
        SnapshotMetadata {
            snapshot_id: self.snapshot_id,
            parent_snapshot_id: self.parent_snapshot_id,
            device_id: self.device_id,
            schema_version: self.schema_version,
            app_version: self.app_version,
            checksum,
            created_at: self.created_at,
        }
    }
}

fn uuid_v7(value: &str) -> bool {
    value.len() == 36
        && Uuid::parse_str(value).is_ok_and(|id| {
            id.get_variant() == Variant::RFC4122
                && id.get_version() == Some(Version::SortRand)
                && id.hyphenated().encode_lower(&mut Uuid::encode_buffer()) == value
        })
}

fn app_version(value: &str) -> bool {
    fn number(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))
    }

    fn identifiers(s: &str, prerelease: bool) -> bool {
        s.split('.').all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && (!prerelease || !part.bytes().all(|b| b.is_ascii_digit()) || number(part))
        })
    }

    if value.len() > 128 {
        return false;
    }
    let (version, build) = value
        .split_once('+')
        .map_or((value, None), |(a, b)| (a, Some(b)));
    let (core, pre) = version
        .split_once('-')
        .map_or((version, None), |(a, b)| (a, Some(b)));
    core.split('.').count() == 3
        && core.split('.').all(number)
        && pre.is_none_or(|s| identifiers(s, true))
        && build.is_none_or(|s| identifiers(s, false))
}

fn backup_error(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

fn invalid_bundle() -> AppError {
    backup_error(
        "INVALID_BACKUP",
        "The backup is malformed, corrupted, or exceeds format limits.",
    )
}

fn bundle_read_error(_: io::Error) -> AppError {
    invalid_bundle()
}

fn bundle_write_error(_: io::Error) -> AppError {
    AppError::internal("write_backup_bundle")
}

fn restore_write_error(_: io::Error) -> AppError {
    AppError::internal("write_restored_snapshot")
}

fn source_error(_: io::Error) -> AppError {
    AppError::internal("read_backup_snapshot")
}

/// Stream a caller-owned, immutable snapshot file. The supplied checksum is
/// ignored. On failure the output may be incomplete and must be discarded.
pub(crate) fn write_bundle(
    source_db: &Path,
    mut output: impl Write,
    metadata: SnapshotMetadata,
    password: Option<&SecretString>,
) -> Result<SnapshotMetadata, AppError> {
    let header = HeaderMetadata {
        snapshot_id: metadata.snapshot_id,
        parent_snapshot_id: metadata.parent_snapshot_id,
        device_id: metadata.device_id,
        schema_version: metadata.schema_version,
        app_version: metadata.app_version,
        created_at: metadata.created_at,
    };
    header.validate()?;
    let json = serde_json::to_vec(&header).map_err(|_| invalid_bundle())?;
    let mut db = File::open(source_db).map_err(source_error)?;
    let info = db.metadata().map_err(source_error)?;
    let db_len = info.len();
    if !info.is_file() || !(1..=MAX_DB).contains(&db_len) || json.len() > MAX_METADATA {
        return Err(invalid_bundle());
    }

    let mode = if password.is_some() { ENCRYPTED } else { PLAIN };
    output.write_all(MAGIC).map_err(bundle_write_error)?;
    output.write_all(&[mode]).map_err(bundle_write_error)?;
    let write_body = |db: &mut File, out: &mut dyn Write| -> Result<_, AppError> {
        let lengths = encode_lengths(json.len(), db_len);
        let mut hash = body_hash(mode, &lengths, &json);
        out.write_all(&lengths).map_err(bundle_write_error)?;
        out.write_all(&json).map_err(bundle_write_error)?;
        copy_payload(db, out, db_len, &mut hash, source_error, bundle_write_error)?;
        if !at_eof(db).map_err(source_error)? {
            return Err(AppError::internal("backup_snapshot_size_changed"));
        }
        let digest = hash.finalize();
        out.write_all(&digest).map_err(bundle_write_error)?;
        Ok(format!("{digest:x}"))
    };
    let checksum = if let Some(password) = password {
        let mut recipient = age::scrypt::Recipient::new(password.clone());
        recipient.set_work_factor(SCRYPT_LOG_N);
        let encryptor =
            age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
                .map_err(|_| AppError::internal("initialize_backup_encryption"))?;
        let mut encrypted = encryptor
            .wrap_output(&mut output)
            .map_err(bundle_write_error)?;
        let checksum = write_body(&mut db, &mut encrypted)?;
        encrypted.finish().map_err(bundle_write_error)?;
        checksum
    } else {
        write_body(&mut db, &mut output)?
    };
    output.flush().map_err(bundle_write_error)?;
    Ok(header.with_checksum(checksum))
}

/// Decode into caller-owned staging, never into a live database. The caller
/// must discard staging on *any* error. A supplied passphrase requires an
/// encrypted bundle. SQLite-level integrity and schema checks belong to the caller.
pub(crate) fn read_bundle(
    mut input: impl Read,
    mut destination: impl Write,
    password: Option<&SecretString>,
    max_schema: u32,
) -> Result<SnapshotMetadata, AppError> {
    let mut prefix = [0; MAGIC.len() + 1];
    input.read_exact(&mut prefix).map_err(bundle_read_error)?;
    if &prefix[..MAGIC.len()] != MAGIC {
        return Err(invalid_bundle());
    }

    let metadata = match (prefix[MAGIC.len()], password) {
        (PLAIN, None) => read_body(&mut input, &mut destination, PLAIN, max_schema)?,
        (ENCRYPTED, Some(password)) => {
            let budget = Cell::new(MAX_AGE_HEADER);
            let limited = BudgetReader {
                input: &mut input,
                budget: &budget,
            };
            let decryptor = age::Decryptor::new(limited).map_err(|_| invalid_bundle())?;
            if !decryptor.is_scrypt() {
                return Err(invalid_bundle());
            }
            budget.set(MAX_AGE_BODY);
            let mut identity = age::scrypt::Identity::new(password.clone());
            identity.set_max_work_factor(SCRYPT_LOG_N);
            let mut decrypted = decryptor
                .decrypt(std::iter::once(&identity as &dyn age::Identity))
                .map_err(|error| match error {
                    age::DecryptError::ExcessiveWork { .. } => invalid_bundle(),
                    _ => backup_error(
                        "BACKUP_DECRYPT_FAILED",
                        "The passphrase is incorrect or the backup is damaged.",
                    ),
                })?;
            let metadata = read_body(&mut decrypted, &mut destination, ENCRYPTED, max_schema)?;
            drop(decrypted);
            if !at_eof(&mut input).map_err(bundle_read_error)? {
                return Err(invalid_bundle());
            }
            metadata
        }
        (ENCRYPTED, None) => {
            return Err(backup_error(
                "BACKUP_PASSWORD_REQUIRED",
                "This backup requires a passphrase.",
            ));
        }
        (PLAIN, Some(_)) => {
            return Err(backup_error(
                "BACKUP_NOT_ENCRYPTED",
                "This backup is not encrypted.",
            ));
        }
        _ => return Err(invalid_bundle()),
    };
    destination.flush().map_err(restore_write_error)?;
    Ok(metadata)
}

fn read_body(
    input: &mut impl Read,
    destination: &mut impl Write,
    mode: u8,
    max_schema: u32,
) -> Result<SnapshotMetadata, AppError> {
    let mut lengths = [0; 12];
    input.read_exact(&mut lengths).map_err(bundle_read_error)?;
    let json_len = u32::from_be_bytes(lengths[..4].try_into().unwrap()) as usize;
    let db_len = u64::from_be_bytes(lengths[4..].try_into().unwrap());
    if !(1..=MAX_METADATA).contains(&json_len) || !(1..=MAX_DB).contains(&db_len) {
        return Err(invalid_bundle());
    }
    let mut json = vec![0; json_len];
    input.read_exact(&mut json).map_err(bundle_read_error)?;
    let header: HeaderMetadata = serde_json::from_slice(&json).map_err(|_| invalid_bundle())?;
    header.validate()?;
    if header.schema_version > max_schema {
        return Err(backup_error(
            "BACKUP_SCHEMA_TOO_NEW",
            "This backup requires a newer version of Billify.",
        ));
    }

    let mut hash = body_hash(mode, &lengths, &json);
    copy_payload(
        input,
        destination,
        db_len,
        &mut hash,
        bundle_read_error,
        restore_write_error,
    )?;
    let mut trailer = [0; 32];
    input.read_exact(&mut trailer).map_err(bundle_read_error)?;
    let digest = hash.finalize();
    // A nonempty read distinguishes a clean EOF from age reporting missing
    // final authentication or extra ciphertext on a chunk boundary.
    if digest[..] != trailer || !at_eof(input).map_err(bundle_read_error)? {
        return Err(invalid_bundle());
    }
    Ok(header.with_checksum(format!("{digest:x}")))
}

fn encode_lengths(json_len: usize, db_len: u64) -> [u8; 12] {
    let mut lengths = [0; 12];
    lengths[..4].copy_from_slice(&(json_len as u32).to_be_bytes());
    lengths[4..].copy_from_slice(&db_len.to_be_bytes());
    lengths
}

fn body_hash(mode: u8, lengths: &[u8; 12], json: &[u8]) -> Sha256 {
    let mut hash = Sha256::new();
    hash.update(MAGIC);
    hash.update([mode]);
    hash.update(lengths);
    hash.update(json);
    hash
}

fn copy_payload(
    input: &mut impl Read,
    output: &mut (impl Write + ?Sized),
    mut len: u64,
    hash: &mut Sha256,
    read_error: fn(io::Error) -> AppError,
    write_error: fn(io::Error) -> AppError,
) -> Result<(), AppError> {
    let mut buffer = [0; 64 * 1024];
    while len != 0 {
        let count = len.min(buffer.len() as u64) as usize;
        let chunk = &mut buffer[..count];
        input.read_exact(chunk).map_err(read_error)?;
        hash.update(&*chunk);
        output.write_all(chunk).map_err(write_error)?;
        len -= count as u64;
    }
    Ok(())
}

fn at_eof(input: &mut impl Read) -> io::Result<bool> {
    loop {
        match input.read(&mut [0]) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => return result.map(|n| n == 0),
        }
    }
}

struct BudgetReader<'a, R> {
    input: &'a mut R,
    budget: &'a Cell<u64>,
}

impl<R: Read> Read for BudgetReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self.budget.get();
        if remaining == 0 && !buf.is_empty() {
            // Never let an artificial limit masquerade as authenticated EOF.
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Age input limit exceeded",
            ));
        }
        let limit = remaining.min(buf.len() as u64) as usize;
        let count = self.input.read(&mut buf[..limit])?;
        self.budget.set(remaining - count as u64);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> SnapshotMetadata {
        SnapshotMetadata {
            snapshot_id: Uuid::now_v7().to_string(),
            parent_snapshot_id: Some(Uuid::now_v7().to_string()),
            device_id: Uuid::now_v7().to_string(),
            schema_version: 9,
            app_version: "0.1.0-rc.1+test".into(),
            checksum: "ignored caller checksum".into(),
            created_at: "2026-12-01T10:20:30.123+00:00".into(),
        }
    }

    fn bundle(
        data: &[u8],
        metadata: SnapshotMetadata,
        password: Option<&SecretString>,
    ) -> (Vec<u8>, SnapshotMetadata) {
        let mut db = tempfile::NamedTempFile::new().unwrap();
        db.write_all(data).unwrap();
        let mut encoded = Vec::new();
        let written = write_bundle(db.path(), &mut encoded, metadata, password).unwrap();
        (encoded, written)
    }

    #[test]
    fn plain_round_trip_and_detects_corruption() {
        let data = vec![0xA5; 128 * 1024 + 13];
        let (encoded, written) = bundle(&data, metadata(), None);
        let mut restored = Vec::new();
        let read = read_bundle(&encoded[..], &mut restored, None, 9).unwrap();
        assert_eq!(restored, data);
        assert_eq!(
            serde_json::to_value(read).unwrap(),
            serde_json::to_value(&written).unwrap()
        );
        assert_eq!(
            written.checksum,
            format!("{:x}", Sha256::digest(&encoded[..encoded.len() - 32]))
        );

        let mut changed_metadata = encoded.clone();
        let version = changed_metadata
            .windows(6)
            .position(|s| s == b"0.1.0-")
            .unwrap();
        changed_metadata[version] = b'1';
        let mut changed_payload = encoded.clone();
        let last_payload_byte = changed_payload.len() - 33;
        changed_payload[last_payload_byte] ^= 1;
        let mut extra_byte = encoded.clone();
        extra_byte.push(0);
        for bad in [
            &changed_metadata[..],
            &changed_payload,
            &extra_byte,
            &encoded[..encoded.len() - 1],
        ] {
            assert_eq!(
                read_bundle(bad, io::sink(), None, 9).unwrap_err().code,
                "INVALID_BACKUP"
            );
        }
    }

    #[test]
    fn rejects_newer_schema_before_consuming_payload() {
        let (encoded, _) = bundle(b"payload", metadata(), None);
        let mut header_only = &encoded[..encoded.len() - 32 - b"payload".len()];
        let mut destination = Vec::new();
        let error = read_bundle(&mut header_only, &mut destination, None, 8).unwrap_err();
        assert_eq!(error.code, "BACKUP_SCHEMA_TOO_NEW");
        assert!(destination.is_empty());
    }

    #[test]
    fn rejects_malformed_or_oversized_headers() {
        let (encoded, _) = bundle(b"payload", metadata(), None);
        let mut too_large = encoded.clone();
        too_large[9..13].copy_from_slice(&(MAX_METADATA as u32 + 1).to_be_bytes());
        let mut huge_db = encoded.clone();
        huge_db[13..21].copy_from_slice(&(MAX_DB + 1).to_be_bytes());

        let mut json: serde_json::Value =
            serde_json::from_slice(&encoded[21..encoded.len() - 32 - b"payload".len()]).unwrap();
        json.as_object_mut().unwrap().remove("parent_snapshot_id");
        let json = serde_json::to_vec(&json).unwrap();
        let mut missing_parent = encoded[..9].to_vec();
        missing_parent.extend_from_slice(&encode_lengths(json.len(), b"payload".len() as u64));
        missing_parent.extend_from_slice(&json);
        missing_parent.extend_from_slice(b"payload");
        let digest = Sha256::digest(&missing_parent);
        missing_parent.extend_from_slice(&digest);

        for bad in [&too_large[..], &huge_db, &missing_parent] {
            let mut destination = Vec::new();
            assert_eq!(
                read_bundle(bad, &mut destination, None, 9)
                    .unwrap_err()
                    .code,
                "INVALID_BACKUP"
            );
            assert!(destination.is_empty());
        }

        let mut invalid = metadata();
        invalid.snapshot_id = "0184fc14-75a7-7a22-9abd-0ba4a1c00c23".to_ascii_uppercase();
        let mut out = Vec::new();
        let mut db = tempfile::NamedTempFile::new().unwrap();
        db.write_all(b"payload").unwrap();
        assert_eq!(
            write_bundle(db.path(), &mut out, invalid, None)
                .unwrap_err()
                .code,
            "INVALID_BACKUP"
        );
        assert!(out.is_empty());
    }

    #[test]
    fn encrypted_round_trip_and_detects_wrong_passphrase_or_bad_ending() {
        let password = SecretString::from("correct passphrase");
        let wrong = SecretString::from("incorrect passphrase");
        let meta = metadata();
        let (plain, _) = bundle(b"x", meta.clone(), None);
        // Make the encrypted body end exactly on an age chunk boundary.
        let data = vec![0xA5; 2 * 64 * 1024 - (plain.len() - MAGIC.len() - 2)];
        let (encoded, written) = bundle(&data, meta, Some(&password));
        assert!(
            !encoded
                .windows(written.snapshot_id.len())
                .any(|s| s == written.snapshot_id.as_bytes())
        );
        let mut restored = Vec::new();
        let read = read_bundle(&encoded[..], &mut restored, Some(&password), 9).unwrap();
        assert_eq!(read.checksum, written.checksum);
        assert_eq!(restored, data);
        assert_eq!(
            read_bundle(&encoded[..], io::sink(), None, 9)
                .unwrap_err()
                .code,
            "BACKUP_PASSWORD_REQUIRED"
        );
        assert_eq!(
            read_bundle(&encoded[..], io::sink(), Some(&wrong), 9)
                .unwrap_err()
                .code,
            "BACKUP_DECRYPT_FAILED"
        );

        let mut trailing = encoded.clone();
        trailing.push(0);
        for bad in [&trailing[..], &encoded[..encoded.len() - 1]] {
            assert_eq!(
                read_bundle(bad, io::sink(), Some(&password), 9)
                    .unwrap_err()
                    .code,
                "INVALID_BACKUP"
            );
        }
    }

    #[test]
    fn rejects_excessive_age_work_factor() {
        // A well-formed age header requesting N = 2^63, with dummy key material.
        let mut input = MAGIC.to_vec();
        input.push(ENCRYPTED);
        input.extend_from_slice(b"age-encryption.org/v1\n-> scrypt AAAAAAAAAAAAAAAAAAAAAA 63\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n--- AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n");
        input.extend_from_slice(&[0; 16]);
        let password = SecretString::from("passphrase");
        assert_eq!(
            read_bundle(&input[..], io::sink(), Some(&password), 9)
                .unwrap_err()
                .code,
            "INVALID_BACKUP"
        );
    }
}
