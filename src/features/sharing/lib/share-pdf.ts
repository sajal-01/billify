// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

/**
 * Builds the offline PDF bytes a share dialog saves (B09).
 *
 * Reuses the existing frontend pdfmake generators so a shared PDF is the same
 * document the print dialog produces. The authoritative numbers still come
 * from the DTOs Rust returned; this module only lays them out.
 */

import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import { resolveSafeLogoDataUrl, type PdfCopyLabel } from "@/features/sales/pdf/invoice-doc-def";
import {
  generatePartyLedgerPdfBytes,
  generatePrintableDocumentPdfBytes,
  generateSalesInvoicePdfBytes,
} from "@/features/sales/pdf/pdf-generator";
import {
  emptyTemplateMeta,
  mapPurchaseDtoToPrintable,
  normalizeInvoiceDesignTemplate,
  resolveDefaultTemplateForDocType,
} from "@/features/sales/pdf/template-model";
import type {
  BusinessProfileDto,
  PartyLedgerDto,
  PurchaseBillDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";

export type ShareDocument =
  | { kind: "sales_invoice"; invoice: SalesInvoiceDto }
  | { kind: "purchase_bill"; bill: PurchaseBillDto }
  | { kind: "ledger"; ledger: PartyLedgerDto };

export interface SharePdfBuildContext {
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  /** The business's default sales template preference, when loaded. */
  defaultSalesTemplateId?: string | null;
}

export async function buildSharePdfBytes(
  doc: ShareDocument,
  ctx: SharePdfBuildContext,
): Promise<Uint8Array> {
  const { business, stateNames } = ctx;
  if (doc.kind === "sales_invoice") {
    const design = resolveDefaultTemplateForDocType(
      doc.invoice.doc_type,
      ctx.defaultSalesTemplateId,
    );
    const accent =
      design === "modern_blue" ? "#1D4ED8" : "#1E293B";
    return generateSalesInvoicePdfBytes({
      invoice: doc.invoice,
      business,
      stateNames,
      template: "a4",
      copyLabel: "original",
      design,
      accentColor: normalizeHexColor(accent, "#1E293B"),
      logoDataUrl: resolveSafeLogoDataUrl(business.logo_data_url),
      meta: emptyTemplateMeta(),
    });
  }
  if (doc.kind === "purchase_bill") {
    const design = resolveDefaultTemplateForDocType(doc.bill.doc_type);
    const meta = emptyTemplateMeta();
    const printable = mapPurchaseDtoToPrintable(doc.bill, business, meta);
    return generatePrintableDocumentPdfBytes({
      doc: printable,
      business,
      stateNames,
      design: normalizeInvoiceDesignTemplate(design),
      template: "a4",
      copyLabel: "original",
      accentColor: "#1E293B",
      docTitle:
        doc.bill.doc_type === "purchase_order" ? "Purchase Order" : "Purchase Bill",
      logoDataUrl: resolveSafeLogoDataUrl(business.logo_data_url),
      signatureDataUrl: null,
      meta,
    });
  }
  return generatePartyLedgerPdfBytes({
    ledger: doc.ledger,
    business,
    stateNames,
  });
}

export function shareCopyLabel(): PdfCopyLabel {
  return "original";
}

/** A simple base64 encoder for PDF bytes (chunked, no binary strings). */
export function bytesToNumberArray(bytes: Uint8Array): number[] {
  return Array.from(bytes);
}
