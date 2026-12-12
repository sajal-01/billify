// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { cn } from "@/lib/utils";
import { SelectAllLines } from "./SelectAllLines";

export function useTableSelection<T>(
  rows: readonly T[],
  getId: (row: T) => string,
) {
  const [selected, setSelected] = useState<ReadonlySet<string>>(
    () => new Set(),
  );
  const availableIds = rows.map(getId);
  const selectedCount = availableIds.filter((id) => selected.has(id)).length;
  const all = availableIds.length > 0 && selectedCount === availableIds.length;

  return {
    all,
    mixed: selectedCount > 0 && !all,
    empty: availableIds.length === 0,
    has: (id: string) => selected.has(id),
    setRow: (id: string, checked: boolean) => {
      setSelected((previous) => {
        const next = new Set(previous);
        if (checked) next.add(id);
        else next.delete(id);
        return next;
      });
    },
    setAll: (checked: boolean) => {
      setSelected((previous) => {
        const next = new Set(previous);
        for (const id of availableIds) {
          if (checked) next.add(id);
          else next.delete(id);
        }
        return next;
      });
    },
  };
}

type Selection = ReturnType<typeof useTableSelection>;
const cellStyle =
  "table-selection-cell w-10 px-2 py-2 text-center align-middle";

export function TableSelectAll({
  selection,
  className,
}: {
  selection: Selection;
  className?: string;
}) {
  return (
    <th scope="col" className={cn(cellStyle, className)}>
      <SelectAllLines
        all={selection.all}
        mixed={selection.mixed}
        disabled={selection.empty}
        onChange={selection.setAll}
        label="Select all rows"
      />
    </th>
  );
}

export function TableSelectRow({
  selection,
  rowId,
  label,
  className,
}: {
  selection: Selection;
  rowId: string;
  label: string;
  className?: string;
}) {
  return (
    <td
      className={cn(cellStyle, className)}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
    >
      <input
        type="checkbox"
        aria-label={/^select\b/i.test(label) ? label : `Select ${label}`}
        checked={selection.has(rowId)}
        onChange={(event) =>
          selection.setRow(rowId, event.currentTarget.checked)
        }
        className="size-4 cursor-pointer align-middle accent-primary"
      />
    </td>
  );
}
