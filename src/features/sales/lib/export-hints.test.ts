// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import { exportHints } from "./export-hints";

describe("export hints", () => {
  it("shows the e-way hint only for goods above ₹50,000", () => {
    expect(
      exportHints({
        grandTotal: "50000.00",
        hasGoods: true,
        einvoiceApplicable: false,
      }).ewayMayApply,
    ).toBe(false);
    expect(
      exportHints({
        grandTotal: "50000.01",
        hasGoods: true,
        einvoiceApplicable: false,
      }).ewayMayApply,
    ).toBe(true);
    expect(
      exportHints({
        grandTotal: "90000.00",
        hasGoods: false,
        einvoiceApplicable: false,
      }).ewayMayApply,
    ).toBe(false);
  });

  it("shows the e-invoice hint from the business setting", () => {
    expect(
      exportHints({
        grandTotal: "100.00",
        hasGoods: true,
        einvoiceApplicable: true,
      }).einvoiceMayApply,
    ).toBe(true);
  });
});
