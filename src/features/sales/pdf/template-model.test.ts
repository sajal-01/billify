// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import {
  PRESET_ACCENT_COLORS,
  contrastRatio,
  rgbToHex,
} from "@/components/common/ColorWheelPicker";
import {
  TEMPLATE_CATALOG,
  formatDocumentNumberWithRevision,
  resolveAccentPalette,
  resolvePayNowAmount,
  type PrintableDocumentModel,
} from "./template-model";

const AA_NORMAL_TEXT = 4.5;

function expectAa(fg: string, bg: string, label: string) {
  expect(contrastRatio(fg, bg), `${label}: ${fg} on ${bg}`).toBeGreaterThanOrEqual(
    AA_NORMAL_TEXT,
  );
}

describe("P05 accent contrast", () => {
  it.each(
    PRESET_ACCENT_COLORS.map(({ label, hex }) => [label, hex] as const),
  )("meets WCAG AA for the preset %s accent", (_label, hex) => {
    expectAa(resolveAccentPalette(hex).textOnAccent, hex, _label);
  });

  it.each(
    TEMPLATE_CATALOG.map(({ id, suggestedAccent }) => [id, suggestedAccent] as const),
  )("meets WCAG AA for the %s suggested accent", (id, hex) => {
    expectAa(resolveAccentPalette(hex).textOnAccent, hex, id);
  });

  it("meets WCAG AA across a sampled 24-bit accent grid", () => {
    const steps = Array.from({ length: 16 }, (_, i) => i * 17);
    for (const r of steps) {
      for (const g of steps) {
        for (const b of steps) {
          const accent = rgbToHex(r, g, b);
          const text = resolveAccentPalette(accent).textOnAccent;
          expectAa(text, accent, "grid");
        }
      }
    }
  });

  it("covers the worst-case mid-luminance background", () => {
    // Around this luminance neither white nor the slate tone clears AA, so the
    // utility must fall back to pure black rather than ship unreadable text.
    const accent = "#0284C7";
    expect(resolveAccentPalette(accent).textOnAccent).toBe("#000000");
    expectAa("#000000", accent, "mid-luminance");
  });
});

function payNowDoc(
  grandTotal: string,
  advanceRequested: string | null,
): PrintableDocumentModel {
  return {
    docType: "proforma_invoice",
    grandTotal,
    commercial: advanceRequested
      ? ({ advance_requested: advanceRequested } as PrintableDocumentModel["commercial"])
      : null,
  } as unknown as PrintableDocumentModel;
}

describe("proforma pay-now amount", () => {
  it("uses the advance requested when it is positive", () => {
    expect(resolvePayNowAmount(payNowDoc("1180.00", "500.00"))).toBe("500.00");
  });

  it("falls back to the grand total when no advance is set", () => {
    expect(resolvePayNowAmount(payNowDoc("1180.00", null))).toBe("1180.00");
    expect(resolvePayNowAmount(payNowDoc("1180.00", "0.00"))).toBe("1180.00");
  });

  it("formats quotation revisions only when revision is greater than zero", () => {
    expect(formatDocumentNumberWithRevision("QT-0012", 0)).toBe("QT-0012");
    expect(formatDocumentNumberWithRevision("QT-0012", 2)).toBe("QT-0012 Rev 2");
  });
});
