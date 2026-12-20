// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// The desktop executable does not need a Windows console, including packaged debug builds.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    billify_lib::run()
}
