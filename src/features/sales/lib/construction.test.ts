// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import {
  buildConstructionLineInputs,
  cumulativeQty,
  exceedsContract,
  groupSubtotalsByPaise,
  percentComplete,
  qtyToThousandths,
  thousandthsToQty,
} from "@/features/sales/lib/construction";

describe("construction quantity helpers", () => {
  it("parses and formats thousandths without floats", () => {
    expect(qtyToThousandths("30")).toBe(30_000);
    expect(qtyToThousandths("30.5")).toBe(30_500);
    expect(qtyToThousandths("30.125")).toBe(30_125);
    expect(qtyToThousandths("")).toBe(0);
    expect(qtyToThousandths("nope")).toBeNull();
    expect(thousandthsToQty(30_500)).toBe("30.5");
    expect(thousandthsToQty(30_000)).toBe("30");
  });

  it("derives cumulative quantity and enforces the contract cap", () => {
    expect(cumulativeQty("60", "50")).toBe(110_000);
    expect(exceedsContract("60", "50", "100", false)).toBe(true);
    expect(exceedsContract("60", "50", "100", true)).toBe(false);
    expect(exceedsContract("60", "40", "100", false)).toBe(false);
    expect(exceedsContract("0", "1", "", false)).toBe(false);
  });

  it("derives percent complete against contract quantity", () => {
    expect(percentComplete("60", "30", "100")).toBe("90.00");
    expect(percentComplete("0", "30", "0")).toBe("0");
  });
});

describe("construction input helpers", () => {
  it("falls back to the invoice line quantity when this-bill is empty", () => {
    const built = buildConstructionLineInputs(
      [
        {
          group_id: "g1",
          boq_item_no: "BOQ-1",
          contract_qty: "100",
          this_bill_qty: "",
          is_variation: false,
        },
      ],
      [{ quantity: "12.5" }],
    );
    expect(built[0]).toEqual({
      line_no: 1,
      group_id: "g1",
      boq_item_no: "BOQ-1",
      contract_qty: "100",
      this_bill_qty: "12.5",
      is_variation: false,
    });
  });

  it("sums group subtotals in integer paise", () => {
    const totals = groupSubtotalsByPaise([
      { groupId: "g1", paise: 1000n },
      { groupId: "g1", paise: 250n },
      { groupId: "g2", paise: 500n },
    ]);
    expect(totals.get("g1")).toBe(1250n);
    expect(totals.get("g2")).toBe(500n);
  });
});
