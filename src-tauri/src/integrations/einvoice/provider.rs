// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Design-only provider contract. Not exposed to IPC and not used by file export.

use age::secrecy::SecretString;
use chrono::{DateTime, Utc};

/// Future implementations must be OS-backed; no file or database fallback.
pub trait OsCredentialStore {
    fn get(&self, credential_ref: &str) -> Result<SecretString, ProviderError>;
}

pub struct Registration {
    pub irn: String,
    pub ack_no: String,
    pub ack_date: DateTime<Utc>,
    pub signed_qr: String,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("Direct GST portal integration is not implemented")]
    NotImplemented,
    #[error("The OS credential store is unavailable")]
    CredentialUnavailable,
}

pub trait IrpProvider {
    fn authenticate(
        &self,
        store: &dyn OsCredentialStore,
        credential_ref: &str,
    ) -> Result<SecretString, ProviderError>;
    fn register(
        &self,
        token: &SecretString,
        operation_id: &str,
        request: &[u8],
    ) -> Result<Registration, ProviderError>;
    fn lookup_registration(
        &self,
        token: &SecretString,
        operation_id: &str,
    ) -> Result<Option<Registration>, ProviderError>;
    fn cancel(
        &self,
        token: &SecretString,
        irn: &str,
        reason_code: &str,
        remarks: &str,
    ) -> Result<(), ProviderError>;
}

pub struct DisabledProvider;

impl IrpProvider for DisabledProvider {
    fn authenticate(
        &self,
        _: &dyn OsCredentialStore,
        _: &str,
    ) -> Result<SecretString, ProviderError> {
        Err(ProviderError::NotImplemented)
    }
    fn register(&self, _: &SecretString, _: &str, _: &[u8]) -> Result<Registration, ProviderError> {
        Err(ProviderError::NotImplemented)
    }
    fn lookup_registration(
        &self,
        _: &SecretString,
        _: &str,
    ) -> Result<Option<Registration>, ProviderError> {
        Err(ProviderError::NotImplemented)
    }
    fn cancel(&self, _: &SecretString, _: &str, _: &str, _: &str) -> Result<(), ProviderError> {
        Err(ProviderError::NotImplemented)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io,
        sync::{Arc, Mutex},
    };

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct UnreadableStore;
    impl OsCredentialStore for UnreadableStore {
        fn get(&self, _: &str) -> Result<SecretString, ProviderError> {
            panic!("Disabled provider must never read the credential store")
        }
    }

    #[test]
    fn disabled_provider_never_logs_credentials_or_request_data() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let provider = DisabledProvider;
            let secret = SecretString::from("secret-token-sentinel".to_owned());
            for result in [
                provider
                    .authenticate(&UnreadableStore, "credential-ref-sentinel")
                    .err(),
                provider
                    .register(&secret, "op-sentinel", b"payload-sentinel")
                    .err(),
                provider.lookup_registration(&secret, "op-sentinel").err(),
                provider
                    .cancel(&secret, "irn-sentinel", "1", "remarks-sentinel")
                    .err(),
            ] {
                assert_eq!(result, Some(ProviderError::NotImplemented));
                tracing::warn!(error = %result.unwrap(), "Safe diagnostic sentinel check");
            }
        });
        let bytes = log.0.lock().unwrap();
        let captured = std::str::from_utf8(&bytes).unwrap();
        assert!(captured.contains("Safe diagnostic sentinel check"));
        for value in [
            "secret-token",
            "credential-ref",
            "op-sentinel",
            "payload-sentinel",
            "irn-sentinel",
            "remarks-sentinel",
        ] {
            assert!(!captured.contains(value));
        }
    }
}
