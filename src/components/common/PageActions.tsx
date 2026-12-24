// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export function PageActions({
  children,
  className,
}: {
  children?: ReactNode;
  className?: string;
}) {
  if (children == null) return null;
  return (
    <div
      className={cn(
        "flex w-full flex-wrap items-start justify-end gap-x-4 gap-y-2 print:hidden",
        className,
      )}
    >
      <div className="flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2">
        {children}
      </div>
    </div>
  );
}
