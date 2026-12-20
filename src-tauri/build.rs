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

    let config_text =
        std::fs::read_to_string("../releases.config.json").expect("read releases.config.json");
    let config: serde_json::Value =
        serde_json::from_str(&config_text).expect("parse releases.config.json");
    for (key, env) in [
        ("stableManifestUrl", "BILLIFY_STABLE_MANIFEST_URL"),
        ("devManifestUrl", "BILLIFY_DEV_MANIFEST_URL"),
        ("releaseHostPrefix", "BILLIFY_RELEASE_HOST_PREFIX"),
    ] {
        let value = config[key]
            .as_str()
            .filter(|value| {
                value.starts_with("https://") && !value.chars().any(char::is_whitespace)
            })
            .unwrap_or_else(|| panic!("releases.config.json: {key} must be an HTTPS URL"));
        println!("cargo:rustc-env={env}={value}");
    }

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
        .unwrap_or_default();
    println!("cargo:rustc-env=BILLIFY_UPDATE_PUBLIC_KEY={pubkey}");

    tauri_build::build()
}
