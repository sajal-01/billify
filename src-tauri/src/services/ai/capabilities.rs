// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Device readiness probes.
//!
//! Values are advisory: the native engine makes the final decision when it
//! tries to load weights. These functions only power the settings UI and the
//! RAM warning before an E4B download, and they never panic on an unsupported
//! platform.

/// Total physical memory in bytes.
#[cfg(target_os = "windows")]
pub fn total_ram_bytes() -> Option<i64> {
    use std::ffi::c_void;

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    unsafe extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut c_void) -> i32;
    }

    let mut status = MemoryStatusEx {
        length: size_of::<MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    // SAFETY: the struct is `#[repr(C)]` with `length` set, which is the
    // documented contract for GlobalMemoryStatusEx.
    let ok = unsafe { GlobalMemoryStatusEx((&raw mut status).cast::<c_void>()) };
    if ok == 0 {
        return None;
    }
    i64::try_from(status.total_phys).ok()
}

#[cfg(target_os = "linux")]
pub fn total_ram_bytes() -> Option<i64> {
    let contents = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = contents
        .lines()
        .find(|line| line.starts_with("MemTotal:"))?;
    let kib: i64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kib.checked_mul(1024)
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "android")))]
pub fn total_ram_bytes() -> Option<i64> {
    None
}

#[cfg(target_os = "android")]
pub struct AndroidPlatform(pub tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(target_os = "android")]
pub fn android_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri::Manager;
    tauri::plugin::Builder::new("gintee-android-platform")
        .setup(|app, api| {
            let handle =
                api.register_android_plugin("com.tectune.gintee", "AndroidPlatformPlugin")?;
            app.manage(AndroidPlatform(handle));
            Ok(())
        })
        .build()
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "android", derive(serde::Deserialize))]
#[cfg_attr(target_os = "android", serde(rename_all = "camelCase"))]
pub(super) struct DeviceInfo {
    pub total_bytes: i64,
    #[cfg(target_os = "android")]
    pub free_disk_bytes: i64,
    pub available_bytes: i64,
    pub memory_threshold: i64,
    pub low_memory: bool,
    pub low_ram_device: bool,
    pub ai_enabled: bool,
}

#[cfg(target_os = "android")]
impl AndroidPlatform {
    pub(super) fn device_info(&self) -> Option<DeviceInfo> {
        self.0.run_mobile_plugin("deviceInfo", ()).ok()
    }
}

#[cfg(any(target_os = "android", test))]
pub(super) fn android_ai_limit(
    device: Option<DeviceInfo>,
    tier: agent_core::ModelTier,
    is_64_bit: bool,
    starting_turn: bool,
) -> Option<&'static str> {
    let Some(device) = device.filter(|device| device.total_bytes > 0) else {
        return Some(
            "On-device AI is unavailable because Android resource information could not be verified. Billing still works.",
        );
    };
    // A nominal 4 GB device can report less RAM after system reservations.
    let minimum = match tier {
        agent_core::ModelTier::E2b => 3_200_000_000,
        agent_core::ModelTier::E4b => 7_000_000_000,
    };
    if device.low_ram_device || device.total_bytes < minimum {
        return Some(
            "AI features are unavailable because this device has too little memory for this model. Use a higher-memory device to unlock on-device AI. Billing still works.",
        );
    }
    if !is_64_bit {
        return Some("On-device AI requires a 64-bit Android app. Billing still works.");
    }
    if !device.ai_enabled {
        return Some(
            "On-device AI is not enabled in this Android distribution. Billing still works.",
        );
    }
    // Keep headroom for the OS, WebView, workspace and native scratch space.
    // An OS snapshot is an admission check, not a guarantee against LMK.
    let headroom = device.memory_threshold.max(512 * 1024 * 1024);
    let working_set = super::catalogue::artifact(tier)
        .size_bytes
        .saturating_add(headroom);
    if starting_turn && (device.low_memory || device.available_bytes < working_set) {
        return Some(
            "Android does not have enough free memory for AI right now. Close other apps or try again later. Billing still works.",
        );
    }
    None
}

/// Free space on the volume holding the application data directory.
pub fn free_disk_bytes() -> Option<i64> {
    // Tauri resolves the real path; this module only inspects the OS volume.
    // Phase 1 reports `None` on platforms without a portable statfs binding
    // rather than returning a fabricated number.
    platform_free_disk_bytes()
}

#[cfg(target_os = "windows")]
fn platform_free_disk_bytes() -> Option<i64> {
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
        fn GetWindowsDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }

    let mut buffer = [0u16; 260];
    // SAFETY: buffer is 260 u16s, matching MAX_PATH, and we pass its true length.
    let len = unsafe { GetWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    if len == 0 {
        return None;
    }
    let mut free: u64 = 0;
    // SAFETY: the wide string is NUL-terminated by GetWindowsDirectoryW.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            buffer.as_ptr(),
            &raw mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    i64::try_from(free).ok()
}

#[cfg(not(target_os = "windows"))]
fn platform_free_disk_bytes() -> Option<i64> {
    None
}

/// Backend names measured as usable on this build.
///
/// The native engine refines this at load time; phase 1 always includes `cpu`.
pub fn available_backends() -> Vec<String> {
    let mut backends = vec!["cpu".to_string()];
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        // Reported as "available to try", not "verified on this hardware".
        backends.push("gpu".to_string());
    }
    backends
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_ai_admission_distinguishes_device_and_live_memory_limits() {
        use agent_core::ModelTier::{E2b, E4b};
        let nominal_4gb = DeviceInfo {
            total_bytes: 3_500_000_000,
            available_bytes: 3_200_000_000,
            memory_threshold: 300_000_000,
            low_memory: false,
            low_ram_device: false,
            ai_enabled: true,
            #[cfg(target_os = "android")]
            free_disk_bytes: 8_000_000_000,
        };
        assert!(android_ai_limit(Some(nominal_4gb), E2b, true, true).is_none());
        assert!(android_ai_limit(Some(nominal_4gb), E4b, true, false).is_some());
        assert!(android_ai_limit(Some(nominal_4gb), E2b, false, false).is_some());
        assert!(android_ai_limit(None, E2b, true, false).is_some());
        let low_spec = DeviceInfo {
            total_bytes: 2_000_000_000,
            ..nominal_4gb
        };
        assert!(
            android_ai_limit(Some(low_spec), E2b, true, false)
                .unwrap()
                .contains("higher-memory")
        );
        let pressured = DeviceInfo {
            available_bytes: 1_500_000_000,
            ..nominal_4gb
        };
        assert!(android_ai_limit(Some(pressured), E2b, true, false).is_none());
        assert!(
            android_ai_limit(Some(pressured), E2b, true, true)
                .unwrap()
                .contains("try again")
        );
        let play = DeviceInfo {
            ai_enabled: false,
            ..nominal_4gb
        };
        assert!(
            android_ai_limit(Some(play), E2b, true, false)
                .unwrap()
                .contains("distribution")
        );
    }

    #[test]
    fn backends_always_include_cpu() {
        assert_eq!(
            available_backends().first().map(String::as_str),
            Some("cpu")
        );
    }

    #[test]
    fn probes_never_return_negative_values() {
        if let Some(total) = total_ram_bytes() {
            assert!(total > 0, "total RAM must be positive when reported");
        }
        if let Some(free) = free_disk_bytes() {
            assert!(free >= 0, "free disk must not be negative");
        }
    }
}
