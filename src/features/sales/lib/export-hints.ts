// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

function moneyToPaise(raw: string): bigint | null {
  const [whole = "", fraction = ""] = raw.trim().split(".");
  if (!/^\d+$/.test(whole) || (fraction && !/^\d{1,2}$/.test(fraction))) {
    return null;
  }
  return BigInt(whole) * 100n + BigInt(fraction.padEnd(2, "0"));
}

export interface ExportHintInput {
  grandTotal: string;
  hasGoods: boolean;
  einvoiceApplicable: boolean;
}

export interface ExportHints {
  ewayMayApply: boolean;
  einvoiceMayApply: boolean;
}

/**
 * Non-blocking hints only. These are not determinations of legal applicability.
 */
export function exportHints({
  grandTotal,
  hasGoods,
  einvoiceApplicable,
}: ExportHintInput): ExportHints {
  const paise = moneyToPaise(grandTotal);
  return {
    ewayMayApply: hasGoods && paise !== null && paise > 5_000_000n,
    einvoiceMayApply: einvoiceApplicable,
  };
}
