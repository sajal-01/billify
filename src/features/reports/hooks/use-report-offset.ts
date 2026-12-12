// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";

export function useReportOffset(filters: readonly (string | null | undefined)[]) {
  const key = JSON.stringify(filters);
  const [page, setPage] = useState({ key, offset: 0 });
  if (page.key !== key) {
    // Reset before the query sees the new filters so it never requests the old offset.
    setPage({ key, offset: 0 });
  }

  return {
    offset: page.key === key ? page.offset : 0,
    setOffset: (offset: number) => setPage({ key, offset }),
  };
}
