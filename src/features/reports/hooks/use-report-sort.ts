// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";

import type { SortDirection } from "@/components/ui/sortable-table-heading";

export function exactReportDecimal(value: string) {
  // Reports use two places for money and up to three for quantities.
  const [whole, fraction = ""] = value.split(".");
  return BigInt(whole + fraction.padEnd(3, "0"));
}
type Sort<Key> = { key: Key; direction: SortDirection };
type SortValue = bigint | string | null | undefined;

const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

export function useReportSort<Key extends string | number>(
  initial?: Sort<Key>,
) {
  const [sort, setSort] = useState(initial);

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
    rows<Row>(rows: Row[], value: (row: Row, key: Key) => SortValue) {
      if (!sort) return rows;
      return [...rows].sort((a, b) => {
        const left = value(a, sort.key);
        const right = value(b, sort.key);
        if (left == null || left === "")
          return right == null || right === "" ? 0 : 1;
        if (right == null || right === "") return -1;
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
