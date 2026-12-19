// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

fn main() {
    println!("cargo:rerun-if-env-changed=BILLIFY_BUILD_CHANNEL");
    println!("cargo:rerun-if-changed=../releases.config.json");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rustc-check-cfg=cfg(billify_dev)");
    let raw = std::env::var("BILLIFY_BUILD_CHANNEL").unwrap_or_default();
    let channel = if raw.trim().eq_ignore_ascii_case("dev") {
        "dev"
    } else {
        "production"
    };
    if channel == "dev" {
        println!("cargo:rustc-cfg=billify_dev");
    }
    // The release script sets this variable; unset means production (fail safe).
    println!("cargo:rustc-env=BILLIFY_CHANNEL={channel}");

    // Release endpoints come from one checked-in config file. The placeholders
    // fail closed until the owner replaces OWNER/billify-releases.
    let config_path = std::path::Path::new("../releases.config.json");
    let config: serde_json::Value = std::fs::read_to_string(config_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(serde_json::Value::Null);
    let get = |key: &str, fallback: &str| {
        config
            .get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or(fallback)
            .to_owned()
    };
    let stable = get(
        "stableManifestUrl",
        "https://github.com/OWNER/billify-releases/releases/latest/download/latest.json",
    );
    let dev = get(
        "devManifestUrl",
        "https://github.com/OWNER/billify-releases/releases/download/dev-channel/latest.json",
    );
    let prefix = get(
        "releaseHostPrefix",
        "https://github.com/OWNER/billify-releases/releases/download/",
    );
    println!("cargo:rustc-env=BILLIFY_STABLE_MANIFEST_URL={stable}");
    println!("cargo:rustc-env=BILLIFY_DEV_MANIFEST_URL={dev}");
    println!("cargo:rustc-env=BILLIFY_RELEASE_HOST_PREFIX={prefix}");

    // The updater public key is configured once in tauri.conf.json; Android
    // minisign verification uses the same value from this build-time env.
    let pubkey = std::fs::read_to_string("tauri.conf.json")
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|config| {
            config
                .get("plugins")
                .and_then(|plugins| plugins.get("updater"))
                .and_then(|updater| updater.get("pubkey"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY".to_owned());
    println!("cargo:rustc-env=BILLIFY_UPDATE_PUBLIC_KEY={pubkey}");

    tauri_build::build()
}
