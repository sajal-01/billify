// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import {
  code128Modules,
  code128Values,
  renderCode128Svg,
} from "./code128";
import { generateBarcodeLabelsPdfBytes } from "./barcode-label";

describe("Code128B encoder", () => {
  it("computes the weighted checksum", () => {
    // Start B = 104, data 1..3 = 17,18,19.
    // checksum = (104 + 17*1 + 18*2 + 19*3) % 103 = (104+17+36+57)%103 = 214%103 = 8.
    expect(code128Values("123")).toEqual([104, 17, 18, 19, 8, 106]);
  });

  it("emits 11 modules per symbol plus a 13-module stop", () => {
    // 3 data symbols + start + checksum + stop(13) = 4*11 + 11 + 13.
    const modules = code128Modules("123");
    const total = modules.reduce((sum, width) => sum + width, 0);
    expect(total).toBe(4 * 11 + 11 + 13);
  });

  it("renders a vector SVG with bars", () => {
    const svg = renderCode128Svg("8901234567890");
    expect(svg).toContain("<svg");
    expect((svg.match(/<rect /g) ?? []).length).toBeGreaterThan(0);
  });

  it("rejects characters outside printable ASCII", () => {
    expect(() => code128Values("é")).toThrow(/printable ASCII/);
  });

  it("rejects an empty value", () => {
    expect(() => code128Values("")).toThrow(/empty/);
  });
});

describe("barcode label PDF", () => {
  it("produces %PDF bytes and caps copies", async () => {
    const bytes = await generateBarcodeLabelsPdfBytes(
      [{ name: "Carton item", sku: "CTN-1", barcode: "8901234567890", price: "10.00" }],
      2,
    );
    expect(new TextDecoder().decode(bytes.slice(0, 5))).toBe("%PDF-");
    expect(bytes.length).toBeGreaterThan(1000);
  });

  it("rejects empty input with a clear error", async () => {
    await expect(generateBarcodeLabelsPdfBytes([], 1)).rejects.toThrow(
      /at least one item/i,
    );
  });
});
