// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import type { SortDirection } from "@/components/ui/sortable-table-heading";

export function exactPaymentAmount(value: string) {
  const [whole, fraction = ""] = value.split(".");
  return BigInt(whole + fraction.padEnd(2, "0"));
}

const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

export function usePaymentTableSort<Key extends string>(initial?: Key) {
  const [sort, setSort] = useState<{
    key: Key;
    direction: SortDirection;
  } | null>(initial ? { key: initial, direction: "asc" } : null);

  return {
    header(key: Key) {
      return {
        direction: sort?.key === key ? sort.direction : undefined,
        onSort: () =>
          setSort((previous) => ({
            key,
            direction:
              previous?.key === key && previous.direction === "asc"
                ? "desc"
                : "asc",
          })),
      };
    },
    rows<Row>(rows: Row[], value: (row: Row, key: Key) => string | bigint) {
      if (!sort) return rows;
      return [...rows].sort((a, b) => {
        const left = value(a, sort.key);
        const right = value(b, sort.key);
        const order =
          typeof left === "bigint" && typeof right === "bigint"
            ? left < right
              ? -1
              : left > right
                ? 1
                : 0
            : collator.compare(String(left), String(right));
        return sort.direction === "asc" ? order : -order;
      });
    },
  };
}
