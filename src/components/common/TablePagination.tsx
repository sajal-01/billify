// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Button } from "@/components/ui/button";

export function TablePagination({
  total,
  offset,
  pageSize,
  onPageChange,
  disabled = false,
}: {
  total: number;
  offset: number;
  pageSize: number;
  onPageChange: (offset: number) => void;
  disabled?: boolean;
}) {
  const start = total === 0 ? 0 : offset + 1;
  const end = Math.min(offset + pageSize, total);

  return (
    <nav
      aria-label="Table pagination"
      className="flex flex-wrap items-center justify-between gap-2 pt-2"
    >
      <p className="m-0 text-sm text-muted-foreground" aria-live="polite">
        Showing {start}–{end} of {total}
      </p>
      <div className="flex items-center gap-2">
        <Button
          type="button"
          variant="outline"
          disabled={disabled || offset <= 0}
          onClick={() => onPageChange(Math.max(0, offset - pageSize))}
        >
          Previous
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={disabled || end >= total}
          onClick={() => onPageChange(offset + pageSize)}
        >
          Next
        </Button>
      </div>
    </nav>
  );
}
