// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect } from "react";

export function StartupReady() {
  useEffect(() => {
    // The initial route (or a recoverable error screen) has committed.
    document.getElementById("startup-splash")?.setAttribute("data-ready", "");
  }, []);
  return null;
}
