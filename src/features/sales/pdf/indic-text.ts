// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { Content } from "pdfmake/interfaces";

const DEVANAGARI_SEGMENT_REGEX = /([\u0900-\u097F][\u0900-\u097F\s]*)/g;
const HAS_DEVANAGARI_REGEX = /[\u0900-\u097F]/;

/**
 * Splits mixed Latin/INR and Devanagari strings so Devanagari runs render using
 * the bundled NotoSansDevanagari font while Latin/₹ stay on NotoSans.
 */
export function richPdfText(text: string): string | Content[] {
  if (!HAS_DEVANAGARI_REGEX.test(text)) {
    return text;
  }
  const parts = text.split(DEVANAGARI_SEGMENT_REGEX).filter((p) => p.length > 0);
  if (parts.length === 1) {
    return [{ text: parts[0], font: "NotoSansDevanagari" }];
  }
  return parts.map((part) =>
    HAS_DEVANAGARI_REGEX.test(part)
      ? { text: part, font: "NotoSansDevanagari" }
      : { text: part },
  );
}

/**
 * Formats integer basis points (e.g. 1800 -> "18%", 250 -> "2.5%") without floats.
 */
export function formatBpsRate(bps: number): string {
  const whole = Math.floor(bps / 100);
  const rem = bps % 100;
  if (rem === 0) {
    return `${whole}%`;
  }
  const trimmedFrac = String(rem).padStart(2, "0").replace(/0+$/, "");
  return `${whole}.${trimmedFrac}%`;
}
