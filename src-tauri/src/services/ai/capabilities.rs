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

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn total_ram_bytes() -> Option<i64> {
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
    if cfg!(any(
        target_os = "windows",
        target_os = "android",
        target_os = "macos"
    )) {
        // Reported as "available to try", not "verified on this hardware".
        backends.push("gpu".to_string());
    }
    backends
}

#[cfg(test)]
mod tests {
    use super::*;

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
