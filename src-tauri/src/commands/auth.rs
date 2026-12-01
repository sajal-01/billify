// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use crate::services::{
    AppError,
    auth::{Auth, AuthCredentials, AuthSession, authentication_required},
};
use std::sync::Arc;
use tauri::{Manager, Runtime, ipc::Invoke};

/// The only application IPC handler. Newly registered commands are private unless
/// explicitly included in this exact, signed-out allowlist.
pub(crate) fn require_auth<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if matches!(
            invoke.message.command(),
            "get_auth_session" | "auth_login" | "auth_signup" | "auth_logout"
        ) || invoke
            .message
            .webview_ref()
            .try_state::<Arc<Auth>>()
            .is_some_and(|auth| auth.is_signed_in())
        {
            handler(invoke)
        } else {
            invoke.resolver.reject(authentication_required());
            true
        }
    }
}

async fn auth_worker(
    auth: tauri::State<'_, Arc<Auth>>,
    operation: impl FnOnce(&Auth) -> Result<AuthSession, AppError> + Send + 'static,
) -> Result<AuthSession, AppError> {
    let auth = Arc::clone(&auth);
    tauri::async_runtime::spawn_blocking(move || operation(&auth))
        .await
        .map_err(|_| AppError::internal("auth_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_auth_session(auth: tauri::State<'_, Arc<Auth>>) -> Result<AuthSession, AppError> {
    auth_worker(auth, Auth::session).await
}

#[tauri::command]
#[specta::specta]
pub async fn auth_login(
    auth: tauri::State<'_, Arc<Auth>>,
    input: AuthCredentials,
    remember_me: Option<bool>,
) -> Result<AuthSession, AppError> {
    auth_worker(auth, move |auth| {
        auth.login(&input, remember_me.unwrap_or(false))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn auth_signup(
    auth: tauri::State<'_, Arc<Auth>>,
    input: AuthCredentials,
) -> Result<AuthSession, AppError> {
    auth_worker(auth, move |auth| auth.signup(&input)).await
}

#[tauri::command]
#[specta::specta]
pub async fn auth_logout(auth: tauri::State<'_, Arc<Auth>>) -> Result<AuthSession, AppError> {
    auth_worker(auth, Auth::logout).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tauri::{WebviewWindowBuilder, ipc::CallbackFn, test, webview::InvokeRequest};

    fn invoke(
        webview: &tauri::WebviewWindow<test::MockRuntime>,
        cmd: &str,
        body: Value,
    ) -> Result<Value, Value> {
        test::get_ipc_response(
            webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: if cfg!(any(windows, target_os = "android")) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .unwrap(),
                body: body.into(),
                headers: Default::default(),
                invoke_key: test::INVOKE_KEY.to_string(),
            },
        )
        .map(|value| value.deserialize().unwrap())
    }

    #[test]
    fn ipc_denies_business_commands_until_signup_or_login_and_after_logout() {
        let dir = tempfile::tempdir().unwrap();
        let app = test::mock_builder()
            .manage(Arc::new(
                Auth::open(&dir.path().join("auth.sqlite")).unwrap(),
            ))
            .manage(Arc::new(
                crate::db::open(&dir.path().join("billing.sqlite")).unwrap(),
            ))
            .invoke_handler(require_auth(tauri::generate_handler![
                get_auth_session,
                auth_login,
                auth_signup,
                auth_logout,
                crate::commands::get_setup_status,
                crate::commands::complete_setup,
            ]))
            .build(test::mock_context(test::noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let no_input = json!({});
        let input = json!({"input": {"username": "Owner", "password": "a test password"}});
        let call = |cmd, body: &Value| invoke(&webview, cmd, body.clone());
        let deny = |cmd| assert_eq!(call(cmd, &no_input).unwrap_err()["code"], "AUTH_REQUIRED");

        for cmd in [
            "get_setup_status",
            "complete_setup",
            "auth_signup_extra",
            "future_business_command",
        ] {
            deny(cmd);
        }
        let unclaimed = json!({"user": null, "can_signup": true});
        assert_eq!(call("get_auth_session", &no_input).unwrap(), unclaimed);
        assert_eq!(call("auth_logout", &no_input).unwrap(), unclaimed);
        assert_eq!(
            call("auth_login", &input).unwrap_err()["code"],
            "AUTH_INVALID_CREDENTIALS"
        );
        let session = call("auth_signup", &input).unwrap();
        assert_eq!(session["user"]["username"], "owner");
        assert_eq!(session["can_signup"], false);
        assert_eq!(
            call("get_setup_status", &no_input).unwrap()["is_complete"],
            false
        );

        let claimed = json!({"user": null, "can_signup": false});
        assert_eq!(call("auth_logout", &no_input).unwrap(), claimed);
        deny("get_setup_status");
        deny("complete_setup");
        assert_eq!(
            call("auth_signup", &input).unwrap_err()["code"],
            "AUTH_SIGNUP_CLOSED"
        );
        assert_eq!(call("auth_login", &input).unwrap(), session);
        assert_eq!(call("get_auth_session", &no_input).unwrap(), session);
        assert_eq!(
            call("get_setup_status", &no_input).unwrap()["is_complete"],
            false
        );
    }

    #[test]
    fn ipc_fails_closed_when_auth_state_is_missing() {
        let app = test::mock_builder()
            .invoke_handler(require_auth(|_| {
                panic!("signed-out command reached the handler")
            }))
            .build(test::mock_context(test::noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        assert_eq!(
            invoke(&webview, "get_setup_status", json!({})).unwrap_err()["code"],
            "AUTH_REQUIRED"
        );
    }
}
