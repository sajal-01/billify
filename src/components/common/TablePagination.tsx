// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { ChevronLeft, ChevronRight } from "lucide-react";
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
  const end = Math.min(offset + pageSize, total);
  const start = offset < end ? offset + 1 : 0;

  return (
    <nav
      aria-label="Table pagination"
      className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t py-2"
    >
      <p
        className="m-0 text-sm text-muted-foreground tabular-nums"
        aria-live="polite"
      >
        {start === 0
          ? `Showing 0 of ${total}`
          : `Showing ${start}–${end} of ${total}`}
      </p>
      <div className="flex items-center gap-2">
        <Button
          type="button"
          variant="outline"
          disabled={disabled || offset <= 0}
          onClick={() => onPageChange(Math.max(0, offset - pageSize))}
        >
          <ChevronLeft
            aria-hidden="true"
            data-icon="inline-start"
            className="rtl:rotate-180"
          />
          Previous
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={disabled || end >= total}
          onClick={() => onPageChange(offset + pageSize)}
        >
          Next
          <ChevronRight
            aria-hidden="true"
            data-icon="inline-end"
            className="rtl:rotate-180"
          />
        </Button>
      </div>
    </nav>
  );
}
