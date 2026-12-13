// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Point-in-time CPU and memory sample for the AI health card.
//!
//! The numbers are diagnostics, never business values, so an approximate
//! percentage is appropriate. CPU usage is diff-based: sysinfo needs two
//! refreshes separated by `MINIMUM_CPU_UPDATE_INTERVAL`, so the sample blocks a
//! worker thread briefly rather than returning a misleading first reading.

use serde::Serialize;
use specta::Type;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use super::AppError;

#[derive(Debug, Clone, Serialize, Type)]
pub struct SystemStats {
    /// Whole-machine CPU utilisation, 0–100 (rounded).
    pub cpu_percent: u32,
    /// Bytes in use, as a decimal string so JavaScript keeps precision.
    pub memory_used_bytes: String,
    /// Physical memory, as a decimal string.
    pub memory_total_bytes: String,
    pub captured_at: String,
}

pub fn sample() -> Result<SystemStats, AppError> {
    let refreshes = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::nothing().with_usage())
        .with_memory(MemoryRefreshKind::everything());
    let mut system = System::new_with_specifics(refreshes)
        .map_err(|_| AppError::internal("system_stats_init"))?;

    // The first CPU reading has no previous sample to diff against.
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    system.refresh_memory();

    Ok(SystemStats {
        cpu_percent: system.global_cpu_usage().round().clamp(0.0, 100.0) as u32,
        memory_used_bytes: system.used_memory().to_string(),
        memory_total_bytes: system.total_memory().to_string(),
        captured_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_plausible_memory_sample() {
        let stats = sample().unwrap();
        let used: u64 = stats.memory_used_bytes.parse().unwrap();
        let total: u64 = stats.memory_total_bytes.parse().unwrap();
        assert!(total > 0, "total memory must be reported");
        assert!(used <= total, "used memory cannot exceed total");
        assert!(stats.cpu_percent <= 100);
    }
}
