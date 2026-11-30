// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import QRCode from "qrcode";

const POSITIVE_MONEY_REGEX = /^(?!0+(\.0{1,2})?$)\d+(\.\d{1,2})?$/;

export interface UpiUriParams {
  upiId: string | null | undefined;
  payeeName: string;
  amount: string;
  docNumber?: string | null;
}

/**
 * Builds an NPCI UPI deep-link URI strictly from decimal rupee strings.
 * Returns null if no valid UPI ID is configured or the payable amount is non-positive.
 */
export function buildUpiPaymentUri({
  upiId,
  payeeName,
  amount,
  docNumber,
}: UpiUriParams): string | null {
  const pa = upiId?.trim();
  if (!pa || !pa.includes("@")) {
    return null;
  }

  const normalizedAmount = amount.trim();
  if (!POSITIVE_MONEY_REGEX.test(normalizedAmount)) {
    return null;
  }

  const params = new URLSearchParams({
    pa,
    pn: payeeName.trim().slice(0, 60) || "Payee",
    am: normalizedAmount,
    cu: "INR",
  });
  if (docNumber?.trim()) {
    params.set("tn", `Invoice ${docNumber.trim()}`.slice(0, 50));
  }
  return `upi://pay?${params.toString()}`;
}

/**
 * Generates a vector QR code SVG offline with zero canvas dependency.
 */
export async function generateUpiQrSvg(uri: string): Promise<string> {
  return QRCode.toString(uri, {
    type: "svg",
    margin: 1,
    width: 112,
    errorCorrectionLevel: "M",
  });
}
