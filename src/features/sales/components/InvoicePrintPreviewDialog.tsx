// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import { IpcError } from "@/lib/ipc";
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
import { useExportSalesInvoicePdf } from "@/features/sales/api/sales-api";
import { useExportPurchasePdf } from "@/features/purchases/api/purchases-api";
import {
  DynamicDocumentTemplateRenderer,
  ThermalReceiptPreview,
} from "@/features/sales/components/InvoicePreviewLayouts";
import {
  resolveCopyBadge,
  type PdfCopyLabel,
  type PdfTemplateKind,
} from "@/features/sales/pdf/invoice-doc-def";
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
  TEMPLATE_CATALOG,
  type InvoiceDesignTemplate,
  type PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";
import { buildUpiPaymentUri, generateUpiQrSvg } from "@/features/sales/pdf/upi-qr";
import type {
  PurchaseBillDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";

interface InvoicePrintPreviewDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  invoice?: SalesInvoiceDto;
  purchaseBill?: PurchaseBillDto;
  scope: QueryScope | null;
}

export function InvoicePrintPreviewDialog({
  open,
  onOpenChange,
  invoice,
  purchaseBill,
  scope,
}: InvoicePrintPreviewDialogProps) {
  const docScope: "sales" | "purchase" = invoice ? "sales" : "purchase";
  const docId = invoice?.id ?? purchaseBill?.id;
  const rawDocType =
    invoice?.doc_type ?? purchaseBill?.doc_type ?? "sales_invoice";

  const [paper, setPaper] = useState<PdfTemplateKind>("a4");
  const [copyLabel, setCopyLabel] = useState<PdfCopyLabel>("original");
  const [qrState, setQrState] = useState<{ uri: string; svg: string } | null>(
    null,
  );
  const [savedInfo, setSavedInfo] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [editMode, setEditMode] = useState(false);

  const settingsQuery = useBusinessSettings(scope);
  const templatePrefQuery = useInvoiceTemplatePreference(scope);
  const templateDesignQuery = useTemplateDesignSettings(scope);
  const docConfigQuery = useDocumentTemplateConfig(scope, docScope, docId);
  const saveDocConfig = useSaveDocumentTemplateConfig(scope);
  const encodeImage = useValidateAndEncodeImage();
  const statesQuery = useStates();
  const exportSalesMutation = useExportSalesInvoicePdf();
  const exportPurchaseMutation = useExportPurchasePdf();

  const business = settingsQuery.data?.profile;
  const tplDesignData = templateDesignQuery.data;
  const docConfig = docConfigQuery.data;

  const baseDefaultTemplate = resolveDefaultTemplateForDocType(
    rawDocType,
    templatePrefQuery.data?.template_id ?? tplDesignData?.default_sales_template,
  );
  const activePresets = useMemo(
    () => parseSavedPresets(tplDesignData?.saved_presets_json),
    [tplDesignData?.saved_presets_json],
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

  const baseDesignDraft = useMemo<Omit<PreviewDesignDraftState, "sessionKey">>(() => {
    const chosenTpl = docConfig?.template_id
      ? normalizeInvoiceDesignTemplate(docConfig.template_id)
      : baseDefaultTemplate;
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

  const effectiveLogoUrl =
    logoMode === "hidden"
      ? null
      : logoMode === "custom"
        ? customLogoUrl
        : business?.logo_data_url ?? null;

  const effectiveSignatureUrl =
    signatureMode === "hidden"
      ? null
      : signatureMode === "custom"
        ? customSignatureUrl
        : tplDesignData?.signature_data_url ?? null;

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
        amount: printableDoc?.grandTotal ?? "0.00",
        docNumber: printableDoc?.docNumber ?? null,
      }),
    [
      business?.bank_upi_id,
      payeeName,
      printableDoc?.grandTotal,
      printableDoc?.docNumber,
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

  async function handleSaveTemplateChanges() {
    if (!docId) return;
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
      setSavedInfo("Template layout, logo/signature, and editable fields saved.");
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
    if (!business || !printableDoc) return;
    setSavedInfo(null);
    setExportError(null);
    try {
      if (invoice) {
        const bytes = await generateSalesInvoicePdfBytes({
          invoice,
          business,
          stateNames,
          template: paper,
          copyLabel,
          design: designDraft,
          accentColor: accentDraft,
          documentTitle: titleDraft,
          logoDataUrl: effectiveLogoUrl,
          signatureDataUrl: effectiveSignatureUrl,
          meta: metaDraft,
        });
        const result = await exportSalesMutation.mutateAsync({
          invoice_id: invoice.id,
          template: paper,
          copy_label: copyLabel,
          pdf_bytes: Array.from(bytes),
        });
        setSavedInfo(
          `Saved ${result.file_name} (${result.size_bytes} bytes) to app exports folder: ${result.export_path}`,
        );
      } else if (purchaseBill) {
        const bytes = await generatePrintableDocumentPdfBytes({
          doc: printableDoc,
          business,
          stateNames,
          design: designDraft,
          template: paper === "a5" ? "a5" : "a4",
          copyLabel,
          accentColor: accentDraft,
          docTitle: titleDraft,
          logoDataUrl: effectiveLogoUrl,
          signatureDataUrl: effectiveSignatureUrl,
          meta: metaDraft,
        });
        const result = await exportPurchaseMutation.mutateAsync({
          bill_id: purchaseBill.id,
          template: paper === "a5" ? "a5" : "a4",
          copy_label: copyLabel,
          pdf_bytes: Array.from(bytes),
        });
        setSavedInfo(
          `Saved ${result.file_name} (${result.size_bytes} bytes) to app exports folder: ${result.export_path}`,
        );
      }
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError
          ? err.message
          : "Unable to generate or export document PDF.",
      );
    }
  }

  const copyBadge = invoice
    ? resolveCopyBadge(copyLabel, invoice)
    : copyLabel === "original"
      ? "ORIGINAL FOR RECIPIENT"
      : copyLabel === "duplicate"
        ? "DUPLICATE"
        : "TRIPLICATE FOR SUPPLIER";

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

  const isCustomCardTemplate =
    designDraft === "classic" && Boolean(invoice);
  void isCustomCardTemplate;

  const activeTemplateName =
    TEMPLATE_CATALOG.find((t) => t.id === designDraft)?.name ?? "Template";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[92dvh] overflow-y-auto sm:max-w-5xl">
        <DialogHeader className="no-print">
          <DialogTitle>Print &amp; Export PDF</DialogTitle>
          <DialogDescription>
            Preview and edit using the{" "}
            <strong>{activeTemplateName}</strong> layout, print via system
            dialog, or save an offline PDF.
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
                onChange={(e) => {
                  const next = normalizeInvoiceDesignTemplate(e.target.value);
                  setDesignDraft(next);
                  setTitleDraft(
                    activePresets[next]?.document_title ||
                      resolveDefaultTitleForDoc(
                        rawDocType,
                        invoice?.document_kind ?? "tax_invoice",
                        next,
                      ),
                  );
                }}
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

            <div>
              <label htmlFor="pdf_copy" className="block text-xs font-medium">
                Copy label (Rule 48)
              </label>
              <select
                id="pdf_copy"
                value={copyLabel}
                onChange={(e) => setCopyLabel(e.target.value as PdfCopyLabel)}
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-2.5 py-2 text-sm"
              >
                <option value="original">Original for Recipient</option>
                <option value="duplicate">Duplicate</option>
                <option value="triplicate">Triplicate for Supplier</option>
              </select>
            </div>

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
                type="button"
                disabled={saveDocConfig.isPending}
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
              onClick={() => window.print()}
              className="min-h-11 min-w-11"
            >
              Print invoice
            </button>
            <button
              type="button"
              disabled={!business || isExporting}
              onClick={() => {
                void handleSavePdf();
              }}
              className="min-h-11 min-w-11 bg-primary text-primary-foreground"
            >
              {isExporting ? "Generating PDF…" : "Save PDF"}
            </button>
          </div>
        </div>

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
          PDFs save to the app-managed exports directory because native file-save
          dialogs remain deferred due to an upstream Linux GTK dependency
          conflict.
        </p>

        {!business || !printableDoc ? (
          <p role="status">Loading business profile…</p>
        ) : (
          <div
            data-testid="invoice-print-sheet"
            data-template={paper}
            data-design={designDraft}
            className={`invoice-print-sheet relative rounded-lg border border-border bg-white text-slate-900 ${sheetWidthClass}`}
            style={{
              fontFamily:
                '"Inter Variable", "Noto Sans", "Noto Sans Devanagari", sans-serif',
            }}
          >
            {printableDoc.status !== "issued" &&
              printableDoc.status !== "posted" && (
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center"
                >
                  <span className="rotate-[-28deg] text-5xl font-bold tracking-widest uppercase opacity-15">
                    {printableDoc.status === "cancelled"
                      ? "CANCELLED"
                      : "DRAFT"}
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
                logoMode={logoMode === "hidden" ? "hidden" : logoMode}
                signatureMode={
                  signatureMode === "hidden" ? "hidden" : signatureMode
                }
                qrImgSrc={qrImgSrc}
                meta={metaDraft}
                editMode={editMode}
                rawSalesInvoice={invoice}
                onTitleChange={setTitleDraft}
                onMetaChange={(patch) =>
                  setMetaDraft((prev) => ({ ...prev, ...patch }))
                }
                onLogoFileChange={(f) => {
                  void handleLogoFileChange(f);
                }}
                onLogoModeChange={(mode) => {
                  setLogoMode(mode);
                  if (mode !== "default") return;
                  setCustomLogoUrl(null);
                }}
                onSignatureFileChange={(f) => {
                  void handleSignatureFileChange(f);
                }}
                onSignatureModeChange={(mode) => {
                  setSignatureMode(mode);
                  if (mode !== "default") return;
                  setCustomSignatureUrl(null);
                }}
              />
            )}
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
