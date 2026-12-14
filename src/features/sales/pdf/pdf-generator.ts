// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type {
  TDocumentDefinitions,
  TFontDictionary,
  TVirtualFileSystem,
} from "pdfmake/interfaces";
import {
  buildInvoicePdfCopiesDefinition,
  buildPrintablePdfCopiesDefinition,
  type InvoiceDesignTemplate,
  type PdfCopyLabel,
  type PdfTemplateKind,
} from "./invoice-doc-def";
import { buildLedgerPdfDefinition } from "./ledger-doc-def";
import type {
  PrintableDocumentModel,
  PrintableTemplateMeta,
} from "./template-model";
import { resolvePayNowAmount } from "./template-model";
import { buildUpiPaymentUri, generateUpiQrSvg } from "./upi-qr";
import { generateEinvoiceQrSvg } from "./einvoice-qr";
import type {
  BusinessProfileDto,
  EinvoiceRegistrationDto,
  PartyLedgerDto,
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
  design?: InvoiceDesignTemplate;
  accentColor?: string;
  documentTitle?: string;
  logoDataUrl?: string | null;
  signatureDataUrl?: string | null;
  meta?: PrintableTemplateMeta;
  /** Prints every listed copy into one PDF when more than one is supplied. */
  copyLabels?: readonly PdfCopyLabel[];
  /** Imported IRP registration; its signed QR is rendered into every copy. */
  einvoice?: EinvoiceRegistrationDto | null;
  /** Optional pre-rendered QR SVG; generated from signed_qr when omitted. */
  einvoiceQrSvg?: string | null;
}

async function renderDocDefinitionToBytes(
  docDef: TDocumentDefinitions,
): Promise<Uint8Array> {
  const pdfMake = await getPdfMakeClient();
  const created = pdfMake.createPdf(docDef);
  const buf = await created.getBuffer();
  return new Uint8Array(buf);
}

export async function generateSalesInvoicePdfBytes(
  input: GenerateInvoicePdfInput,
): Promise<Uint8Array> {
  const payeeName = input.business.trade_name?.trim() || input.business.legal_name;
  // The legacy path receives the raw DTO, so honour an explicit proforma
  // advance without doing any money arithmetic in the frontend.
  const legacyAdvance =
    input.invoice.doc_type === "proforma_invoice"
      ? input.invoice.commercial?.advance_requested
      : undefined;
  const legacyPayNow =
    legacyAdvance && !/^0(?:\.0+)?$/.test(legacyAdvance.trim())
      ? legacyAdvance
      : input.invoice.grand_total;
  const upiUri = buildUpiPaymentUri({
    upiId: input.business.bank_upi_id,
    payeeName,
    amount: legacyPayNow,
    docNumber: input.invoice.doc_number,
  });
  const upiQrSvg = upiUri ? await generateUpiQrSvg(upiUri) : null;
  const einvoiceQrSvg =
    input.einvoiceQrSvg ??
    (input.einvoice?.signed_qr
      ? await generateEinvoiceQrSvg(input.einvoice.signed_qr)
      : null);

  const docDef = buildInvoicePdfCopiesDefinition({
    ...input,
    copyLabels: input.copyLabels ?? [input.copyLabel],
    upiQrSvg,
    einvoiceQrSvg,
  });
  return renderDocDefinitionToBytes(docDef);
}

export async function generatePrintableDocumentPdfBytes(input: {
  doc: PrintableDocumentModel;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  design: InvoiceDesignTemplate;
  template: "a4" | "a5";
  copyLabel: PdfCopyLabel;
  accentColor: string;
  docTitle: string;
  logoDataUrl: string | null;
  signatureDataUrl: string | null;
  meta: PrintableTemplateMeta;
  copyLabels?: readonly PdfCopyLabel[];
}): Promise<Uint8Array> {
  const upiUri = buildUpiPaymentUri({
    upiId: input.business.bank_upi_id,
    payeeName: input.doc.issuerName,
    amount: resolvePayNowAmount(input.doc),
    docNumber: input.doc.docNumber,
  });
  const upiQrSvg = upiUri ? await generateUpiQrSvg(upiUri) : null;

  const docDef = buildPrintablePdfCopiesDefinition({
    ...input,
    copyLabels: input.copyLabels ?? [input.copyLabel],
    upiQrSvg,
  });
  return renderDocDefinitionToBytes(docDef);
}

export interface GenerateLedgerPdfInput {
  ledger: PartyLedgerDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
}

export async function generatePartyLedgerPdfBytes(
  input: GenerateLedgerPdfInput,
): Promise<Uint8Array> {
  const docDef = buildLedgerPdfDefinition(input);
  return renderDocDefinitionToBytes(docDef);
}
