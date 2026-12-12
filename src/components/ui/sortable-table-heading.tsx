// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ComponentProps } from "react";
import { ArrowDown, ArrowUp, ArrowUpDown } from "lucide-react";
import { cn } from "@/lib/utils";

export type SortDirection = "asc" | "desc";

type SortableTableHeadingProps = Omit<ComponentProps<"th">, "aria-sort"> & {
  direction?: SortDirection;
  onSort: () => void;
};

export function SortableTableHeading({
  children,
  className,
  direction,
  onSort,
  ...props
}: SortableTableHeadingProps) {
  const Icon =
    direction === "asc"
      ? ArrowUp
      : direction === "desc"
        ? ArrowDown
        : ArrowUpDown;

  return (
    <th
      {...props}
      scope="col"
      aria-sort={
        direction === "asc"
          ? "ascending"
          : direction === "desc"
            ? "descending"
            : undefined
      }
      className={cn("p-2", className)}
    >
      <button
        type="button"
        onClick={onSort}
        className="table-sort-trigger inline-flex min-h-11 items-center gap-1 rounded border-0 bg-transparent px-1 py-0 whitespace-nowrap text-inherit hover:bg-transparent focus-visible:outline-2 focus-visible:outline-ring"
      >
        {children}
        <Icon
          aria-hidden="true"
          className={cn(
            "size-3.5 shrink-0",
            !direction && "text-muted-foreground",
          )}
        />
      </button>
    </th>
  );
}
