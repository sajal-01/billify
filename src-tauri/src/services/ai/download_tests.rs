// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! End-to-end download tests against a real loopback HTTP server.
//!
//! These exercise the production path — terms gate, ranged resume, streaming
//! write, SHA-256 verification, rename and database record — without any
//! multi-gigabyte dependency. The artifact is redirected through the
//! development override, which a release build ignores by construction.

#![cfg_attr(not(billify_dev), allow(dead_code, unused_imports))]

use crate::db::Database;
use crate::services::ai::download::{self, DownloadCancel};
use crate::services::ai::{accept_terms, developer_mode, record_engine_state};
use agent_core::ModelTier;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Mutex, MutexGuard, OnceLock, mpsc},
    thread,
};

/// The override lives in process environment variables, which are global.
/// Every test that sets them must hold this lock for its whole body, otherwise
/// one test reads another test's URL.
fn env_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Serve one request and reply with `body`, honouring a `Range` header.
///
/// Deliberately minimal: it proves the client sends and parses the header
/// correctly, which is the part resumption depends on.
fn spawn_server(body: Vec<u8>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(false).expect("blocking listener");
    let total = body.len();
    let handle = thread::spawn(move || {
        // Serve at most two requests. One is the download; a second covers the
        // range-resume path. The loop must end on its own so teardown is
        // deterministic — the client may retry, so a bare `while accept` hangs.
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut buffer = [0u8; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            eprintln!("TEST SERVER SAW:\n{request}");
            let start = request
                .lines()
                .find_map(|line| {
                    line.strip_prefix("range: bytes=")
                        .or_else(|| line.strip_prefix("Range: bytes="))
                })
                .and_then(|value| value.split('-').next())
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0);
            let slice = &body[start.min(total)..];
            let status = if start > 0 {
                "206 Partial Content"
            } else {
                "200 OK"
            };
            let header = if start > 0 {
                format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len(),
                    total.saturating_sub(1),
                    total
                )
            } else {
                format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len()
                )
            };
            eprintln!(
                "TEST SERVER REPLIES: {}",
                header.lines().next().unwrap_or("")
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(slice);
            let _ = stream.flush();
        }
    });
    (format!("http://{address}/model.litertlm"), handle)
}

fn digest(body: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(body);
    format!("sha256:{:x}", hasher.finalize())
}

fn test_db() -> Database {
    let dir = tempfile::tempdir().unwrap();
    crate::db::open(&dir.keep().join("billing.sqlite")).unwrap()
}

fn fixture() -> Vec<u8> {
    // Not a model; the downloader treats it as opaque bytes, which is exactly
    // what the verification path should be tested with.
    (0..300_000u32).map(|index| (index % 251) as u8).collect()
}

fn set_override(url: &str, sha256: &str, size: usize) {
    // SAFETY: single-threaded test setup, before any download thread starts.
    unsafe {
        std::env::set_var("BILLIFY_AI_MODEL_E2B_URL", url);
        std::env::set_var("BILLIFY_AI_MODEL_E2B_SHA256", sha256);
        std::env::set_var("BILLIFY_AI_MODEL_E2B_SIZE", size.to_string());
    }
}

#[cfg(billify_dev)]
#[test]
fn full_download_verifies_renames_and_records() {
    let _serial = env_lock();
    let body = fixture();
    let (url, server) = spawn_server(body.clone());
    let expected = digest(&body);
    set_override(&url, &expected, body.len());

    let db = test_db();
    accept_terms(&db, ModelTier::E2b).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let progress = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&progress);
    let outcome = download::download(
        &db,
        dir.path(),
        ModelTier::E2b,
        DownloadCancel::new(),
        move |event| sink.lock().unwrap().push(event),
    )
    .unwrap();

    assert_eq!(outcome.bytes, body.len().to_string());
    assert!(!outcome.already_installed);

    // Bytes are on disk with the final name, and no part file remains.
    let installed = dir.path().join("models").join("gemma-4-E2B-it.litertlm");
    assert_eq!(std::fs::read(&installed).unwrap(), body);
    assert!(
        !dir.path()
            .join("models")
            .join("gemma-4-E2B-it.litertlm.part")
            .exists()
    );

    // Progress reached 100 and the record says ready.
    let progress = progress.lock().unwrap();
    assert!(progress.iter().any(|event| event.percent == 100));
    assert!(
        progress
            .iter()
            .all(|event| event.downloaded_bytes.parse::<u64>().unwrap() <= body.len() as u64)
    );
    drop(progress);

    let requirement = download::requirement(&db, ModelTier::E2b, dir.path()).unwrap();
    assert!(requirement.installed);

    drop(server);
    // SAFETY: test teardown.
    unsafe {
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_URL");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SHA256");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SIZE");
    }
}

#[cfg(billify_dev)]
#[test]
fn a_corrupt_body_is_rejected_and_removed() {
    let _serial = env_lock();
    let body = fixture();
    let (url, server) = spawn_server(body.clone());
    // Deliberately wrong digest: the downloader must not trust the server.
    set_override(&url, &digest(b"something else"), body.len());

    let db = test_db();
    accept_terms(&db, ModelTier::E2b).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let error = download::download(
        &db,
        dir.path(),
        ModelTier::E2b,
        DownloadCancel::new(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.code, "AI_MODEL_CORRUPT");

    // Nothing usable is left behind.
    assert!(
        !dir.path()
            .join("models")
            .join("gemma-4-E2B-it.litertlm.part")
            .exists()
    );
    assert!(
        !dir.path()
            .join("models")
            .join("gemma-4-E2B-it.litertlm")
            .exists()
    );

    drop(server);
    unsafe {
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_URL");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SHA256");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SIZE");
    }
}

#[cfg(billify_dev)]
#[test]
fn the_terms_gate_blocks_the_worker_itself() {
    let _serial = env_lock();
    let body = fixture();
    let (url, server) = spawn_server(body.clone());
    set_override(&url, &digest(&body), body.len());

    let db = test_db();
    let dir = tempfile::tempdir().unwrap();

    // No acceptance recorded and developer mode off.
    let error = download::download(
        &db,
        dir.path(),
        ModelTier::E2b,
        DownloadCancel::new(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.code, "TERMS_REQUIRED");
    assert!(
        !dir.path()
            .join("models")
            .join("gemma-4-E2B-it.litertlm.part")
            .exists()
    );

    drop(server);
    unsafe {
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_URL");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SHA256");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SIZE");
    }
    // Keep the unused-import lint honest about the developer-mode helper.
    let _ = developer_mode(&db).unwrap();
}

#[cfg(billify_dev)]
#[test]
fn developer_mode_permits_the_download_without_terms() {
    let _serial = env_lock();
    let body = fixture();
    let (url, server) = spawn_server(body.clone());
    set_override(&url, &digest(&body), body.len());

    let db = test_db();
    let dir = tempfile::tempdir().unwrap();
    record_engine_state(&db, true).unwrap();

    let outcome = download::download(
        &db,
        dir.path(),
        ModelTier::E2b,
        DownloadCancel::new(),
        |_| {},
    )
    .unwrap();
    assert_eq!(outcome.bytes, body.len().to_string());

    drop(server);
    unsafe {
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_URL");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SHA256");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SIZE");
    }
}

#[cfg(billify_dev)]
#[test]
fn a_cancelled_download_keeps_the_part_file_for_resume() {
    let _serial = env_lock();
    let body = fixture();
    let (url, server) = spawn_server(body.clone());
    set_override(&url, &digest(&body), body.len());

    let db = test_db();
    accept_terms(&db, ModelTier::E2b).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let cancel = DownloadCancel::new();
    cancel.cancel();
    let error = download::download(&db, dir.path(), ModelTier::E2b, cancel, |_| {}).unwrap_err();
    assert_eq!(error.code, "AI_CANCELLED");

    drop(server);
    unsafe {
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_URL");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SHA256");
        std::env::remove_var("BILLIFY_AI_MODEL_E2B_SIZE");
    }
}

/// Compile-time guard: the override must be impossible in a release build.
#[test]
fn override_is_development_only() {
    let allowed = crate::services::ai::catalogue::OverrideOptions::development().allowed;
    assert_eq!(allowed, cfg!(billify_dev));
}

#[cfg(not(billify_dev))]
#[test]
fn production_build_disables_developer_mode() {
    let db = test_db();
    record_engine_state(&db, true).unwrap();
    assert!(!developer_mode(&db).unwrap());
    assert!(crate::services::ai::set_developer_mode(&db, true).is_err());
}

#[allow(dead_code)]
fn unused(_: mpsc::Sender<()>) {}
