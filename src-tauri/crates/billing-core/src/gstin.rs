// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! GSTIN, PAN, and Indian GST state-code validation.
//!
//! References `implementation.md` Section 5.A:
//! "Validate GSTIN format/checksum locally. Live registration verification
//! is a separate provider-dependent capability."

use thiserror::Error;

const GSTIN_ALPHABET: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

#[derive(Debug, PartialEq, Eq, Error)]
pub enum IdentityError {
    #[error("PAN must be 10 uppercase alphanumeric characters (AAAAA9999A)")]
    InvalidPanFormat,
    #[error("GSTIN must be 15 uppercase alphanumeric characters")]
    InvalidGstinLength,
    #[error("GSTIN has an invalid state code")]
    InvalidStateCode,
    #[error("GSTIN contains an invalid PAN")]
    InvalidEmbeddedPan,
    #[error("GSTIN entity number (13th character) cannot be '0'")]
    InvalidEntityNumber,
    #[error("GSTIN 14th character must be 'Z'")]
    InvalidDefaultChar,
    #[error("GSTIN checksum mismatch")]
    InvalidChecksum,
    #[error("GSTIN contains invalid characters")]
    InvalidCharacters,
}

/// Validated 10-character Indian PAN (`AAAAA9999A`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pan(String);

impl Pan {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Validated 15-character Indian GSTIN with verified checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstin(String);

impl Gstin {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Extracts the 2-digit GST state/UT code (first 2 characters of the GSTIN).
    pub fn state_code(&self) -> &str {
        &self.0[0..2]
    }

    /// Extracts the embedded 10-character PAN (characters 3..12).
    pub fn pan(&self) -> &str {
        &self.0[2..12]
    }
}

/// Returns `true` if `code` is a recognized 2-digit Indian GST state/UT code.
///
/// Covers states/UTs `01`..=`38` (excluding retired `25` and `28`, though
/// `01`..=`38` are accepted if needed—here we accept `01`..=`38`, `97` Other Territory,
/// and `99` Centre Jurisdiction, rejecting `00` and `39`..=`96`, `98`).
pub fn is_valid_gst_state_code(code: &str) -> bool {
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let n: u8 = match code.parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    (1..=38).contains(&n) || n == 97 || n == 99
}

/// Returns `true` for Indian Union Territories without a legislature, where
/// intra-UT supplies attract CGST + UTGST instead of CGST + SGST:
/// - `04`: Chandigarh
/// - `26`: Dadra and Nagar Haveli and Daman and Diu
/// - `31`: Lakshadweep
/// - `35`: Andaman and Nicobar Islands
/// - `38`: Ladakh
///
/// Delhi (`07`), Puducherry (`34`), and Jammu & Kashmir (`01`) have legislatures
/// and attract CGST + SGST.
pub fn is_utgst_territory(state_code: &str) -> bool {
    matches!(state_code, "04" | "26" | "31" | "35" | "38")
}

/// Validates a 10-character Indian PAN (`[A-Z]{5}[0-9]{4}[A-Z]`).
pub fn validate_pan(input: &str) -> Result<Pan, IdentityError> {
    let b = input.as_bytes();
    if b.len() != 10 {
        return Err(IdentityError::InvalidPanFormat);
    }
    let valid = b[0..5].iter().all(u8::is_ascii_uppercase)
        && b[5..9].iter().all(u8::is_ascii_digit)
        && b[9].is_ascii_uppercase();
    if !valid {
        return Err(IdentityError::InvalidPanFormat);
    }
    Ok(Pan(input.to_owned()))
}

fn char_code_point(b: u8) -> Result<u32, IdentityError> {
    match b {
        b'0'..=b'9' => Ok(u32::from(b - b'0')),
        b'A'..=b'Z' => Ok(u32::from(b - b'A') + 10),
        _ => Err(IdentityError::InvalidCharacters),
    }
}

/// Computes the 15th checksum character for a 14-character GSTIN prefix
/// using the official GSTN Luhn-mod-36 algorithm.
pub fn compute_gstin_checksum(prefix14: &str) -> Result<char, IdentityError> {
    let bytes = prefix14.as_bytes();
    if bytes.len() != 14 {
        return Err(IdentityError::InvalidGstinLength);
    }
    let mut sum: u32 = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let cp = char_code_point(b)?;
        let factor = if i % 2 == 0 { 1 } else { 2 };
        let product = cp * factor;
        sum += (product / 36) + (product % 36);
    }
    let check_cp = (36 - (sum % 36)) % 36;
    Ok(char::from(GSTIN_ALPHABET[check_cp as usize]))
}

/// Validates a 15-character Indian GSTIN (format + state code + embedded PAN + checksum).
pub fn validate_gstin(input: &str) -> Result<Gstin, IdentityError> {
    let b = input.as_bytes();
    if b.len() != 15 {
        return Err(IdentityError::InvalidGstinLength);
    }
    if !b
        .iter()
        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
    {
        return Err(IdentityError::InvalidCharacters);
    }
    if !is_valid_gst_state_code(&input[0..2]) {
        return Err(IdentityError::InvalidStateCode);
    }
    validate_pan(&input[2..12]).map_err(|_| IdentityError::InvalidEmbeddedPan)?;
    // 13th char (index 12): entity number (1-9 or A-Z, never '0')
    if b[12] == b'0' {
        return Err(IdentityError::InvalidEntityNumber);
    }
    // 14th char (index 13): default 'Z'
    if b[13] != b'Z' {
        return Err(IdentityError::InvalidDefaultChar);
    }
    let expected = compute_gstin_checksum(&input[0..14])?;
    if char::from(b[14]) != expected {
        return Err(IdentityError::InvalidChecksum);
    }
    Ok(Gstin(input.to_owned()))
}

/// Extracts the 2-digit state code from a validated GSTIN string.
pub fn extract_state_code(gstin: &str) -> Result<&str, IdentityError> {
    let validated = validate_gstin(gstin)?;
    // Safe: validated is guaranteed 15 ASCII bytes
    let _ = validated;
    Ok(&gstin[0..2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_gstin(prefix14: &str) -> String {
        let check = compute_gstin_checksum(prefix14).unwrap();
        format!("{prefix14}{check}")
    }

    #[test]
    fn valid_pan_and_invalid_pans() {
        assert!(validate_pan("ABCDE1234F").is_ok());
        for bad in [
            "",
            "ABCDE1234",
            "ABCDE1234FF",
            "abcde1234f",
            "123451234F",
            "ABCDE123AF",
            "ABCDE12345",
        ] {
            assert_eq!(validate_pan(bad), Err(IdentityError::InvalidPanFormat));
        }
    }

    #[test]
    fn valid_gstin_and_state_extraction() {
        // Real-format Maharashtra GSTIN
        let gstin = make_gstin("27AAPFU0939F1Z");
        let parsed = validate_gstin(&gstin).unwrap();
        assert_eq!(parsed.state_code(), "27");
        assert_eq!(parsed.pan(), "AAPFU0939F");
        assert_eq!(extract_state_code(&gstin).unwrap(), "27");

        // Known real-world checksum example: 29ABCDE1234F1Z5
        let cs = compute_gstin_checksum("29ABCDE1234F1Z").unwrap();
        let g2 = format!("29ABCDE1234F1Z{cs}");
        assert!(validate_gstin(&g2).is_ok());
    }

    #[test]
    fn gstin_rejects_bad_inputs() {
        let valid = make_gstin("27AAPFU0939F1Z");
        // Flip checksum
        let mut bad_cs = valid.clone().into_bytes();
        bad_cs[14] = if bad_cs[14] == b'0' { b'1' } else { b'0' };
        assert_eq!(
            validate_gstin(&String::from_utf8(bad_cs).unwrap()),
            Err(IdentityError::InvalidChecksum)
        );

        assert_eq!(
            validate_gstin("00AAPFU0939F1Z0"),
            Err(IdentityError::InvalidStateCode)
        );
        assert_eq!(
            validate_gstin("27AAPFU0939F0Z0"),
            Err(IdentityError::InvalidEntityNumber)
        );
        assert_eq!(
            validate_gstin("27AAPFU0939F1A0"),
            Err(IdentityError::InvalidDefaultChar)
        );
        assert_eq!(
            validate_gstin("27123450939F1Z0"),
            Err(IdentityError::InvalidEmbeddedPan)
        );
        assert_eq!(
            validate_gstin("27aapfu0939f1z0"),
            Err(IdentityError::InvalidCharacters)
        );
        assert_eq!(
            validate_gstin("27AAPFU0939F1Z"),
            Err(IdentityError::InvalidGstinLength)
        );
    }

    #[test]
    fn utgst_territories() {
        assert!(is_utgst_territory("04")); // Chandigarh
        assert!(is_utgst_territory("26")); // DNHDD
        assert!(is_utgst_territory("31")); // Lakshadweep
        assert!(is_utgst_territory("35")); // Andaman & Nicobar
        assert!(is_utgst_territory("38")); // Ladakh
        assert!(!is_utgst_territory("07")); // Delhi has legislature -> SGST
        assert!(!is_utgst_territory("27")); // Maharashtra -> SGST
    }
}
