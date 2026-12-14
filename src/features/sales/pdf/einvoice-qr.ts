// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import QRCode from "qrcode";

/**
 * Renders the IRP signed QR payload as a vector SVG offline with zero canvas
 * dependency. The signed payload is already an opaque string from the portal.
 */
export async function generateEinvoiceQrSvg(
  signedQr: string,
): Promise<string> {
  return QRCode.toString(signedQr, {
    type: "svg",
    margin: 1,
    width: 160,
    errorCorrectionLevel: "M",
  });
}

/** Mirrors the UPI QR data-URL construction so both print paths behave alike. */
export function einvoiceQrDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
