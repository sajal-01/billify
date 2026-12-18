// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! OS keychain storage for the optional GSTIN lookup provider API key (G01).
//! On Windows this uses the Windows Credential Manager (generic credentials,
//! local machine persistence). The key is never stored in SQLite or logged.

use crate::services::AppError;

fn keychain_error() -> AppError {
    AppError {
        code: "KEYCHAIN_UNAVAILABLE".into(),
        message: "The OS keychain could not be accessed.".into(),
        fields: None,
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn target_name(service: &str, account: &str) -> String {
        format!("billify:{service}:{account}")
    }

    pub fn store(service: &str, account: &str, secret: &str) -> Result<(), AppError> {
        let target = wide(&target_name(service, account));
        let user = wide(account);
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_ptr() as *mut u16,
            Comment: std::ptr::null_mut(),
            LastWritten: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            CredentialBlobSize: u32::try_from(blob.len()).map_err(|_| keychain_error())?,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_ptr() as *mut u16,
        };
        // SAFETY: pointers reference live buffers for the duration of the call.
        let ok = unsafe { CredWriteW(&cred, 0) };
        for byte in blob.iter_mut() {
            *byte = 0;
        }
        if ok == 0 {
            Err(keychain_error())
        } else {
            Ok(())
        }
    }

    pub fn read(service: &str, account: &str) -> Result<Option<String>, AppError> {
        let target = wide(&target_name(service, account));
        let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `ptr` is a valid out pointer freed with CredFree below.
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
        if ok == 0 || ptr.is_null() {
            return Ok(None);
        }
        // SAFETY: CredReadW returned a valid CREDENTIALW allocation.
        let credential = unsafe { &*ptr };
        let value = if credential.CredentialBlob.is_null() || credential.CredentialBlobSize == 0 {
            String::new()
        } else {
            // SAFETY: the blob has CredentialBlobSize bytes.
            let slice = unsafe {
                std::slice::from_raw_parts(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                )
            };
            String::from_utf8_lossy(slice).into_owned()
        };
        // SAFETY: buffer returned by CredReadW must be released with CredFree.
        unsafe { CredFree(ptr as *const core::ffi::c_void) };
        Ok(Some(value))
    }

    pub fn delete(service: &str, account: &str) -> Result<(), AppError> {
        let target = wide(&target_name(service, account));
        // SAFETY: target is a valid NUL-terminated wide string.
        unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    fn unsupported() -> AppError {
        AppError {
            code: "KEYCHAIN_UNAVAILABLE".into(),
            message: "The OS keychain is not available in this build.".into(),
            fields: None,
        }
    }

    pub fn store(_service: &str, _account: &str, _secret: &str) -> Result<(), AppError> {
        Err(unsupported())
    }

    pub fn read(_service: &str, _account: &str) -> Result<Option<String>, AppError> {
        Err(unsupported())
    }

    pub fn delete(_service: &str, _account: &str) -> Result<(), AppError> {
        Err(unsupported())
    }
}

pub fn store_secret(service: &str, account: &str, secret: &str) -> Result<(), AppError> {
    if secret.is_empty() {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "The API key cannot be empty.".into(),
            fields: None,
        });
    }
    platform::store(service, account, secret)
}

pub fn read_secret(service: &str, account: &str) -> Result<Option<String>, AppError> {
    platform::read(service, account)
}

pub fn delete_secret(service: &str, account: &str) -> Result<(), AppError> {
    platform::delete(service, account)
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn windows_credential_manager_round_trip() {
        let service = format!("selftest-{}", uuid::Uuid::now_v7());
        assert_eq!(read_secret(&service, "api_key").unwrap(), None);
        store_secret(&service, "api_key", "synthetic-key-value").unwrap();
        assert_eq!(
            read_secret(&service, "api_key").unwrap().as_deref(),
            Some("synthetic-key-value")
        );
        delete_secret(&service, "api_key").unwrap();
        assert_eq!(read_secret(&service, "api_key").unwrap(), None);
    }
}
