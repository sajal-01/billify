// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

export const WALLY_INVOICE_REVIEW_PARAM = "wallyInvoiceReview";
export const WALLY_INVOICE_ACCEPT = ".csv,.xlsx,.docx,.pdf,.png,.jpg,.jpeg";
export const WALLY_INVOICE_MAX_BYTES = 5 * 1024 * 1024;

export function validateWallyInvoice(file: Pick<File, "name" | "size">) {
  const extension = /\.[^.]+$/.exec(file.name.toLowerCase())?.[0];
  if (!extension || !WALLY_INVOICE_ACCEPT.split(",").includes(extension)) {
    return "Choose a CSV, XLSX, DOCX, PDF, PNG, or JPEG invoice.";
  }
  if (file.size === 0) return "Choose an invoice that is not empty.";
  if (file.size > WALLY_INVOICE_MAX_BYTES)
    return "Choose an invoice of 5 MiB or less.";
  return null;
}
