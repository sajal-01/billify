// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Download, Printer, Share2, X, ZoomIn, ZoomOut } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import {
  useBusinessSettings,
  useDocumentTemplateConfig,
  useInvoiceTemplatePreference,
  useSaveDocumentTemplateConfig,
  useTemplateDesignSettings,
  useStates,
  useValidateAndEncodeImage,
} from "@/features/setup/api/setup-api";
import { ShareDocumentDialog } from "@/features/sharing/components/ShareDocumentDialog";
import { usePartyDetail } from "@/features/parties/api/parties-api";
import { documentShareMessage } from "@/features/reminders/reminder-templates";
import { useExportSalesInvoicePdf } from "@/features/sales/api/sales-api";
import { useExportPurchasePdf } from "@/features/purchases/api/purchases-api";
import {
  resolveDocumentMedia,
  useInvoiceBranding,
} from "@/features/sales/hooks/use-invoice-branding";
import {
  DynamicDocumentTemplateRenderer,
  ThermalReceiptPreview,
} from "@/features/sales/components/InvoicePreviewLayouts";
import {
  copyLabelText,
  defaultInvoiceCopies,
  INVOICE_COPY_LABELS,
  type PdfCopyLabel,
  type PdfTemplateKind,
} from "@/features/sales/pdf/invoice-doc-def";
import { useEditorLayout } from "@/features/documents/editor-layout";
import {
  generatePrintableDocumentPdfBytes,
  generateSalesInvoicePdfBytes,
} from "@/features/sales/pdf/pdf-generator";
import {
  mapPurchaseDtoToPrintable,
  mapSalesDtoToPrintable,
  normalizeInvoiceDesignTemplate,
  parseSavedPresets,
  parseTemplateMeta,
  resolveDefaultTemplateForDocType,
  resolveDefaultTitleForDoc,
  resolvePayNowAmount,
  TEMPLATE_CATALOG,
  type InvoiceDesignTemplate,
  type PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";
import {
  buildUpiPaymentUri,
  generateUpiQrSvg,
} from "@/features/sales/pdf/upi-qr";
import {
  einvoiceQrDataUrl,
  generateEinvoiceQrSvg,
} from "@/features/sales/pdf/einvoice-qr";
import { EinvoicePrintBlock } from "@/features/sales/components/EinvoicePrintBlock";
import {
  commands,
  type PurchaseBillDto,
  type SalesInvoiceDto,
} from "@/types/generated/bindings";

const ZOOM_CURSOR = `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cg fill='none' stroke-linecap='round'%3E%3Cpath d='M14 14l6 6M5 9h8M9 5v8' stroke='white' stroke-width='4'/%3E%3Ccircle cx='9' cy='9' r='7' stroke='white' stroke-width='4'/%3E%3Cpath d='M14 14l6 6M6 9h6M9 6v6' stroke='black' stroke-width='2'/%3E%3Ccircle cx='9' cy='9' r='7' stroke='black' stroke-width='2'/%3E%3C/g%3E%3C/svg%3E") 9 9, zoom-in`;

interface InvoicePrintPreviewDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  invoice?: SalesInvoiceDto;
  purchaseBill?: PurchaseBillDto;
  scope: QueryScope | null;
  sidebarMode?: boolean;
  /** B08: POS opens straight on the 80 mm thermal receipt. */
  initialPaper?: PdfTemplateKind;
}

export function InvoicePrintPreviewDialog({
  open,
  onOpenChange,
  invoice,
  purchaseBill,
  scope,
  sidebarMode = false,
  initialPaper,
}: InvoicePrintPreviewDialogProps) {
  const docScope: "sales" | "purchase" = invoice ? "sales" : "purchase";
  const docId = invoice?.id ?? purchaseBill?.id;
  const rawDocType =
    invoice?.doc_type ?? purchaseBill?.doc_type ?? "sales_invoice";

  const [paper, setPaper] = useState<PdfTemplateKind>(initialPaper ?? "a4");
  const [copySelection, setCopySelection] = useState<{
    sessionKey: string;
    labels: PdfCopyLabel[];
  } | null>(null);
  const [qrState, setQrState] = useState<{ uri: string; svg: string } | null>(
    null,
  );
  const [savedInfo, setSavedInfo] = useState<string | null>(null);
  const [shareOpen, setShareOpen] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [editMode, setEditMode] = useState(false);
  const [previewZoom, setPreviewZoom] = useState(1);
  const [previewPan, setPreviewPan] = useState({ x: 0, y: 0 });
  const [isPanning, setIsPanning] = useState(false);
  const panStart = useRef<{
    pointerId: number;
    pointerX: number;
    pointerY: number;
    panX: number;
    panY: number;
  } | null>(null);
  const previewViewport = useRef<HTMLDivElement>(null);

  const settingsQuery = useBusinessSettings(scope);
  const templatePrefQuery = useInvoiceTemplatePreference(scope);
  const templateDesignQuery = useTemplateDesignSettings(scope);
  const docConfigQuery = useDocumentTemplateConfig(scope, docScope, docId);
  const saveDocConfig = useSaveDocumentTemplateConfig(scope);
  const encodeImage = useValidateAndEncodeImage();
  const statesQuery = useStates();
  const exportSalesMutation = useExportSalesInvoicePdf();
  const exportPurchaseMutation = useExportPurchasePdf();

  // The imported IRP response is immutable and only needed for printing.
  const einvoiceQuery = useQuery({
    queryKey: ["einvoice-registration", invoice?.id ?? "none"],
    queryFn: () =>
      unwrapCommand(commands.getEinvoiceRegistration(invoice?.id ?? "")),
    enabled: open && Boolean(invoice),
  });
  const einvoiceRegistration = invoice ? (einvoiceQuery.data ?? null) : null;

  const business = settingsQuery.data?.profile;
  const partyQuery = usePartyDetail(scope, invoice?.party_id ?? purchaseBill?.vendor_id);
  const tplDesignData = templateDesignQuery.data;
  const docConfig = docConfigQuery.data;
  const defaultBranding = useInvoiceBranding(
    scope?.businessId ?? null,
    business?.logo_data_url,
    tplDesignData?.signature_data_url,
  );

  const activePresets = useMemo(
    () => parseSavedPresets(tplDesignData?.saved_presets_json),
    [tplDesignData?.saved_presets_json],
  );

  // P01 precedence: the document snapshot wins, then party default, then
  // business default. Later switches stay transient until the user saves.
  const layoutDocument = invoice
    ? ({ sales: invoice.id } as const)
    : purchaseBill
      ? ({ purchase: purchaseBill.id } as const)
      : null;
  const snapshotTemplate = useEditorLayout(
    layoutDocument,
    invoice?.business_id ?? purchaseBill?.business_id ?? business?.id ?? null,
    invoice?.party_id ?? purchaseBill?.vendor_id,
    rawDocType,
  );

  const baseDefaultTemplate =
    snapshotTemplate ??
    resolveDefaultTemplateForDocType(
      rawDocType,
      templatePrefQuery.data?.template_id ??
        tplDesignData?.default_sales_template,
    );

  // Editable design state hydrated from DB docConfig -> saved presets -> Settings without effect cascades
  interface PreviewDesignDraftState {
    sessionKey: string;
    designDraft: InvoiceDesignTemplate;
    accentDraft: string;
    titleDraft: string;
    logoMode: "default" | "custom" | "hidden";
    customLogoUrl: string | null;
    signatureMode: "default" | "custom" | "hidden";
    customSignatureUrl: string | null;
    metaDraft: PrintableTemplateMeta;
  }

  const sessionKey = `${open ? "open" : "closed"}:${docScope}:${docId ?? "none"}`;

  const baseDesignDraft = useMemo<
    Omit<PreviewDesignDraftState, "sessionKey">
  >(() => {
    const chosenTpl =
      snapshotTemplate ??
      (docConfig?.template_id
        ? normalizeInvoiceDesignTemplate(docConfig.template_id)
        : baseDefaultTemplate);
    const preset = activePresets[chosenTpl];
    const defaultAccent = normalizeHexColor(
      docConfig?.accent_color ??
        preset?.accent_color ??
        tplDesignData?.accent_color,
      "#1D4ED8",
    );
    const defaultTitle =
      docConfig?.document_title ??
      preset?.document_title ??
      resolveDefaultTitleForDoc(
        rawDocType,
        invoice?.document_kind ?? "tax_invoice",
        chosenTpl,
      );

    return {
      designDraft: chosenTpl,
      accentDraft: defaultAccent,
      titleDraft: defaultTitle,
      logoMode:
        docConfig?.logo_mode === "custom" || docConfig?.logo_mode === "hidden"
          ? docConfig.logo_mode
          : "default",
      customLogoUrl: docConfig?.logo_data_url ?? null,
      signatureMode:
        docConfig?.signature_mode === "custom" ||
        docConfig?.signature_mode === "hidden"
          ? docConfig.signature_mode
          : "default",
      customSignatureUrl: docConfig?.signature_data_url ?? null,
      metaDraft: parseTemplateMeta(docConfig?.meta_json, {
        country_of_supply: tplDesignData?.country_of_supply || "India",
        bank_account_holder:
          tplDesignData?.bank_account_holder ||
          business?.trade_name ||
          business?.legal_name ||
          "",
        bank_account_type: tplDesignData?.bank_account_type || "Current",
        cheque_favor_note:
          preset?.cheque_favor_note ?? tplDesignData?.default_cheque_note ?? "",
        declaration_text:
          preset?.declaration_text ??
          tplDesignData?.default_declaration ??
          undefined,
        terms_text: preset?.terms_text ?? business?.invoice_terms ?? "",
        additional_notes:
          preset?.additional_notes ??
          invoice?.notes ??
          purchaseBill?.notes ??
          "",
        hide_bank_details: Boolean(preset?.hide_bank_details),
        hide_upi_details: Boolean(preset?.hide_upi_details),
      }),
    };
  }, [
    docConfig,
    snapshotTemplate,
    baseDefaultTemplate,
    activePresets,
    tplDesignData,
    rawDocType,
    invoice?.document_kind,
    invoice?.notes,
    purchaseBill?.notes,
    business?.trade_name,
    business?.legal_name,
    business?.invoice_terms,
  ]);

  const [draftOverride, setDraftOverride] =
    useState<PreviewDesignDraftState | null>(null);

  const activeDraft =
    draftOverride && draftOverride.sessionKey === sessionKey
      ? draftOverride
      : { sessionKey, ...baseDesignDraft };

  const {
    designDraft,
    accentDraft,
    titleDraft,
    logoMode,
    customLogoUrl,
    signatureMode,
    customSignatureUrl,
    metaDraft,
  } = activeDraft;

  function updateActiveDraft(
    updater: (prev: PreviewDesignDraftState) => PreviewDesignDraftState,
  ) {
    setDraftOverride((prev) => {
      const base =
        prev && prev.sessionKey === sessionKey
          ? prev
          : { sessionKey, ...baseDesignDraft };
      return updater(base);
    });
  }

  const setDesignDraft = (next: InvoiceDesignTemplate) =>
    updateActiveDraft((prev) => ({ ...prev, designDraft: next }));
  const setAccentDraft = (next: string) =>
    updateActiveDraft((prev) => ({ ...prev, accentDraft: next }));
  const setTitleDraft = (next: string) =>
    updateActiveDraft((prev) => ({ ...prev, titleDraft: next }));
  const setLogoMode = (next: "default" | "custom" | "hidden") =>
    updateActiveDraft((prev) => ({ ...prev, logoMode: next }));
  const setCustomLogoUrl = (next: string | null) =>
    updateActiveDraft((prev) => ({ ...prev, customLogoUrl: next }));
  const setSignatureMode = (next: "default" | "custom" | "hidden") =>
    updateActiveDraft((prev) => ({ ...prev, signatureMode: next }));
  const setCustomSignatureUrl = (next: string | null) =>
    updateActiveDraft((prev) => ({ ...prev, customSignatureUrl: next }));
  const setMetaDraft = (
    updater:
      | PrintableTemplateMeta
      | ((prev: PrintableTemplateMeta) => PrintableTemplateMeta),
  ) =>
    updateActiveDraft((prev) => ({
      ...prev,
      metaDraft:
        typeof updater === "function" ? updater(prev.metaDraft) : updater,
    }));

  // The print options dialog defaults goods to three copies and services to
  // two. The quick sidebar preview has no copy selector, so it stays single.
  const defaultCopies: PdfCopyLabel[] =
    invoice && !sidebarMode ? defaultInvoiceCopies(invoice) : ["original"];
  const selectedCopies =
    copySelection?.sessionKey === sessionKey
      ? copySelection.labels
      : defaultCopies;

  function toggleCopy(label: PdfCopyLabel) {
    setCopySelection((prev) => {
      const base =
        prev?.sessionKey === sessionKey ? prev.labels : defaultCopies;
      const next = base.includes(label)
        ? base.filter((item) => item !== label)
        : INVOICE_COPY_LABELS.filter(
            (item) => item === label || base.includes(item),
          );
      return { sessionKey, labels: [...next] };
    });
  }

  function changeDesignDraft(raw: string) {
    const next = normalizeInvoiceDesignTemplate(raw);
    setDesignDraft(next);
    setTitleDraft(
      activePresets[next]?.document_title ||
        resolveDefaultTitleForDoc(
          rawDocType,
          invoice?.document_kind ?? "tax_invoice",
          next,
        ),
    );
  }

  const stateNames = useMemo(() => {
    const map: Record<string, string> = {};
    for (const s of statesQuery.data ?? []) {
      map[s.code] = s.name;
    }
    return map;
  }, [statesQuery.data]);

  const printableDoc = useMemo(() => {
    if (!business) return null;
    if (invoice) return mapSalesDtoToPrintable(invoice, business, metaDraft);
    if (purchaseBill) {
      return mapPurchaseDtoToPrintable(purchaseBill, business, metaDraft);
    }
    return null;
  }, [business, invoice, purchaseBill, metaDraft]);

  const effectiveLogoUrl = resolveDocumentMedia(
    logoMode,
    customLogoUrl,
    defaultBranding.logoUrl,
  );
  const effectiveSignatureUrl = resolveDocumentMedia(
    signatureMode,
    customSignatureUrl,
    defaultBranding.signatureUrl,
  );

  const payeeName =
    printableDoc?.issuerName ??
    business?.trade_name?.trim() ??
    business?.legal_name ??
    "Supplier";

  const upiUri = useMemo(
    () =>
      buildUpiPaymentUri({
        upiId: business?.bank_upi_id,
        payeeName,
        amount: printableDoc ? resolvePayNowAmount(printableDoc) : "0.00",
        docNumber: printableDoc?.docNumber ?? null,
      }),
    [
      business?.bank_upi_id,
      payeeName,
      printableDoc,
    ],
  );

  useEffect(() => {
    if (!open || !upiUri) {
      return;
    }
    let active = true;
    void generateUpiQrSvg(upiUri)
      .then((svg) => {
        if (active) setQrState({ uri: upiUri, svg });
      })
      .catch(() => {
        if (active) setQrState(null);
      });
    return () => {
      active = false;
    };
  }, [open, upiUri]);

  const upiQrSvg =
    open && upiUri && qrState?.uri === upiUri ? qrState.svg : null;

  const [einvoiceQrState, setEinvoiceQrState] = useState<{
    payload: string;
    svg: string;
  } | null>(null);
  const signedEinvoiceQr = einvoiceRegistration?.signed_qr ?? null;

  useEffect(() => {
    if (!open || !signedEinvoiceQr) {
      return;
    }
    let active = true;
    void generateEinvoiceQrSvg(signedEinvoiceQr)
      .then((svg) => {
        if (active) setEinvoiceQrState({ payload: signedEinvoiceQr, svg });
      })
      .catch(() => {
        if (active) setEinvoiceQrState(null);
      });
    return () => {
      active = false;
    };
  }, [open, signedEinvoiceQr]);

  const einvoiceQrSvg =
    open && signedEinvoiceQr && einvoiceQrState?.payload === signedEinvoiceQr
      ? einvoiceQrState.svg
      : null;

  async function handleLogoFileChange(file: File) {
    setExportError(null);
    try {
      const buf = Array.from(new Uint8Array(await file.arrayBuffer()));
      const dataUrl = await encodeImage.mutateAsync(buf);
      setLogoMode("custom");
      setCustomLogoUrl(dataUrl);
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError ? err.message : "Unable to load selected logo.",
      );
    }
  }

  async function handleSignatureFileChange(file: File) {
    setExportError(null);
    try {
      const buf = Array.from(new Uint8Array(await file.arrayBuffer()));
      const dataUrl = await encodeImage.mutateAsync(buf);
      setSignatureMode("custom");
      setCustomSignatureUrl(dataUrl);
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError
          ? err.message
          : "Unable to load selected signature.",
      );
    }
  }

  const isBrandingLoading =
    templateDesignQuery.isLoading ||
    docConfigQuery.isLoading ||
    (Boolean(invoice) && einvoiceQuery.isLoading);

  async function handleSaveTemplateChanges() {
    if (!docId || isBrandingLoading) return;
    setSavedInfo(null);
    setExportError(null);
    try {
      await saveDocConfig.mutateAsync({
        doc_scope: docScope,
        doc_id: docId,
        template_id: designDraft,
        accent_color: normalizeHexColor(accentDraft, "#1D4ED8"),
        document_title: titleDraft.trim() || null,
        meta_json: JSON.stringify(metaDraft),
        logo_mode: logoMode,
        logo_data_url: logoMode === "custom" ? customLogoUrl : null,
        signature_mode: signatureMode,
        signature_data_url:
          signatureMode === "custom" ? customSignatureUrl : null,
      });
      setSavedInfo(
        "Template layout, logo/signature, and editable fields saved.",
      );
      setEditMode(false);
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError
          ? err.message
          : "Unable to save template changes.",
      );
    }
  }

  async function handleSavePdf() {
    if (!business || !printableDoc || isBrandingLoading) return;
    if (selectedCopies.length === 0) return;
    // Thermal receipts are single-copy; A4/A5 honour the selected copy set.
    const copies: PdfCopyLabel[] =
      paper === "thermal80" ? [selectedCopies[0]!] : selectedCopies;
    const primaryCopy = copies[0] ?? "original";
    const exportCopyLabel = copies.length === 1 ? primaryCopy : "multi";
    setSavedInfo(null);
    setExportError(null);
    try {
      if (invoice) {
        const bytes = await generateSalesInvoicePdfBytes({
          invoice,
          business,
          stateNames,
          template: paper,
          copyLabel: primaryCopy,
          copyLabels: copies,
          design: designDraft,
          accentColor: accentDraft,
          documentTitle: titleDraft,
          logoDataUrl: effectiveLogoUrl,
          signatureDataUrl: effectiveSignatureUrl,
          meta: metaDraft,
          einvoice: einvoiceRegistration,
        });
        const result = await exportSalesMutation.mutateAsync({
          invoice_id: invoice.id,
          template: paper,
          copy_label: exportCopyLabel,
          pdf_bytes: Array.from(bytes),
        });
        setSavedInfo(
          `Saved ${result.file_name} (${result.size_bytes} bytes) to ${result.export_path}`,
        );
      } else if (purchaseBill) {
        const bytes = await generatePrintableDocumentPdfBytes({
          doc: printableDoc,
          business,
          stateNames,
          design: designDraft,
          template: paper === "a5" ? "a5" : "a4",
          copyLabel: primaryCopy,
          copyLabels: copies,
          accentColor: accentDraft,
          docTitle: titleDraft,
          logoDataUrl: effectiveLogoUrl,
          signatureDataUrl: effectiveSignatureUrl,
          meta: metaDraft,
        });
        const result = await exportPurchaseMutation.mutateAsync({
          bill_id: purchaseBill.id,
          template: paper === "a5" ? "a5" : "a4",
          copy_label: exportCopyLabel,
          pdf_bytes: Array.from(bytes),
        });
        setSavedInfo(
          `Saved ${result.file_name} (${result.size_bytes} bytes) to ${result.export_path}`,
        );
      }
    } catch (err: unknown) {
      if (err instanceof IpcError && err.code === "DIALOG_CANCELLED") return;
      setExportError(
        err instanceof IpcError
          ? err.message
          : "Unable to generate or export document PDF.",
      );
    }
  }

  const activeCopyLabel = selectedCopies[0] ?? "original";
  const copyBadge = copyLabelText(activeCopyLabel, invoice);

  const qrImgSrc = upiQrSvg
    ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(upiQrSvg)}`
    : null;

  const isModernBlueShell =
    paper !== "thermal80" && designDraft === "modern_blue";

  const sheetWidthClass =
    paper === "thermal80"
      ? "mx-auto w-full max-w-[320px] overflow-hidden p-3 text-xs"
      : paper === "a5"
        ? `mx-auto w-full max-w-[600px] text-xs ${isModernBlueShell ? "p-0" : "p-2"}`
        : `mx-auto w-full max-w-[840px] text-sm ${isModernBlueShell ? "p-0" : "p-2"}`;

  const isExporting =
    exportSalesMutation.isPending || exportPurchaseMutation.isPending;

  const isCustomCardTemplate = designDraft === "classic" && Boolean(invoice);
  void isCustomCardTemplate;

  const activeTemplateName =
    TEMPLATE_CATALOG.find((t) => t.id === designDraft)?.name ?? "Template";

  function changePreviewZoom(delta: number) {
    const nextZoom = Math.min(2.5, Math.max(0.6, previewZoom + delta));
    setPreviewZoom(nextZoom);
    if (nextZoom <= 1) setPreviewPan({ x: 0, y: 0 });
  }

  function handleShare() {
    if (!printableDoc) return;
    setSavedInfo(null);
    setExportError(null);
    setShareOpen(true);
  }

  function renderPreviewSheet() {
    if (!business || !printableDoc) {
      return <p role="status">Loading business profile…</p>;
    }
    if (isBrandingLoading) {
      return <p role="status">Loading document branding…</p>;
    }

    return (
      <div
        data-testid="invoice-print-sheet"
        data-template={paper}
        data-design={designDraft}
        className={`invoice-print-sheet relative rounded-lg border border-slate-300 bg-white text-slate-900 shadow-sm ${sheetWidthClass}`}
      >
        {printableDoc.status !== "issued" &&
          printableDoc.status !== "posted" && (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center"
            >
              <span className="rotate-[-28deg] text-5xl font-bold tracking-widest uppercase opacity-15">
                {printableDoc.status === "cancelled" ? "CANCELLED" : "DRAFT"}
              </span>
            </div>
          )}
        {paper === "thermal80" && invoice ? (
          <ThermalReceiptPreview
            invoice={invoice}
            business={business}
            stateNames={stateNames}
            payeeName={payeeName}
            docTitle={titleDraft}
            copyBadge={copyBadge}
            safeLogo={effectiveLogoUrl}
            safeSignature={effectiveSignatureUrl}
            qrImgSrc={qrImgSrc}
          />
        ) : (
          <DynamicDocumentTemplateRenderer
            design={designDraft}
            doc={printableDoc}
            business={business}
            templateSettings={tplDesignData}
            stateNames={stateNames}
            docTitle={titleDraft}
            copyBadge={copyBadge}
            accentColor={accentDraft}
            safeLogo={effectiveLogoUrl}
            safeSignature={effectiveSignatureUrl}
            logoMode={logoMode}
            signatureMode={signatureMode}
            qrImgSrc={qrImgSrc}
            meta={metaDraft}
            editMode={editMode}
            rawSalesInvoice={invoice}
            onTitleChange={setTitleDraft}
            onMetaChange={(patch) =>
              setMetaDraft((prev) => ({ ...prev, ...patch }))
            }
            onLogoFileChange={(file) => {
              void handleLogoFileChange(file);
            }}
            onLogoModeChange={(mode) => {
              setLogoMode(mode);
              if (mode === "default") setCustomLogoUrl(null);
            }}
            onSignatureFileChange={(file) => {
              void handleSignatureFileChange(file);
            }}
            onSignatureModeChange={(mode) => {
              setSignatureMode(mode);
              if (mode === "default") setCustomSignatureUrl(null);
            }}
          />
        )}
        {invoice && (
          <EinvoicePrintBlock
            registration={einvoiceRegistration}
            qrSrc={einvoiceQrSvg ? einvoiceQrDataUrl(einvoiceQrSvg) : null}
          />
        )}
      </div>
    );
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {sidebarMode ? (
        <SheetContent
          side="right"
          initialFocus={previewViewport}
          showCloseButton={false}
          className="h-[calc(100dvh-var(--window-titlebar-height,0px))] max-h-[calc(100dvh-var(--window-titlebar-height,0px))] w-full overflow-hidden border-border bg-background p-0 text-foreground sm:w-[min(85vw,56rem)] sm:max-w-none"
        >
          <SheetTitle className="sr-only">Invoice preview</SheetTitle>
          <SheetDescription className="sr-only">
            Scroll to view the invoice, double-click to zoom, and drag while
            zoomed to pan. Use the controls to print, share, or save a PDF.
          </SheetDescription>
          {(savedInfo || exportError) && (
            <div className="absolute top-4 left-4 z-20 max-w-[min(80%,36rem)]">
              {savedInfo && (
                <p
                  role="status"
                  className="m-0 rounded-md border border-success bg-background/95 p-2 text-xs text-success shadow-lg"
                >
                  {savedInfo}
                </p>
              )}
              {exportError && (
                <p
                  role="alert"
                  className="m-0 rounded-md border border-destructive bg-background/95 p-2 text-xs text-destructive shadow-lg"
                >
                  {exportError}
                </p>
              )}
            </div>
          )}
          <div className="min-h-0 flex-1 overflow-hidden pt-8">
            <div
              ref={previewViewport}
              className={`h-full overflow-auto px-4 pt-6 pb-28 sm:px-8 ${previewZoom > 1 ? "invoice-preview-pan-surface cursor-grab active:cursor-grabbing" : ""}`}
              style={{
                touchAction: previewZoom > 1 ? "none" : "pan-x pan-y",
                cursor:
                  previewZoom > 1
                    ? isPanning
                      ? "grabbing"
                      : "grab"
                    : ZOOM_CURSOR,
              }}
              onDoubleClick={() => {
                const nextZoom = previewZoom > 1 ? 1 : 2;
                setPreviewZoom(nextZoom);
                if (nextZoom === 1) setPreviewPan({ x: 0, y: 0 });
              }}
              onPointerDown={(event) => {
                if (previewZoom <= 1) return;
                event.preventDefault();
                event.currentTarget.setPointerCapture(event.pointerId);
                panStart.current = {
                  pointerId: event.pointerId,
                  pointerX: event.clientX,
                  pointerY: event.clientY,
                  panX: previewPan.x,
                  panY: previewPan.y,
                };
                setIsPanning(true);
              }}
              onPointerMove={(event) => {
                const start = panStart.current;
                if (!start || start.pointerId !== event.pointerId) return;
                setPreviewPan({
                  x: start.panX + event.clientX - start.pointerX,
                  y: start.panY + event.clientY - start.pointerY,
                });
              }}
              onPointerUp={() => {
                panStart.current = null;
                setIsPanning(false);
              }}
              onPointerCancel={() => {
                panStart.current = null;
                setIsPanning(false);
              }}
              onLostPointerCapture={() => {
                panStart.current = null;
                setIsPanning(false);
              }}
            >
              <div className="flex min-h-full w-full items-start justify-center">
                <div
                  className={`w-full origin-top ${isPanning ? "duration-0" : "transition-transform duration-150"}`}
                  style={{
                    transform: `translate(${previewPan.x}px, ${previewPan.y}px) scale(${previewZoom})`,
                  }}
                >
                  {renderPreviewSheet()}
                </div>
              </div>
            </div>
          </div>
          <div
            role="group"
            aria-label="Invoice preview controls"
            className="absolute bottom-8 left-1/2 z-20 flex -translate-x-1/2 items-center gap-1 rounded-full border border-border bg-popover/95 px-2 py-1.5 text-popover-foreground shadow-2xl backdrop-blur-md"
          >
            <label className="sr-only" htmlFor="sidebar_preview_layout">
              Preview layout
            </label>
            <select
              id="sidebar_preview_layout"
              aria-label="Preview layout"
              value={designDraft}
              onChange={(e) => changeDesignDraft(e.target.value)}
              className="h-9 max-w-[9.5rem] rounded-full border border-border bg-transparent px-2 text-xs font-semibold"
            >
              {TEMPLATE_CATALOG.map((tpl) => (
                <option key={tpl.id} value={tpl.id}>
                  {tpl.shortLabel}
                </option>
              ))}
            </select>
            <span aria-hidden="true" className="mx-1 h-6 w-px bg-border" />
            <button
              type="button"
              className="flex size-10 items-center justify-center rounded-full transition hover:bg-primary/10 disabled:opacity-40"
              aria-label="Zoom out"
              title="Zoom out"
              disabled={previewZoom <= 0.6}
              onClick={() => changePreviewZoom(-0.2)}
            >
              <ZoomOut aria-hidden="true" className="size-5" />
            </button>
            <span className="w-12 text-center text-xs font-semibold tabular-nums">
              {Math.round(previewZoom * 100)}%
            </span>
            <button
              type="button"
              className="flex size-10 items-center justify-center rounded-full transition hover:bg-primary/10 disabled:opacity-40"
              aria-label="Zoom in"
              title="Zoom in"
              disabled={previewZoom >= 2.5}
              onClick={() => changePreviewZoom(0.2)}
            >
              <ZoomIn aria-hidden="true" className="size-5" />
            </button>
            <button
              type="button"
              className="flex size-10 items-center justify-center rounded-full transition hover:bg-primary/10 disabled:opacity-40"
              aria-label="Close"
              title="Close"
              onClick={() => onOpenChange(false)}
            >
              <X aria-hidden="true" className="size-5" />
            </button>
            <span aria-hidden="true" className="mx-1 h-6 w-px bg-border" />
            <button
              type="button"
              className="flex size-10 items-center justify-center rounded-full transition hover:bg-primary/10 disabled:opacity-40"
              aria-label="Print invoice"
              title="Print invoice"
              disabled={!printableDoc || isBrandingLoading}
              onClick={() => window.print()}
            >
              <Printer aria-hidden="true" className="size-5" />
            </button>
            <button
              type="button"
              className="flex size-10 items-center justify-center rounded-full transition hover:bg-primary/10 disabled:opacity-40"
              aria-label="Share invoice"
              title="Share invoice"
              disabled={!printableDoc}
              onClick={() => void handleShare()}
            >
              <Share2 aria-hidden="true" className="size-5" />
            </button>
            <button
              type="button"
              className="flex size-10 items-center justify-center rounded-full transition hover:bg-primary/10 disabled:opacity-40"
              aria-label="Download invoice PDF"
              title="Download invoice PDF"
              disabled={!printableDoc || isBrandingLoading || isExporting}
              onClick={() => void handleSavePdf()}
            >
              <Download aria-hidden="true" className="size-5" />
            </button>
          </div>
        </SheetContent>
      ) : (
        <DialogContent
          showCloseButton={false}
          className="max-h-[calc(100dvh-1rem)] overflow-y-auto sm:max-w-5xl"
        >
          <DialogHeader className="no-print">
            <DialogTitle>Print &amp; Export PDF</DialogTitle>
            <DialogDescription>
              Preview and edit using the <strong>{activeTemplateName}</strong>{" "}
              layout, print via system dialog, or save an offline PDF.
            </DialogDescription>
          </DialogHeader>

          <div className="no-print flex flex-wrap items-end justify-between gap-3 border-b border-border pb-3">
            <div className="flex flex-wrap gap-3">
              <div>
                <label
                  htmlFor="pdf_design_template"
                  className="block text-xs font-medium"
                >
                  Template layout
                </label>
                <select
                  id="pdf_design_template"
                  value={designDraft}
                  onChange={(e) => changeDesignDraft(e.target.value)}
                  className="mt-1 min-h-11 rounded-md border border-input bg-background px-2.5 py-2 text-sm"
                >
                  {TEMPLATE_CATALOG.map((tpl) => (
                    <option key={tpl.id} value={tpl.id}>
                      {tpl.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label
                  htmlFor="pdf_template"
                  className="block text-xs font-medium"
                >
                  Paper template
                </label>
                <select
                  id="pdf_template"
                  value={paper}
                  onChange={(e) => setPaper(e.target.value as PdfTemplateKind)}
                  className="mt-1 min-h-11 rounded-md border border-input bg-background px-2.5 py-2 text-sm"
                >
                  <option value="a4">A4 Standard GST</option>
                  <option value="a5">A5 Compact GST</option>
                  {invoice && (
                    <option value="thermal80">Thermal 80 mm Receipt</option>
                  )}
                </select>
              </div>

              <fieldset>
                <legend className="block text-xs font-medium">
                  Copies (Rule 48)
                </legend>
                <div className="mt-1 flex min-h-11 flex-wrap items-center gap-x-4 gap-y-1">
                  {INVOICE_COPY_LABELS.map((label) => (
                    <label
                      key={label}
                      className="flex items-center gap-1.5 text-sm"
                    >
                      <input
                        type="checkbox"
                        checked={selectedCopies.includes(label)}
                        onChange={() => toggleCopy(label)}
                      />
                      {copyLabelText(label, invoice)}
                    </label>
                  ))}
                </div>
              </fieldset>

              {editMode && (
                <div>
                  <label
                    htmlFor="preview_accent_color"
                    className="block text-xs font-medium"
                  >
                    Accent colour
                  </label>
                  <input
                    id="preview_accent_color"
                    type="color"
                    value={normalizeHexColor(accentDraft)}
                    onChange={(e) =>
                      setAccentDraft(e.target.value.toUpperCase())
                    }
                    className="mt-1 h-11 w-14 cursor-pointer rounded border border-input bg-background p-1"
                  />
                </div>
              )}
            </div>

            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                aria-pressed={editMode}
                onClick={() => setEditMode((m) => !m)}
                className={`min-h-11 min-w-11 ${
                  editMode ? "border-primary bg-primary/10 font-semibold" : ""
                }`}
              >
                {editMode ? "Done editing" : "Edit template data"}
              </button>
              {editMode && docId && (
                <button
                  aria-busy={saveDocConfig.isPending}
                  type="button"
                  disabled={isBrandingLoading || saveDocConfig.isPending}
                  onClick={() => {
                    void handleSaveTemplateChanges();
                  }}
                  className="min-h-11 min-w-11 bg-primary text-primary-foreground"
                >
                  {saveDocConfig.isPending
                    ? "Saving…"
                    : "Save template changes"}
                </button>
              )}
              <button
                type="button"
                disabled={!printableDoc || isBrandingLoading}
                onClick={() => window.print()}
                className="min-h-11 min-w-11"
              >
                Print invoice
              </button>
              <button
                type="button"
                disabled={
                  !printableDoc ||
                  isBrandingLoading ||
                  isExporting ||
                  selectedCopies.length === 0
                }
                onClick={() => {
                  void handleSavePdf();
                }}
                className="min-h-11 min-w-11 bg-primary text-primary-foreground"
              >
                {isExporting ? "Generating PDF…" : "Save PDF"}
              </button>
            </div>
          </div>

          {selectedCopies.length === 0 && (
            <p role="status" className="no-print text-xs text-destructive">
              Select at least one copy to export a PDF.
            </p>
          )}

          {savedInfo && (
            <p
              role="status"
              className="no-print rounded border border-success p-2 text-xs text-success"
            >
              {savedInfo}
            </p>
          )}
          {exportError && (
            <p
              role="alert"
              className="no-print rounded border border-destructive p-2 text-xs text-destructive"
            >
              {exportError}
            </p>
          )}

          <p className="no-print text-xs text-muted-foreground">
            Choose a destination in the native Save dialog. On platforms where
            native save dialogs are unavailable, PDFs are saved to the app
            exports folder.
          </p>

          {renderPreviewSheet()}
        </DialogContent>
      )}
      <ShareDocumentDialog
        open={shareOpen}
        onOpenChange={setShareOpen}
        scope={scope}
        document={
          invoice
            ? { kind: "sales_invoice", invoice }
            : purchaseBill
              ? { kind: "purchase_bill", bill: purchaseBill }
              : null
        }
        partyName={
          invoice?.party_name_snapshot ??
          purchaseBill?.vendor_name_snapshot ??
          ""
        }
        partyPhone={partyQuery.data?.phone ?? null}
        partyEmail={partyQuery.data?.email ?? null}
        initialMessage={documentShareMessage({
          documentLabel:
            invoice?.doc_type === "proforma_invoice"
              ? "Proforma Invoice"
              : purchaseBill?.doc_type === "purchase_order"
                ? "Purchase Order"
                : invoice?.doc_type === "quotation"
                  ? "Quotation"
                  : invoice?.doc_type === "delivery_challan"
                    ? "Delivery Challan"
                    : "Invoice",
          documentNumber:
            invoice?.doc_number ?? purchaseBill?.doc_number ?? null,
          partyName:
            invoice?.party_name_snapshot ??
            purchaseBill?.vendor_name_snapshot ??
            "",
          amount: invoice?.grand_total ?? purchaseBill?.grand_total ?? "0.00",
          businessName:
            business?.trade_name?.trim() ||
            business?.legal_name ||
            "Business",
          language: "en",
        })}
        subject={`Invoice ${invoice?.doc_number ?? purchaseBill?.doc_number ?? ""}`.trim()}
      />
    </Dialog>
  );
}
