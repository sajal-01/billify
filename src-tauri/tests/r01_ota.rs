// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Integration checks for R01: edition, notification persistence, pre-update
//! backup and production-channel build hygiene.

use gintee_lib::db;
use gintee_lib::services::{
    edition::{self, Edition},
    notifications::{self, NotificationInput, NotificationSettings, NotificationSeverity},
    update::{self, ManifestFetcher, UpdateFlag},
};
use std::sync::atomic::{AtomicUsize, Ordering};

fn open_temp() -> (tempfile::TempDir, db::Database) {
    let temp = tempfile::tempdir().unwrap();
    let database = db::open(&temp.path().join("billing.sqlite")).unwrap();
    (temp, database)
}

#[test]
fn pre_update_backup_is_created_and_verified() {
    let (temp, database) = open_temp();
    let target =
        gintee_lib::services::data_safety::pre_update_backup(&database, temp.path()).unwrap();
    assert!(target.exists());
    assert!(std::fs::metadata(&target).unwrap().len() > 0);
    let activity = gintee_lib::services::data_safety::get_backup_activity(&database, true).unwrap();
    assert!(activity.iter().any(|row| row.action == "create"));
}

#[test]
fn edition_defaults_free_and_switches_with_audit() {
    let (_temp, database) = open_temp();
    assert_eq!(
        edition::current_edition(&database).unwrap().edition,
        Edition::Free
    );
    assert!(edition::require_cloud(&database).is_err());
    let info = edition::set_edition(&database, Edition::Cloud, Some("owner")).unwrap();
    assert_eq!(info.edition, Edition::Cloud);
    assert_eq!(info.source, "developer");
    assert!(edition::require_cloud(&database).is_ok());
    let conn = database.0.lock().unwrap();
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM audit_log WHERE entity = 'edition_settings' AND action = 'update'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn persisted_notifications_survive_and_settings_round_trip() {
    let (_temp, database) = open_temp();
    let saved = notifications::push(
        &database,
        NotificationInput {
            kind: "update".into(),
            severity: NotificationSeverity::Info,
            title: "Update available".into(),
            body: "Version 1.2.4 is ready.".into(),
            dedupe_key: Some("update:1.2.4".into()),
            action: Some("open_update_panel".into()),
        },
    )
    .unwrap();
    let rows = notifications::list(&database, false).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, saved.id);
    notifications::mark_read(&database, &saved.id).unwrap();
    assert!(notifications::list(&database, false).unwrap()[0].read);
    notifications::dismiss(&database, &saved.id).unwrap();
    assert!(notifications::list(&database, false).unwrap().is_empty());
    assert_eq!(notifications::list(&database, true).unwrap().len(), 1);

    let settings = notifications::set_settings(
        &database,
        NotificationSettings {
            toast_enabled: false,
            toast_position: "bottom-left".into(),
        },
        Some("owner"),
    )
    .unwrap();
    assert!(!settings.toast_enabled);
    assert_eq!(
        notifications::get_settings(&database)
            .unwrap()
            .toast_position,
        "bottom-left"
    );
}

#[test]
fn free_edition_background_fetch_is_never_called() {
    struct MockFetcher {
        calls: AtomicUsize,
    }
    impl ManifestFetcher for MockFetcher {
        fn fetch(&self, _url: &str) -> Result<serde_json::Value, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(serde_json::json!({"version": "9.9.9"}))
        }
    }
    let fetcher = MockFetcher {
        calls: AtomicUsize::new(0),
    };
    let result =
        update::run_background_check(Edition::Free, &fetcher, "https://example.test/latest.json")
            .unwrap();
    assert!(result.is_none());
    assert_eq!(fetcher.calls.load(Ordering::SeqCst), 0);
    let cloud =
        update::run_background_check(Edition::Cloud, &fetcher, "https://example.test/latest.json")
            .unwrap();
    assert!(cloud.is_some());
    assert_eq!(fetcher.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn policy_matrix_is_enforced_for_every_flag() {
    for flag in [
        UpdateFlag::Essential,
        UpdateFlag::Auto,
        UpdateFlag::Bugfix,
        UpdateFlag::Feature,
    ] {
        let free = update::policy_for(flag, Edition::Free);
        assert!(!free.auto_download && !free.auto_install);
        let cloud = update::policy_for(flag, Edition::Cloud);
        match flag {
            UpdateFlag::Essential => assert!(cloud.auto_download && !cloud.auto_install),
            UpdateFlag::Auto | UpdateFlag::Bugfix => {
                assert!(cloud.auto_download && cloud.auto_install)
            }
            UpdateFlag::Feature => assert!(cloud.notify_only && !cloud.auto_download),
        }
    }
}

#[test]
fn user_only_commands_include_new_r01_mutations() {
    use gintee_lib::services::agent_manifest::{CoverageClass, coverage_for};
    for command in [
        "update_install",
        "notification_settings_set",
        "update_cancel_auto_install",
        "notifications_push",
    ] {
        let row = coverage_for(command).unwrap_or_else(|| panic!("missing coverage for {command}"));
        assert_eq!(row.class, CoverageClass::UserOnly, "{command}");
    }
    for command in ["edition_set", "update_set_endpoint_override"] {
        let expected = cfg!(billify_dev).then_some(CoverageClass::UserOnly);
        assert_eq!(
            coverage_for(command).map(|row| row.class),
            expected,
            "{command}"
        );
    }
}

#[cfg(not(billify_dev))]
#[test]
fn production_build_has_no_developer_commands_in_bindings() {
    let bindings = include_str!("../../src/types/generated/bindings.ts");
    for banned in [
        "editionSet",
        "updateSetEndpointOverride",
        "updateGetEndpointOverride",
        "wallySetDeveloperMode",
        "\"edition_set\"",
        "\"wally_set_developer_mode\"",
        "\"update_set_endpoint_override\"",
    ] {
        assert!(
            !bindings.contains(banned),
            "production bindings contain {banned}"
        );
    }
}
