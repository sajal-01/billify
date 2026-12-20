// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use crate::services::{
    AppError,
    auth::{
        Auth, AuthCredentials, AuthSession, CreateUserInput, RecoveryKit, RecoveryVerification,
        UserDto, authentication_required, permission_denied,
    },
    automation::Automation,
    permissions::{Permission, parse_role, permission_for, role_allows},
};
use std::sync::Arc;
use tauri::{Manager, Runtime, ipc::Invoke};

const SIGNED_OUT_ALLOWLIST: &[&str] = &[
    "get_auth_session",
    "auth_login",
    "auth_prepare_recovery",
    "auth_save_recovery",
    "auth_verify_recovery",
    "auth_reset_with_recovery",
    "auth_logout",
    "local_workspaces",
    "open_local_workspace",
];

/// The only application IPC handler. Newly registered commands are private unless
/// explicitly included in this exact, signed-out allowlist.
///
/// B11: admission also resolves the command's declared permission and checks it
/// against the signed-in user's role, so every registered command is gated in
/// Rust rather than by hiding UI.
pub(crate) fn require_auth<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let command = invoke.message.command();
        if SIGNED_OUT_ALLOWLIST.contains(&command) {
            if command != "get_auth_session"
                && let Some(store) = invoke.message.webview_ref().try_state::<Arc<Automation>>()
            {
                let name = command.to_owned();
                let store = Arc::clone(&store);
                tauri::async_runtime::spawn_blocking(move || {
                    store.record("user", &name, "requested")
                });
            }
            return handler(invoke);
        }
        let Some(auth) = invoke.message.webview_ref().try_state::<Arc<Auth>>() else {
            invoke.resolver.reject(authentication_required());
            return true;
        };
        if !auth.is_signed_in() {
            invoke.resolver.reject(authentication_required());
            return true;
        }
        let user = match auth.require_enrolled() {
            Ok(user) => user,
            Err(error) => {
                invoke.resolver.reject(error);
                return true;
            }
        };
        let permission = permission_for(command);
        if !permission
            .zip(parse_role(&user.role))
            .is_some_and(|(permission, role)| role_allows(role, permission))
        {
            invoke.resolver.reject(permission_denied());
            return true;
        }
        if let Some(automation) = invoke.message.webview_ref().try_state::<Arc<Automation>>() {
            if matches!(
                command,
                "wally_model_download" | "lookup_gstin_with_provider"
            ) && let Err(error) = automation.require_online()
            {
                invoke.resolver.reject(error);
                return true;
            }
            if permission.is_some_and(is_operation)
                || matches!(command, "wally_chat_send" | "export_audit_log")
            {
                let actor = user.role.clone();
                let name = command.to_owned();
                let automation = Arc::clone(&automation);
                tauri::async_runtime::spawn_blocking(move || {
                    automation.record(&actor, &name, "accepted")
                });
            }
        }
        handler(invoke)
    }
}

fn is_operation(permission: Permission) -> bool {
    use Permission::*;
    matches!(
        permission,
        UsersManage
            | SettingsWrite
            | BackupManage
            | AuditExport
            | ApprovalDecide
            | SalesWrite
            | SalesIssue
            | SalesCancel
            | PosUse
            | PurchasesWrite
            | PurchasesPost
            | PurchasesCancel
            | PartiesWrite
            | CatalogWrite
            | InventoryWrite
            | ProductionWrite
            | PaymentsWrite
            | BankingWrite
            | PricingWrite
            | RemindersWrite
            | DocumentsWorkflow
            | ExportsDocument
            | AccountingWrite
            | WallySettings
            | SharingUse
            | SystemManage
            | ImportsData
            | AdminTools
    )
}

async fn auth_worker<T: Send + 'static>(
    auth: tauri::State<'_, Arc<Auth>>,
    operation: impl FnOnce(&Auth) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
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
pub async fn auth_prepare_recovery(
    auth: tauri::State<'_, Arc<Auth>>,
    input: Option<AuthCredentials>,
) -> Result<RecoveryKit, AppError> {
    auth_worker(auth, move |auth| auth.prepare_recovery(input)).await
}

#[tauri::command]
#[specta::specta]
pub async fn auth_save_recovery(
    app: tauri::AppHandle,
    auth: tauri::State<'_, Arc<Auth>>,
    kit_id: String,
) -> Result<Option<AuthSession>, AppError> {
    auth_worker(auth, move |auth| {
        auth.save_recovery(&kit_id, |codes| save_recovery_file(&app, codes))
    })
    .await
}

#[cfg(any(desktop, target_os = "android"))]
fn save_recovery_file(app: &tauri::AppHandle, codes: &str) -> Result<bool, AppError> {
    use std::io::Write;
    use tauri_plugin_dialog::DialogExt;

    let failed = || {
        AppError {
        code: "AUTH_RECOVERY_SAVE_FAILED".into(),
        message: "Could not save the recovery file. Choose a new .txt filename in a writable location and try again.".into(),
        fields: None,
    }
    };
    let Some(target) = app
        .dialog()
        .file()
        .set_title("Save Billify recovery codes")
        .set_file_name("billify-recovery-codes.txt")
        .add_filter("Text file", &["txt"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    #[cfg(desktop)]
    let mut output = {
        let path = target.into_path().map_err(|_| failed())?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path).map_err(|_| failed())?
    };
    #[cfg(target_os = "android")]
    let mut output = {
        let mut options = tauri_plugin_fs::OpenOptions::new();
        options.read(false).write(true).truncate(true);
        super::open_picked_document(app, target, options).map_err(|_| failed())?
    };
    output
        .write_all(codes.as_bytes())
        .and_then(|_| output.flush())
        .map_err(|_| failed())?;
    #[cfg(desktop)]
    output.sync_all().map_err(|_| failed())?;
    Ok(true)
}

#[cfg(not(any(desktop, target_os = "android")))]
fn save_recovery_file(_: &tauri::AppHandle, _: &str) -> Result<bool, AppError> {
    Err(AppError {
        code: "AUTH_RECOVERY_SAVE_UNAVAILABLE".into(),
        message: "Saving recovery codes is not supported on this platform.".into(),
        fields: None,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn auth_verify_recovery(
    auth: tauri::State<'_, Arc<Auth>>,
    codes: String,
) -> Result<RecoveryVerification, AppError> {
    auth_worker(auth, move |auth| auth.verify_recovery(&codes)).await
}

#[tauri::command]
#[specta::specta]
pub async fn auth_reset_with_recovery(
    auth: tauri::State<'_, Arc<Auth>>,
    token: String,
    input: AuthCredentials,
) -> Result<(), AppError> {
    auth_worker(auth, move |auth| auth.reset_with_recovery(&token, &input)).await
}

#[tauri::command]
#[specta::specta]
pub async fn auth_logout(auth: tauri::State<'_, Arc<Auth>>) -> Result<AuthSession, AppError> {
    auth_worker(auth, Auth::logout).await
}

#[tauri::command]
#[specta::specta]
pub async fn local_workspaces(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<crate::db::Database>>,
) -> Result<crate::services::workspaces::WorkspaceList, AppError> {
    use crate::services::{edition, workspaces::Workspaces};
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let workspaces = app.state::<Workspaces>();
        workspaces.list(edition::edition(&db)? == edition::Edition::Free)
    })
    .await
    .map_err(|_| AppError::internal("workspace_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn open_local_workspace(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<crate::db::Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    slot: Option<u8>,
) -> Result<(), AppError> {
    use crate::services::{edition, workspaces::Workspaces};
    let db = Arc::clone(&db);
    auth_worker(auth, move |auth| {
        let free = slot.is_none() && edition::edition(&db)? == edition::Edition::Free;
        auth.stage_workspace_switch(|| app.state::<Workspaces>().stage(slot, free))?;
        #[cfg(desktop)]
        app.request_restart();
        #[cfg(mobile)]
        app.exit(0);
        Ok(())
    })
    .await
}

async fn user_worker(
    auth: tauri::State<'_, Arc<Auth>>,
    operation: impl FnOnce(&Auth) -> Result<Vec<UserDto>, AppError> + Send + 'static,
) -> Result<Vec<UserDto>, AppError> {
    let auth = Arc::clone(&auth);
    tauri::async_runtime::spawn_blocking(move || operation(&auth))
        .await
        .map_err(|_| AppError::internal("auth_worker"))?
}

async fn user_mutation(
    auth: tauri::State<'_, Arc<Auth>>,
    db: tauri::State<'_, Arc<crate::db::Database>>,
    action: &'static str,
    target_id: Option<String>,
    operation: impl FnOnce(&Auth) -> Result<UserDto, AppError> + Send + 'static,
) -> Result<UserDto, AppError> {
    let auth = Arc::clone(&auth);
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let before = if action == "update" {
            target_id.as_deref().and_then(|id| {
                auth.list_users()
                    .ok()?
                    .into_iter()
                    .find(|user| user.id == id)
            })
        } else {
            None
        };
        let result = operation(&auth)?;
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let dev_id: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
            .map_err(|_| AppError::internal("device_identity"))?;
        let actor = crate::services::auth::current_actor();
        let before_json = before.map(|user| {
            serde_json::json!({
                "username": user.username,
                "role": user.role,
                "is_active": user.is_active,
            })
            .to_string()
        });
        let after_json = serde_json::json!({
            "username": result.username,
            "role": result.role,
            "is_active": result.is_active,
        })
        .to_string();
        crate::services::audit::record_audit(
            &conn,
            "users",
            &result.id,
            action,
            actor.as_deref(),
            before_json.as_deref(),
            Some(&after_json),
            &dev_id,
        )
        .map_err(|_| AppError::internal("user_audit"))?;
        Ok(result)
    })
    .await
    .map_err(|_| AppError::internal("auth_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_users(auth: tauri::State<'_, Arc<Auth>>) -> Result<Vec<UserDto>, AppError> {
    user_worker(auth, Auth::list_users).await
}

#[tauri::command]
#[specta::specta]
pub async fn create_user(
    auth: tauri::State<'_, Arc<Auth>>,
    db: tauri::State<'_, Arc<crate::db::Database>>,
    input: CreateUserInput,
) -> Result<UserDto, AppError> {
    user_mutation(auth, db, "create", None, move |auth| {
        auth.create_user(input)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn update_user_role(
    auth: tauri::State<'_, Arc<Auth>>,
    db: tauri::State<'_, Arc<crate::db::Database>>,
    id: String,
    role: String,
) -> Result<UserDto, AppError> {
    user_mutation(auth, db, "update", Some(id.clone()), move |auth| {
        auth.update_user_role(&id, &role)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_user_active(
    auth: tauri::State<'_, Arc<Auth>>,
    db: tauri::State<'_, Arc<crate::db::Database>>,
    id: String,
    active: bool,
) -> Result<UserDto, AppError> {
    user_mutation(auth, db, "update", Some(id.clone()), move |auth| {
        auth.set_user_active(&id, active)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn reset_user_password(
    auth: tauri::State<'_, Arc<Auth>>,
    db: tauri::State<'_, Arc<crate::db::Database>>,
    id: String,
    new_password: String,
) -> Result<UserDto, AppError> {
    user_mutation(auth, db, "update", Some(id.clone()), move |auth| {
        auth.reset_user_password(&id, &new_password)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::auth::lock_test_state;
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
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Arc::new(Auth::open(&dir.path().join("auth.sqlite")).unwrap());
        let app = test::mock_builder()
            .manage(Arc::clone(&auth))
            .manage(Arc::new(
                crate::db::open(&dir.path().join("billing.sqlite")).unwrap(),
            ))
            .invoke_handler(require_auth(tauri::generate_handler![
                get_auth_session,
                auth_login,
                auth_prepare_recovery,
                auth_verify_recovery,
                auth_reset_with_recovery,
                auth_logout,
                crate::commands::get_setup_status,
                crate::commands::complete_setup,
                crate::commands::wally::wally_microphone_settings,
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
            "wally_microphone_settings",
            "auth_signup_extra",
            "future_business_command",
        ] {
            deny(cmd);
        }
        let unclaimed = json!({"user": null, "can_signup": true});
        assert_eq!(call("get_auth_session", &no_input).unwrap(), unclaimed);
        assert_eq!(call("auth_logout", &no_input).unwrap(), unclaimed);
        // Unknown commands fail closed even when signed in.
        assert_eq!(
            call("auth_login", &input).unwrap_err()["code"],
            "AUTH_INVALID_CREDENTIALS"
        );
        let kit = call("auth_prepare_recovery", &input).unwrap();
        deny("get_setup_status");
        let session = serde_json::to_value(
            auth.save_recovery(kit["id"].as_str().unwrap(), |_| Ok(true))
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(session["user"]["username"], "owner");
        assert_eq!(session["user"]["role"], "owner");
        assert_eq!(session["can_signup"], false);
        #[cfg(not(windows))]
        assert_eq!(
            call("wally_microphone_settings", &no_input).unwrap_err()["code"],
            "WALLY_MICROPHONE_SETTINGS_UNSUPPORTED"
        );
        assert_eq!(
            call("get_setup_status", &no_input).unwrap()["is_complete"],
            false
        );

        let claimed = json!({"user": null, "can_signup": false});
        assert_eq!(call("auth_logout", &no_input).unwrap(), claimed);
        deny("get_setup_status");
        deny("complete_setup");
        deny("wally_microphone_settings");
        assert_eq!(
            call("auth_prepare_recovery", &input).unwrap_err()["code"],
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
        let _state = lock_test_state();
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

    #[test]
    fn role_permissions_are_enforced_in_ipc_and_unknown_commands_fail_closed() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Arc::new(Auth::open(&dir.path().join("auth.sqlite")).unwrap());
        let app = test::mock_builder()
            .manage(Arc::clone(&auth))
            .manage(Arc::new(
                crate::db::open(&dir.path().join("billing.sqlite")).unwrap(),
            ))
            .invoke_handler(require_auth(tauri::generate_handler![
                get_auth_session,
                auth_login,
                auth_prepare_recovery,
                auth_verify_recovery,
                auth_reset_with_recovery,
                auth_logout,
                list_users,
                create_user,
                update_user_role,
                set_user_active,
                reset_user_password,
                crate::commands::get_setup_status,
                crate::commands::complete_setup,
                crate::commands::create_party,
            ]))
            .build(test::mock_context(test::noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let call = |cmd, body: Value| invoke(&webview, cmd, body);
        let session = auth
            .signup(&AuthCredentials {
                username: "owner".into(),
                password: "a test password".into(),
            })
            .unwrap();
        assert_eq!(session.user.unwrap().role, "owner");
        let created = call(
            "create_user",
            json!({"input": {"username": "cashier1", "password": "a test password", "role": "cashier"}}),
        )
        .unwrap();
        assert_eq!(created["role"], "cashier");
        let cashier_id = created["id"].as_str().unwrap().to_string();
        let users = call("list_users", json!({})).unwrap();
        assert_eq!(users.as_array().unwrap().len(), 2);
        // Unknown registered commands are denied with AUTH_FORBIDDEN.
        assert_eq!(
            call("future_business_command", json!({})).unwrap_err()["code"],
            "AUTH_FORBIDDEN"
        );

        call("auth_logout", json!({})).unwrap();
        let login = json!({"input": {"username": "cashier1", "password": "a test password"}});
        let session = call("auth_login", login).unwrap();
        assert_eq!(session["user"]["role"], "cashier");
        assert_eq!(session["recovery_required"], true);
        assert_eq!(
            call("list_users", json!({})).unwrap_err()["code"],
            "AUTH_RECOVERY_REQUIRED"
        );
        let kit = call("auth_prepare_recovery", json!({})).unwrap();
        auth.save_recovery(kit["id"].as_str().unwrap(), |_| Ok(true))
            .unwrap();
        // Cashier cannot manage users or write business settings.
        assert_eq!(
            call("list_users", json!({})).unwrap_err()["code"],
            "AUTH_FORBIDDEN"
        );
        assert_eq!(
            call(
                "create_user",
                json!({"input": {"username": "other", "password": "a test password", "role": "cashier"}}),
            )
            .unwrap_err()["code"],
            "AUTH_FORBIDDEN"
        );
        // Cashier can read settings (allowed), but complete_setup is owner-only.
        assert_eq!(
            call("complete_setup", json!({"input": {}})).unwrap_err()["code"],
            "AUTH_FORBIDDEN"
        );
        // A session without a role is refused for business commands.
        assert_eq!(call("auth_logout", json!({})).unwrap()["user"], Value::Null);
        assert_eq!(
            call("list_users", json!({})).unwrap_err()["code"],
            "AUTH_REQUIRED"
        );
        call(
            "auth_login",
            json!({"input": {"username": "owner", "password": "a test password"}}),
        )
        .unwrap();
        let updated = call(
            "update_user_role",
            json!({"id": cashier_id, "role": "stock_keeper"}),
        )
        .unwrap();
        assert_eq!(updated["role"], "stock_keeper");
        let deactivated = call(
            "set_user_active",
            json!({"id": cashier_id, "active": false}),
        )
        .unwrap();
        assert_eq!(deactivated["is_active"], false);
        // User-management writes are audited in the business audit_log.
        let billing = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
        let conn = billing.0.lock().unwrap();
        let audit_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity = 'users' AND entity_id = ?1",
                [&cashier_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            audit_count, 3,
            "create + role change + deactivate must be audited"
        );
        let owner_audit: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity = 'users' AND action = 'create'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(owner_audit >= 1);
    }
}
