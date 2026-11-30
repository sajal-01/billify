// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type {
  TDocumentDefinitions,
  TFontDictionary,
  TVirtualFileSystem,
} from "pdfmake/interfaces";
import {
  buildInvoicePdfDefinition,
  type PdfCopyLabel,
  type PdfTemplateKind,
} from "./invoice-doc-def";
import { buildUpiPaymentUri, generateUpiQrSvg } from "./upi-qr";
import type {
  BusinessProfileDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";

interface PdfMakeClient {
  createPdf: (docDefinition: TDocumentDefinitions) => {
    getBuffer: () => Promise<Uint8Array>;
  };
  addFonts: (fonts: TFontDictionary) => void;
  addVirtualFileSystem?: (vfs: TVirtualFileSystem) => void;
}

let fontsRegistered = false;

async function getPdfMakeClient(): Promise<PdfMakeClient> {
  const mod = (await import("pdfmake/build/pdfmake")) as unknown as {
    default?: PdfMakeClient;
  } & PdfMakeClient;
  const pdfMake =
    mod.default && typeof mod.default.createPdf === "function"
      ? mod.default
      : mod;

  if (!fontsRegistered) {
    const { getBundledPdfFonts } = await import("./fonts");
    const bundled = getBundledPdfFonts();
    if (typeof pdfMake.addVirtualFileSystem === "function") {
      pdfMake.addVirtualFileSystem(bundled.vfs);
    }
    pdfMake.addFonts(bundled.fonts);
    fontsRegistered = true;
  }

  return pdfMake;
}

export interface GenerateInvoicePdfInput {
  invoice: SalesInvoiceDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  template: PdfTemplateKind;
  copyLabel: PdfCopyLabel;
}

export async function generateSalesInvoicePdfBytes(
  input: GenerateInvoicePdfInput,
): Promise<Uint8Array> {
  const payeeName = input.business.trade_name?.trim() || input.business.legal_name;
  const upiUri = buildUpiPaymentUri({
    upiId: input.business.bank_upi_id,
    payeeName,
    amount: input.invoice.grand_total,
    docNumber: input.invoice.doc_number,
  });
  const upiQrSvg = upiUri ? await generateUpiQrSvg(upiUri) : null;

  const docDef = buildInvoicePdfDefinition({
    ...input,
    upiQrSvg,
  });
  const pdfMake = await getPdfMakeClient();
  const created = pdfMake.createPdf(docDef);
  const buf = await created.getBuffer();
  return new Uint8Array(buf);
}
