// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import { formatDate, formatINR, formatQuantity, fyOf } from ".";

describe("exact money", () => {
  it.each([
    ["1234567.50", "₹12,34,567.50"],
    ["0", "₹0.00"],
    ["-0.00", "₹0.00"],
    ["-0.01", "-₹0.01"],
    ["12.5", "₹12.50"],
    ["1000", "₹1,000.00"],
    ["900719925474099312345.67", "₹90,07,19,92,54,74,09,93,12,345.67"],
  ])("formats %s", (input, output) => expect(formatINR(input)).toBe(output));
  it.each([
    "",
    " 1",
    "1 ",
    "+1",
    "01",
    ".5",
    "1.",
    "1e3",
    "NaN",
    "Infinity",
    "1,000",
    "1.001",
    "--1",
  ])("rejects %s", (input) => {
    expect(() => formatINR(input)).toThrow();
  });
  it("rejects runtime numbers", () =>
    expect(() => formatINR(12 as unknown as string)).toThrow());
});

describe("quantity", () => {
  it.each([
    ["1234567.000123", "12,34,567.000123"],
    ["-1000.50", "-1,000.50"],
    ["-0.000", "0.000"],
    ["12", "12"],
  ])("formats %s", (input, output) =>
    expect(formatQuantity(input)).toBe(output),
  );
  it("rejects exponent input", () =>
    expect(() => formatQuantity("1e-8")).toThrow());
});

describe("calendar dates", () => {
  it.each([
    ["2026-04-01", "01/04/2026"],
    ["2000-02-29", "29/02/2000"],
    ["0001-01-01", "01/01/0001"],
  ])("displays %s", (input, output) => expect(formatDate(input)).toBe(output));
  it.each([
    "1900-02-29",
    "2026-02-29",
    "2026-04-31",
    "2026-00-01",
    "2026-13-01",
    "2026-01-00",
    "0000-01-01",
    "2026-1-01",
    "2026-01-01T00:00:00Z",
    "invalid",
  ])("rejects %s", (input) => expect(() => formatDate(input)).toThrow());
  it("handles FY boundaries and custom starts", () => {
    expect(fyOf("2026-03-31")).toBe("2025-26");
    expect(fyOf("2026-04-01")).toBe("2026-27");
    expect(fyOf("2026-01-01", 1)).toBe("2026-27");
    expect(fyOf("2099-12-31")).toBe("2099-00");
    expect(fyOf("2026-06-30", 7)).toBe("2025-26");
  });
  it.each([0, 13, 1.5, NaN])("rejects start month %s", (month) =>
    expect(() => fyOf("2026-01-01", month)).toThrow(),
  );
  it("validates FY dates", () => expect(() => fyOf("2026-02-30")).toThrow());
});
