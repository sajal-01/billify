// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  type InvoiceDesignTemplate,
  type PrintableDocumentModel,
  type PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";

import type {
  BusinessProfileDto,
  SalesInvoiceDto,
  TemplateDesignSettingsDto,
} from "@/types/generated/bindings";

export interface InvoicePreviewLayoutProps {
  invoice: SalesInvoiceDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  payeeName: string;
  docTitle: string;
  copyBadge: string;
  safeLogo: string | null;
  qrImgSrc: string | null;
  accentColor?: string | null;
  safeSignature?: string | null;
  logoMode?: "default" | "custom" | "hidden";
  signatureMode?: "default" | "custom" | "hidden";
  meta?: PrintableTemplateMeta;
  editMode?: boolean;
  onTitleChange?: (next: string) => void;
  onMetaChange?: (patch: Partial<PrintableTemplateMeta>) => void;
  onLogoFileChange?: (file: File) => void;
  onLogoModeChange?: (mode: "default" | "hidden") => void;
  onSignatureFileChange?: (file: File) => void;
  onSignatureModeChange?: (mode: "default" | "hidden") => void;
}

export interface DynamicDocumentTemplateRendererProps {
  design: InvoiceDesignTemplate;
  doc: PrintableDocumentModel;
  business: BusinessProfileDto;
  templateSettings?: TemplateDesignSettingsDto | null;
  stateNames: Record<string, string>;
  docTitle: string;
  copyBadge: string;
  accentColor: string;
  safeLogo: string | null;
  safeSignature: string | null;
  logoMode: "default" | "custom" | "hidden";
  signatureMode: "default" | "custom" | "hidden";
  qrImgSrc: string | null;
  meta: PrintableTemplateMeta;
  editMode: boolean;
  rawSalesInvoice?: SalesInvoiceDto;
  onTitleChange?: (next: string) => void;
  onMetaChange?: (patch: Partial<PrintableTemplateMeta>) => void;
  onLogoFileChange?: (file: File) => void;
  onLogoModeChange?: (mode: "default" | "hidden") => void;
  onSignatureFileChange?: (file: File) => void;
  onSignatureModeChange?: (mode: "default" | "hidden") => void;
}
