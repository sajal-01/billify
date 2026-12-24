// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  templateForConfigWrite,
  useEditorLayout,
} from "@/features/documents/editor-layout";
import { Save, Send } from "lucide-react";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DocumentLineItemsSection,
  DocumentTemplateFieldsPanel,
  ItemPicker,
  QuickAddPartyDialog,
  SelectWithAddNew,
  type DocumentTemplateDraftState,
} from "@/components";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import { BatchTrackingFields } from "@/components/common/BatchTrackingFields";
import { VariantGridDialog } from "@/components/common/VariantGridDialog";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import { useWorkGuard } from "@/features/updates/api/updates-api";
import {
  emptyTemplateMeta,
  normalizeInvoiceDesignTemplate,
  parseSavedPresets,
  parseTemplateMeta,
  resolveDefaultTemplateForDocType,
} from "@/features/sales/pdf/template-model";
import { formatINR } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import {
  discardWallyInvoice,
  getWallyInvoiceReview,
  type InvoiceReview,
} from "@/features/wally/api/wally-api";
import { WALLY_INVOICE_REVIEW_PARAM } from "@/features/wally/lib/invoice-review";
import { useUIStore } from "@/stores/ui-store";
import { useInvoiceBranding } from "@/features/sales/hooks/use-invoice-branding";
import {
  useBusinessSettings,
  useDocumentTemplateConfig,
  useSaveDocumentTemplateConfig,
  useStates,
  useTemplateDesignSettings,
  useValidateAndEncodeImage,
} from "@/features/setup/api/setup-api";
import { usePartiesList } from "@/features/parties/api/parties-api";
import { useWarehouses } from "@/features/inventory/api/inventory-api";
import { useInvoicePreview } from "@/features/sales/api/sales-api";
import {
  formatLastPoRateHint,
  useCreatePurchaseDraft,
  useLastPoRates,
  usePostPurchaseBill,
  usePurchaseBillDetail,
  usePurchaseBillsList,
  useSavePurchaseCommercialDetails,
  useUpdatePurchaseDraft,
  useVendorInvoiceDuplicateCheck,
} from "@/features/purchases/api/purchases-api";
import {
  bpsToPercentString,
  percentStringToBps,
  purchaseBillFormSchema,
  purchaseOrderCommercialDetails,
  type PurchaseBillFormValues,
  type PurchaseLineFormValues,
} from "@/features/purchases/schemas/purchase-schema";
import { commands } from "@/types/generated/bindings";
import type {
  InvoicePreviewInput,
  ItemDto,
  PartyDto,
  PreviewDiscount,
  PreviewRegistrationType,
  PreviewTaxTreatment,
  PurchaseBillInput,
} from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function emptyPurchaseLine(): PurchaseLineFormValues {
  return {
    item_id: "",
    item_name: "",
    hsn_sac: "",
    unit_code: "PCS",
    unit_options: [],
    gst_rate_bps: 1800,
    cess_bps: 0,
    quantity: "",
    unit_price: "",
    discount_kind: "none",
    discount_value: "",
    tax_inclusive: false,
    treatment: "taxable",
    is_service: false,
    itc_eligibility: "eligible",
    itc_reason: "",
    vendor_part_code: "",
    required_by_date: "",
  };
}

function purchaseItemFields(item: ItemDto) {
  return {
    item_id: item.id,
    item_name: item.name,
    hsn_sac: item.hsn_sac_code ?? "",
    unit_code: item.unit_code,
    unit_options: [
      { unit_code: item.unit_code, conversion_ratio_thousandths: 1000 },
      ...item.alternate_units.map((alt) => ({
        unit_code: alt.unit_code,
        unit_description: alt.unit_description,
        conversion_ratio_thousandths: alt.conversion_ratio_thousandths,
      })),
    ],
    gst_rate_bps: item.tax_rate_bps ?? 0,
    cess_bps: item.cess_bps ?? 0,
    is_service: item.is_service,
    tax_inclusive: item.tax_inclusive,
  };
}

async function resolveInvoiceMatches(review: InvoiceReview) {
  const itemIds = [...new Set(review.lines.flatMap((line) => line.item_id ? [line.item_id] : []))];
  const [vendor, items] = await Promise.all([
    review.vendor_id
      ? unwrapCommand(commands.getParty(review.vendor_id)).catch(() => null)
      : null,
    Promise.all(itemIds.map((id) => unwrapCommand(commands.getItem(id)).catch(() => null))),
  ]);
  return {
    vendor: vendor?.is_active && !vendor.deleted_at &&
      (vendor.party_type === "vendor" || vendor.party_type === "both") ? vendor : null,
    items: new Map(items.flatMap((item) =>
      item?.is_active && !item.deleted_at && !item.is_variant_parent ? [[item.id, item] as const] : [],
    )),
  };
}

type InvoiceImportStatus = {
  key: string;
  result: "applied" | "blocked" | "unavailable";
  supplier?: string;
  warnings?: string[];
};

function emptyPurchaseOrderFields() {
  return {
    delivery_location: "",
    expected_delivery_date: "",
    vendor_quote_ref: "",
    vendor_quote_date: "",
    indent_no: "",
    cost_centre: "",
    advance_percent: "",
    net_days: "",
    freight_paid_by: "" as const,
    packing_terms: "",
    insurance_terms: "",
    quality_requirements: "",
    test_certificate_required: false,
    approved_by: "",
    approved_on: "",
  };
}

function workflowStatusLabel(status: string): string {
  const spaced = status.replace(/_/g, " ");
  return spaced ? spaced.charAt(0).toUpperCase() + spaced.slice(1) : "Draft";
}

function toFreightPaidBy(raw: string | null | undefined) {
  return raw === "vendor" || raw === "buyer" ? raw : "";
}

function FieldError({ message }: { message?: string }) {
  if (!message) return null;
  return (
    <p role="alert" className="mt-1 text-sm text-destructive">
      {message}
    </p>
  );
}

function toPreviewDiscount(line: PurchaseLineFormValues): PreviewDiscount {
  if (line.discount_kind === "percent") {
    const bps = percentStringToBps(line.discount_value);
    return bps !== null && bps > 0
      ? { kind: "percent_bps", value: bps }
      : { kind: "none" };
  }
  if (line.discount_kind === "amount") {
    const amt = line.discount_value.trim();
    return amt ? { kind: "amount", value: amt } : { kind: "none" };
  }
  return { kind: "none" };
}

function toTreatment(raw: string): PreviewTaxTreatment {
  switch (raw) {
    case "exempt":
    case "nil_rated":
    case "zero_rated":
    case "non_gst":
      return raw;
    default:
      return "taxable";
  }
}

function toItcEligibility(
  raw: string,
): PurchaseLineFormValues["itc_eligibility"] {
  if (raw === "blocked_17_5" || raw === "ineligible") {
    return raw;
  }
  return "eligible";
}

function toSupplierRegType(raw: string): PreviewRegistrationType {
  if (raw === "composition" || raw === "unregistered") {
    return raw;
  }
  return "regular";
}

export function PurchaseBillEditorPage() {
  const { billId } = useParams();
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const settingsQuery = useBusinessSettings(scope);
  const templateDesignQuery = useTemplateDesignSettings(scope);
  const docConfigQuery = useDocumentTemplateConfig(scope, "purchase", billId);
  const saveDocConfig = useSaveDocumentTemplateConfig(scope);
  const encodeImage = useValidateAndEncodeImage();
  const statesQuery = useStates();
  const partiesQuery = usePartiesList(scope, {
    search: "",
    partyType: "all",
    activeFilter: "active",
    sortBy: "name",
    sortDir: "asc",
    limit: 200,
    offset: 0,
  });
  const warehousesQuery = useWarehouses(scope);
  const warehouses = useMemo(() => {
    const list = warehousesQuery.data ?? [];
    return [
      ...list.filter((warehouse) => warehouse.is_default),
      ...list.filter((warehouse) => !warehouse.is_default),
    ];
  }, [warehousesQuery.data]);

  const queryTemplate = searchParams.get("template");
  const queryDocType = searchParams.get("docType");
  const queryLinkedId = searchParams.get("linkedBillId") ?? "";
  const reviewId = !billId && !queryLinkedId && (!queryDocType || queryDocType === "purchase_bill")
    ? searchParams.get(WALLY_INVOICE_REVIEW_PARAM)
    : null;
  const reviewKey = reviewId && businessId && financialYearId
    ? JSON.stringify([businessId, financialYearId, reviewId])
    : null;
  const initialDocType =
    queryDocType === "purchase_return"
      ? "purchase_return"
      : queryDocType === "purchase_order"
        ? "purchase_order"
        : "purchase_bill";

  const [templateOverride, setTemplateOverride] =
    useState<DocumentTemplateDraftState | null>(null);

  const existingDraftQuery = usePurchaseBillDetail(scope, billId);
  const linkedBillQuery = usePurchaseBillDetail(
    scope,
    !billId && queryLinkedId ? queryLinkedId : undefined,
  );

  const createDraft = useCreatePurchaseDraft(scope);
  const updateDraft = useUpdatePurchaseDraft(scope);
  const saveCommercial = useSavePurchaseCommercialDetails(scope);
  const postBill = usePostPurchaseBill(scope);

  const buyerStateCode = settingsQuery.data?.profile.state_code ?? "27";

  const [savedDraftId, setSavedDraftId] = useState<string | null>(
    billId ?? null,
  );
  const [pickingLineIndex, setPickingLineIndex] = useState<number | null>(null);
  // B06 grid entry: the parent whose variants are being received.
  const [gridParent, setGridParent] = useState<ItemDto | null>(null);
  const [quickAddOpen, setQuickAddOpen] = useState(false);
  const [postConfirmOpen, setPostConfirmOpen] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [extraVendors, setExtraVendors] = useState<PartyDto[]>([]);
  const [importStatus, setImportStatus] = useState<InvoiceImportStatus | null>(null);
  const [importedItems, setImportedItems] = useState<ItemDto[]>([]);
  const [discardingReview, setDiscardingReview] = useState(false);
  const [discardReviewError, setDiscardReviewError] = useState(false);
  const qtyRefs = useRef<Array<HTMLInputElement | null>>([]);
  const hydratedRef = useRef(false);

  const {
    control,
    register,
    handleSubmit,
    setValue,
    getValues,
    setError,
    reset,
    formState: { errors, isDirty, isSubmitting },
  } = useForm<PurchaseBillFormValues>({
    resolver: zodResolver(purchaseBillFormSchema),
    defaultValues: {
      doc_type: initialDocType,
      linked_bill_id: queryLinkedId,
      return_reason: "",
      vendor_invoice_no: "",
      vendor_invoice_date: todayISO(),
      bill_date: todayISO(),
      due_date: "",
      warehouse_id: "",
      vendor_id: "",
      supplier_registration_type: "regular",
      place_of_supply_state_code: buyerStateCode,
      is_reverse_charge: false,
      round_off_enabled: true,
      bill_discount_pct: "",
      notes: "",
      ...emptyPurchaseOrderFields(),
      lines: [emptyPurchaseLine()],
    },
  });

  const { fields, append, remove } = useFieldArray({
    control,
    name: "lines",
  });
  useWorkGuard("dirty_form", isDirty);

  const importGate = useRef({ key: reviewKey, blocked: false, buyerStateCode });
  useLayoutEffect(() => {
    importGate.current = {
      key: reviewKey,
      blocked: isDirty || isSubmitting || Boolean(savedDraftId) || postConfirmOpen,
      buyerStateCode,
    };
  }, [reviewKey, isDirty, isSubmitting, savedDraftId, postConfirmOpen, buyerStateCode]);

  useEffect(() => {
    if (!reviewId || !reviewKey) return;
    let active = true;
    const isCurrent = () => active && importGate.current.key === reviewKey;
    const isBlocked = () => importGate.current.blocked || getValues("doc_type") !== "purchase_bill";
    const report = (result: InvoiceImportStatus["result"]) => setImportStatus({ key: reviewKey, result });
    void (async () => {
      try {
        const review = await getWallyInvoiceReview(reviewId);
        if (!isCurrent()) return;
        if (review.id !== reviewId || review.expires_at * 1000 <= Date.now()) {
          report("unavailable");
          return;
        }
        if (isBlocked()) {
          report("blocked");
          return;
        }
        const { vendor, items } = await resolveInvoiceMatches(review);
        if (!isCurrent()) return;
        if (review.expires_at * 1000 <= Date.now()) {
          report("unavailable");
          return;
        }
        if (isBlocked()) {
          report("blocked");
          return;
        }

        const lines = review.lines.map((line) => {
          const item = line.item_id ? items.get(line.item_id) : undefined;
          return {
            ...emptyPurchaseLine(),
            ...(item ? purchaseItemFields(item) : { item_name: line.item_name }),
            quantity: line.quantity,
            unit_price: line.unit_price ?? "",
          };
        });
        if (vendor) setExtraVendors((current) => current.some((p) => p.id === vendor.id) ? current : [...current, vendor]);
        setImportedItems([...items.values()]);
        reset({
          ...getValues(),
          vendor_id: vendor?.id ?? "",
          supplier_registration_type: vendor && !vendor.gstin ? "unregistered" : "regular",
          place_of_supply_state_code: importGate.current.buyerStateCode,
          vendor_invoice_no: review.invoice_number ?? "",
          vendor_invoice_date: review.invoice_date ?? "",
          lines: lines.length ? lines : [emptyPurchaseLine()],
        }, { keepDefaultValues: true });
        setImportStatus({
          key: reviewKey,
          result: "applied",
          supplier: [review.supplier_name, review.supplier_gstin].filter(Boolean).join(" · "),
          warnings: review.warnings,
        });
      } catch {
        if (isCurrent()) report("unavailable");
      }
    })();
    return () => { active = false; };
  }, [reviewId, reviewKey, getValues, reset]);

  useEffect(() => {
    if (hydratedRef.current) return;
    if (billId && existingDraftQuery.data) {
      const d = existingDraftQuery.data;
      hydratedRef.current = true;
      const poTracking = d.po_tracking;
      const poLinesById = new Map(
        (poTracking?.po_lines ?? []).map((line) => [line.line_id, line]),
      );
      reset({
        doc_type:
          d.doc_type === "purchase_return"
            ? "purchase_return"
            : d.doc_type === "purchase_order"
              ? "purchase_order"
              : "purchase_bill",
        linked_bill_id: d.linked_bill_id ?? "",
        return_reason: d.return_reason ?? "",
        vendor_invoice_no: d.vendor_invoice_no,
        vendor_invoice_date: d.vendor_invoice_date,
        bill_date: d.bill_date,
        due_date: d.due_date ?? "",
        warehouse_id: d.warehouse_id ?? "",
        vendor_id: d.vendor_id,
        supplier_registration_type: toSupplierRegType(
          d.supplier_registration_type,
        ),
        place_of_supply_state_code: d.place_of_supply_state_code,
        is_reverse_charge: d.is_reverse_charge,
        round_off_enabled: d.round_off_enabled,
        bill_discount_pct: "",
        notes: d.notes ?? "",
        delivery_location: poTracking?.delivery_location ?? "",
        expected_delivery_date: poTracking?.expected_delivery_date ?? "",
        vendor_quote_ref: poTracking?.vendor_quote_ref ?? "",
        vendor_quote_date: poTracking?.vendor_quote_date ?? "",
        indent_no: poTracking?.indent_no ?? "",
        cost_centre: poTracking?.cost_centre ?? "",
        advance_percent: poTracking?.advance_percent ?? "",
        net_days:
          poTracking?.net_days !== null && poTracking?.net_days !== undefined
            ? `${poTracking.net_days}`
            : "",
        freight_paid_by: toFreightPaidBy(poTracking?.freight_paid_by),
        packing_terms: poTracking?.packing_terms ?? "",
        insurance_terms: poTracking?.insurance_terms ?? "",
        quality_requirements: poTracking?.quality_requirements ?? "",
        test_certificate_required:
          poTracking?.test_certificate_required ?? false,
        approved_by: poTracking?.approved_by ?? "",
        approved_on: poTracking?.approved_on ?? "",
        lines:
          d.lines.length > 0
            ? d.lines.map((l) => ({
                item_id: l.item_id,
                item_name: l.item_name_snapshot,
                hsn_sac: l.hsn_sac_snapshot,
                unit_code: l.unit_code_snapshot,
                gst_rate_bps: l.gst_rate_bps,
                cess_bps: l.cess_bps,
                quantity: l.quantity,
                unit_price: l.unit_price,
                discount_kind:
                  l.discount_kind === "percent_bps"
                    ? "percent"
                    : l.discount_kind === "amount_paise"
                      ? "amount"
                      : "none",
                discount_value:
                  l.discount_kind === "percent_bps"
                    ? bpsToPercentString(l.discount_value)
                    : l.discount_kind === "amount_paise"
                      ? l.discount_amount
                      : "",
                tax_inclusive: l.tax_inclusive,
                treatment: toTreatment(l.treatment),
                is_service: l.is_service_snapshot,
                itc_eligibility: toItcEligibility(l.itc_eligibility),
                itc_reason: l.itc_reason ?? "",
                vendor_part_code:
                  l.vendor_part_code ??
                  poLinesById.get(l.id)?.vendor_part_code ??
                  "",
                required_by_date:
                  l.required_by_date ??
                  poLinesById.get(l.id)?.required_by_date ??
                  "",
              }))
            : [emptyPurchaseLine()],
      });
    } else if (!billId && queryLinkedId && linkedBillQuery.data) {
      const src = linkedBillQuery.data;
      hydratedRef.current = true;
      reset({
        doc_type: initialDocType,
        linked_bill_id: src.id,
        return_reason: "",
        vendor_invoice_no: "",
        vendor_invoice_date: todayISO(),
        bill_date: todayISO(),
        due_date: "",
        warehouse_id: src.warehouse_id ?? "",
        vendor_id: src.vendor_id,
        supplier_registration_type: toSupplierRegType(
          src.supplier_registration_type,
        ),
        place_of_supply_state_code: src.place_of_supply_state_code,
        is_reverse_charge: src.is_reverse_charge,
        round_off_enabled: src.round_off_enabled,
        bill_discount_pct: "",
        notes: src.notes ?? "",
        ...emptyPurchaseOrderFields(),
        lines: src.lines.map((l) => ({
          item_id: l.item_id,
          item_name: l.item_name_snapshot,
          hsn_sac: l.hsn_sac_snapshot,
          unit_code: l.unit_code_snapshot,
          gst_rate_bps: l.gst_rate_bps,
          cess_bps: l.cess_bps,
          quantity: l.quantity,
          unit_price: l.unit_price,
          discount_kind:
            l.discount_kind === "percent_bps"
              ? "percent"
              : l.discount_kind === "amount_paise"
                ? "amount"
                : "none",
          discount_value:
            l.discount_kind === "percent_bps"
              ? bpsToPercentString(l.discount_value)
              : l.discount_kind === "amount_paise"
                ? l.discount_amount
                : "",
          tax_inclusive: l.tax_inclusive,
          treatment: toTreatment(l.treatment),
          is_service: l.is_service_snapshot,
          itc_eligibility: toItcEligibility(l.itc_eligibility),
          itc_reason: l.itc_reason ?? "",
          vendor_part_code: l.vendor_part_code ?? "",
          required_by_date: l.required_by_date ?? "",
        })),
      });
    }
  }, [
    billId,
    queryLinkedId,
    initialDocType,
    existingDraftQuery.data,
    linkedBillQuery.data,
    reset,
  ]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (
        (event.ctrlKey && event.key === "Enter") ||
        (event.altKey && event.key.toLowerCase() === "n")
      ) {
        event.preventDefault();
        append(emptyPurchaseLine());
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [append]);

  const watched = useWatch({ control });
  const canonicalTemplate = useEditorLayout(
    savedDraftId ? { purchase: savedDraftId } : null,
    businessId,
    watched.vendor_id,
    watched.doc_type ?? initialDocType,
  );
  const [templateSelection, setTemplateSelection] = useState<{
    docType: typeof initialDocType;
    template: DocumentTemplateDraftState["templateId"];
  } | null>(null);
  const selectedTemplate = templateSelection?.docType === initialDocType
    ? templateSelection.template
    : null;
  const setSelectedTemplate = (template: DocumentTemplateDraftState["templateId"] | null) =>
    setTemplateSelection(template ? { docType: initialDocType, template } : null);

  // The router reuses this editor when only `?docType=` changes (Record
  // purchase ↔ Purchase orders). Keep the open form in step with the URL.
  const lastQueryDocTypeRef = useRef(initialDocType);
  useEffect(() => {
    if (lastQueryDocTypeRef.current === initialDocType) return;
    lastQueryDocTypeRef.current = initialDocType;
    if (reviewId && isDirty) return;
    setValue("doc_type", initialDocType, { shouldDirty: false });
  }, [initialDocType, isDirty, reviewId, setValue]);
  const tplDesignData = templateDesignQuery.data;
  const defaultBranding = useInvoiceBranding(
    businessId,
    settingsQuery.data?.profile.logo_data_url,
    tplDesignData?.signature_data_url,
  );
  const presetsMap = useMemo(
    () => parseSavedPresets(tplDesignData?.saved_presets_json),
    [tplDesignData?.saved_presets_json],
  );

  const baseTemplateDraft = useMemo<DocumentTemplateDraftState>(() => {
    const dc = docConfigQuery.data;
    if (dc) {
      return {
        templateId: normalizeInvoiceDesignTemplate(dc.template_id),
        accentColorOverride: dc.accent_color ?? "",
        documentTitle: dc.document_title ?? "",
        logoMode:
          dc.logo_mode === "custom" || dc.logo_mode === "hidden"
            ? dc.logo_mode
            : "default",
        logoDataUrl: dc.logo_data_url ?? null,
        signatureMode:
          dc.signature_mode === "custom" || dc.signature_mode === "hidden"
            ? dc.signature_mode
            : "default",
        signatureDataUrl: dc.signature_data_url ?? null,
        meta: parseTemplateMeta(dc.meta_json),
      };
    }
    const resolvedTpl = queryTemplate ? normalizeInvoiceDesignTemplate(queryTemplate) : canonicalTemplate ?? resolveDefaultTemplateForDocType(
      watched.doc_type ?? initialDocType,
      tplDesignData?.default_sales_template ?? "tax_invoice_format",
    );
    const preset = presetsMap[resolvedTpl];
    return {
      templateId: resolvedTpl,
      accentColorOverride: preset?.accent_color ?? "",
      documentTitle: preset?.document_title ?? "",
      logoMode: "default",
      logoDataUrl: null,
      signatureMode: "default",
      signatureDataUrl: null,
      meta: emptyTemplateMeta({
        country_of_supply: tplDesignData?.country_of_supply || "India",
        bank_account_holder:
          tplDesignData?.bank_account_holder ||
          settingsQuery.data?.profile.trade_name ||
          settingsQuery.data?.profile.legal_name ||
          "",
        bank_account_type: tplDesignData?.bank_account_type || "Current",
        terms_text:
          preset?.terms_text ??
          settingsQuery.data?.profile.invoice_terms ??
          "",
      }),
    };
  }, [
    canonicalTemplate,
    docConfigQuery.data,
    queryTemplate,
    watched.doc_type,
    initialDocType,
    tplDesignData,
    presetsMap,
    settingsQuery.data?.profile,
  ]);

  const templateDraft = {
    ...(templateOverride ?? baseTemplateDraft),
    templateId: selectedTemplate ?? baseTemplateDraft.templateId,
  };
  const explicitTemplate = selectedTemplate ?? (docConfigQuery.data
    ? templateOverride && normalizeInvoiceDesignTemplate(docConfigQuery.data.template_id)
    : queryTemplate ? normalizeInvoiceDesignTemplate(queryTemplate) : null);
  const setTemplateDraft = useCallback(
    (
      updater:
        | DocumentTemplateDraftState
        | ((prev: DocumentTemplateDraftState) => DocumentTemplateDraftState),
    ) => {
      setTemplateOverride((prev) => {
        const current = prev ?? baseTemplateDraft;
        return typeof updater === "function" ? updater(current) : updater;
      });
    },
    [baseTemplateDraft],
  );

  const isPurchaseReturn = watched.doc_type === "purchase_return";
  const isPurchaseOrder = watched.doc_type === "purchase_order";
  const poTracking = existingDraftQuery.data?.po_tracking ?? null;
  const poTrackingLines = poTracking?.po_lines ?? [];
  const currentWorkflowStatus =
    existingDraftQuery.data?.workflow_status ?? "draft";
  const poItemIds = useMemo(() => {
    const ids = (watched.lines ?? [])
      .map((line) => line?.item_id?.trim() ?? "")
      .filter(Boolean);
    return Array.from(new Set(ids));
  }, [watched.lines]);
  const lastPoRatesQuery = useLastPoRates(
    isPurchaseOrder ? (watched.vendor_id ?? "") : "",
    isPurchaseOrder ? poItemIds : [],
  );
  const lastPoRateByItem = useMemo(
    () =>
      new Map(
        (lastPoRatesQuery.data ?? []).map((rate) => [rate.item_id, rate]),
      ),
    [lastPoRatesQuery.data],
  );
  const postedBillsQuery = usePurchaseBillsList(
    isPurchaseReturn ? scope : null,
    {
      docType: "purchase_bill",
      status: "posted",
      vendorId: watched.vendor_id ?? "",
      dateFrom: "",
      dateTo: "",
      search: "",
      sortBy: "bill_date",
      sortDir: "desc",
      limit: 200,
      offset: 0,
    },
  );
  const linkedBillOptions = useMemo(() => {
    const map = new Map<
      string,
      { id: string; label: string; vendorId: string }
    >();
    for (const b of postedBillsQuery.data?.items ?? []) {
      map.set(b.id, {
        id: b.id,
        label: `${b.doc_number ?? b.vendor_invoice_no} (${b.vendor_invoice_no}) — ${b.vendor_name_snapshot} (${formatINR(b.grand_total)})`,
        vendorId: b.vendor_id,
      });
    }
    const curId = watched.linked_bill_id?.trim() ?? "";
    if (curId && !map.has(curId)) {
      if (linkedBillQuery.data?.id === curId) {
        const d = linkedBillQuery.data;
        map.set(curId, {
          id: curId,
          label: `${d.doc_number ?? d.vendor_invoice_no} (${d.vendor_invoice_no}) — ${d.vendor_name_snapshot} (${formatINR(d.grand_total)})`,
          vendorId: d.vendor_id,
        });
      } else if (existingDraftQuery.data?.linked_bill_id === curId) {
        const d = existingDraftQuery.data;
        map.set(curId, {
          id: curId,
          label: `${d.linked_bill_number ?? "Original Purchase Bill"} — ${d.vendor_name_snapshot}`,
          vendorId: d.vendor_id,
        });
      }
    }
    return Array.from(map.values());
  }, [
    postedBillsQuery.data?.items,
    watched.linked_bill_id,
    linkedBillQuery.data,
    existingDraftQuery.data,
  ]);

  const vendors = useMemo(() => {
    const base = (partiesQuery.data?.items ?? []).filter(
      (p) => p.party_type === "vendor" || p.party_type === "both",
    );
    const seen = new Set(base.map((p) => p.id));
    return [...base, ...extraVendors.filter((p) => !seen.has(p.id))];
  }, [partiesQuery.data?.items, extraVendors]);

  const selectedVendor = useMemo(
    () => vendors.find((p) => p.id === watched.vendor_id),
    [vendors, watched.vendor_id],
  );

  // Debounced duplicate vendor-invoice check per vendor + financial year
  const [debouncedInvNo, setDebouncedInvNo] = useState("");
  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedInvNo(watched.vendor_invoice_no ?? "");
    }, 300);
    return () => clearTimeout(timer);
  }, [watched.vendor_invoice_no]);

  const duplicateCheckQuery = useVendorInvoiceDuplicateCheck({
    vendorId: watched.vendor_id ?? "",
    financialYearId,
    vendorInvoiceNo: debouncedInvNo,
    docType: watched.doc_type ?? "purchase_bill",
    excludeId: savedDraftId,
  });

  // Debounced live preview input for Rust calc_invoice_preview
  const [debouncedPreviewInput, setDebouncedPreviewInput] =
    useState<InvoicePreviewInput | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => {
      const lines = (watched.lines ?? []).filter(
        (l): l is PurchaseLineFormValues =>
          Boolean(l?.item_id && l?.quantity && l?.unit_price),
      );
      if (lines.length === 0 || !watched.place_of_supply_state_code) {
        setDebouncedPreviewInput(null);
        return;
      }
      const isRcm = Boolean(watched.is_reverse_charge);
      const supplierState =
        selectedVendor?.billing_state_code ??
        selectedVendor?.shipping_state_code ??
        watched.place_of_supply_state_code ??
        buyerStateCode;

      setDebouncedPreviewInput({
        registration_type: isRcm
          ? "regular"
          : toSupplierRegType(
              watched.supplier_registration_type ?? "regular",
            ),
        supplier_state_code: supplierState,
        place_of_supply_state_code: watched.place_of_supply_state_code,
        buyer_type: "registered",
        is_reverse_charge: isRcm,
        round_off_enabled: watched.round_off_enabled ?? true,
        received_now: null,
        lines: lines.map((l) => ({
          hsn_sac: l.hsn_sac ?? "",
          quantity: l.quantity ?? "1",
          unit_price: l.unit_price ?? "0.00",
          discount: toPreviewDiscount(l),
          gst_rate_bps: l.gst_rate_bps ?? 0,
          cess_bps: l.cess_bps ?? 0,
          tax_inclusive: Boolean(l.tax_inclusive),
          treatment: toTreatment(l.treatment ?? "taxable"),
        })),
      });
    }, 200);
    return () => clearTimeout(timer);
  }, [watched, selectedVendor, buyerStateCode]);

  const previewQuery = useInvoicePreview(debouncedPreviewInput);

  // B05: goods receipt records the batch and serial the supplier delivered.
  const itemsQuery = useItemsList(scope, {
    search: "",
    itemType: "all",
    activeFilter: "active",
    lowStockOnly: false,
    sortBy: "name",
    sortDir: "asc",
    limit: 500,
    offset: 0,
  });
  const trackingByItem = useMemo(() => {
    const out = new Map<
      string,
      { track_batch: boolean; track_serial: boolean; has_expiry: boolean }
    >();
    for (const item of [...importedItems, ...(itemsQuery.data?.items ?? [])]) {
      out.set(item.id, {
        track_batch: item.track_batch,
        track_serial: item.track_serial,
        has_expiry: item.has_expiry,
      });
    }
    return out;
  }, [importedItems, itemsQuery.data?.items]);

  function buildPurchaseInput(
    data: PurchaseBillFormValues,
  ): PurchaseBillInput | null {
    if (!financialYearId) return null;
    return {
      doc_type: data.doc_type,
      linked_bill_id: data.linked_bill_id?.trim() || null,
      return_reason: data.return_reason?.trim() || null,
      series_id: null,
      vendor_invoice_no: data.vendor_invoice_no.trim(),
      vendor_invoice_date: data.vendor_invoice_date.trim(),
      bill_date: data.bill_date.trim(),
      due_date: data.due_date?.trim() || null,
      warehouse_id: data.warehouse_id?.trim() || null,
      financial_year_id: financialYearId,
      vendor_id: data.vendor_id,
      supplier_registration_type: data.supplier_registration_type,
      place_of_supply_state_code: data.place_of_supply_state_code,
      is_reverse_charge: data.is_reverse_charge,
      round_off_enabled: data.round_off_enabled,
      notes: data.notes?.trim() || null,
      idempotency_key: null,
      client_expected_grand_total: previewQuery.data?.grand_total ?? null,
      lines: data.lines.map((l) => ({
        item_id: l.item_id,
        quantity: l.quantity.trim(),
        unit_code: l.unit_code.trim() || null,
        unit_price: l.unit_price.trim(),
        discount: toPreviewDiscount(l),
        tax_inclusive: l.tax_inclusive,
        treatment: l.treatment,
        itc_eligibility: l.itc_eligibility,
        itc_reason: l.itc_reason?.trim() || null,
        batch_no: l.batch_no?.trim() || null,
        serial_no: l.serial_no?.trim() || null,
        expiry_date: l.expiry_date?.trim() || null,
        // Purchase-order line extras travel with the document payload. The
        // current draft command ignores unknown line fields; `po_tracking`
        // stays the source of truth until the Rust line input accepts them.
        vendor_part_code: l.vendor_part_code?.trim() || null,
        required_by_date: l.required_by_date?.trim() || null,
      })),
    };
  }

  function handleVendorSelect(vendorId: string, overrideParty?: PartyDto) {
    setValue("vendor_id", vendorId, {
      shouldDirty: true,
      shouldValidate: true,
    });
    const vendor = overrideParty ?? vendors.find((p) => p.id === vendorId);
    if (vendor) {
      setValue("place_of_supply_state_code", buyerStateCode, {
        shouldDirty: true,
        shouldValidate: true,
      });
      setValue(
        "supplier_registration_type",
        vendor.gstin ? "regular" : "unregistered",
        { shouldDirty: true },
      );
    }
  }

  function handleItemSelected(idx: number, item: ItemDto) {
    const currentLine = getValues(`lines.${idx}`);
    // Matching a line from the invoice must not replace its quantity or price.
    const preserveInvoiceValues = !currentLine?.item_id && Boolean(currentLine?.item_name);
    const itemFields = purchaseItemFields(item);
    for (const key of Object.keys(itemFields) as (keyof typeof itemFields)[]) {
      setValue(`lines.${idx}.${key}`, itemFields[key], {
        shouldDirty: true,
        shouldValidate: key === "item_id",
      });
    }
    if (!preserveInvoiceValues && !currentLine?.quantity?.trim()) {
      setValue(`lines.${idx}.quantity`, "1", {
        shouldDirty: true,
        shouldValidate: true,
      });
    }
    if (!preserveInvoiceValues) {
      setValue(`lines.${idx}.unit_price`, item.purchase_price, {
        shouldDirty: true,
        shouldValidate: true,
      });
    }
    setPickingLineIndex(null);
    setTimeout(() => {
      qtyRefs.current[idx]?.focus();
    }, 0);
  }

  function appendVariantLines(lines: { item: ItemDto; quantity: string }[]) {
    for (const { item, quantity } of lines) {
      const line = emptyPurchaseLine();
      append({
        ...line,
        item_id: item.id,
        item_name: item.name,
        hsn_sac: item.hsn_sac_code ?? "",
        unit_code: item.unit_code,
        unit_options: [
          { unit_code: item.unit_code, conversion_ratio_thousandths: 1000 },
          ...item.alternate_units.map((alt) => ({
            unit_code: alt.unit_code,
            unit_description: alt.unit_description,
            conversion_ratio_thousandths: alt.conversion_ratio_thousandths,
          })),
        ],
        gst_rate_bps: item.tax_rate_bps ?? 0,
        cess_bps: item.cess_bps ?? 0,
        quantity,
        unit_price: item.purchase_price,
        tax_inclusive: item.tax_inclusive,
        variant_label: item.variant_attributes
          .map((a) => a.attribute_value)
          .join(" / "),
      });
    }
  }

  function applyBillDiscountToLines() {
    const pct = getValues("bill_discount_pct").trim();
    const bps = percentStringToBps(pct);
    if (bps === null) return;
    const count = getValues("lines").length;
    for (let i = 0; i < count; i++) {
      setValue(
        `lines.${i}.discount_kind`,
        bps > 0 ? "percent" : "none",
        { shouldDirty: true },
      );
      setValue(
        `lines.${i}.discount_value`,
        bps > 0 ? pct : "",
        { shouldDirty: true },
      );
    }
  }

  function mapServerErrors(err: unknown) {
    if (err instanceof IpcError) {
      setSubmitError(err.message);
      if (err.fields) {
        for (const [field, message] of Object.entries(err.fields)) {
          setError(field as keyof PurchaseBillFormValues, {
            type: "server",
            message,
          });
        }
      }
    } else {
      setSubmitError("Unable to save purchase document. Please try again.");
    }
  }

  async function saveDraftAndReturnId(
    data: PurchaseBillFormValues,
  ): Promise<string | null> {
    setSubmitError(null);
    const payload = buildPurchaseInput(data);
    if (!payload) return null;
    try {
      const saved = savedDraftId
        ? await updateDraft.mutateAsync({ id: savedDraftId, input: payload })
        : await createDraft.mutateAsync(payload);
      setSavedDraftId(saved.id);
      if (payload.doc_type === "purchase_order") {
        await saveCommercial.mutateAsync({
          id: saved.id,
          details: purchaseOrderCommercialDetails(data, currentWorkflowStatus),
        });
      }
      const template = await templateForConfigWrite(
        { purchase: saved.id }, explicitTemplate, !!templateOverride, templateDraft.templateId,
      );
      if (template) {
        await saveDocConfig.mutateAsync({
          doc_scope: "purchase",
          doc_id: saved.id,
          template_id: template,
          accent_color: templateDraft.accentColorOverride.trim() || null,
          document_title: templateDraft.documentTitle.trim() || null,
          meta_json: JSON.stringify(templateDraft.meta),
          logo_mode: templateDraft.logoMode,
          logo_data_url:
            templateDraft.logoMode === "custom" ? templateDraft.logoDataUrl : null,
          signature_mode: templateDraft.signatureMode,
          signature_data_url:
            templateDraft.signatureMode === "custom"
              ? templateDraft.signatureDataUrl
              : null,
        });
      }
      setStatusMessage("Draft saved");
      return saved.id;
    } catch (err: unknown) {
      mapServerErrors(err);
      return null;
    }
  }

  function removeReviewParam() {
    setSearchParams((current) => {
      const next = new URLSearchParams(current);
      if (next.get(WALLY_INVOICE_REVIEW_PARAM) === reviewId) next.delete(WALLY_INVOICE_REVIEW_PARAM);
      return next;
    }, { replace: true });
    setImportStatus((current) => current?.key === reviewKey ? null : current);
    setDiscardReviewError(false);
  }

  async function discardReview() {
    if (!reviewId || discardingReview) return;
    setDiscardingReview(true);
    setDiscardReviewError(false);
    try {
      await discardWallyInvoice(reviewId);
      removeReviewParam();
    } catch {
      setDiscardReviewError(true);
    } finally {
      setDiscardingReview(false);
    }
  }

  function releaseAppliedReview() {
    if (reviewId && importStatus?.key === reviewKey && importStatus?.result === "applied") {
      // Cleanup is best-effort; the backend also expires reviews.
      void discardWallyInvoice(reviewId).catch(() => undefined);
    }
  }

  async function onSaveDraft(data: PurchaseBillFormValues) {
    const id = await saveDraftAndReturnId(data);
    if (id) {
      releaseAppliedReview();
      void navigate(`/purchases/${id}`);
    }
  }

  async function onConfirmPost() {
    await handleSubmit(async (data) => {
      const id = await saveDraftAndReturnId(data);
      if (!id) {
        setPostConfirmOpen(false);
        return;
      }
      try {
        const posted = await postBill.mutateAsync(id);
        setPostConfirmOpen(false);
        releaseAppliedReview();
        void navigate(`/purchases/${posted.id}`);
      } catch (err: unknown) {
        setPostConfirmOpen(false);
        mapServerErrors(err);
      }
    })();
  }

  if (
    billId &&
    existingDraftQuery.data &&
    existingDraftQuery.data.status !== "draft"
  ) {
    return (
      <div className="diagnostic space-y-3" role="status">
        <p>
          This purchase document is already {existingDraftQuery.data.status}{" "}
          and cannot be edited.
        </p>
        <Link to={`/purchases/${billId}`} className="text-primary underline">
          View read-only purchase document
        </Link>
      </div>
    );
  }

  const currentImport = importStatus?.key === reviewKey ? importStatus : null;
  const errorList = Object.entries(errors)
    .map(([k, v]) => `${k}: ${v?.message ?? "Invalid"}`)
    .filter(Boolean);

  return (
    <section aria-label="Purchase bill editor" className="space-y-4">
      <PageActions>
          <Button
            type="submit" form="purchases-document-editor" variant="outline"
            disabled={
              isSubmitting || createDraft.isPending || updateDraft.isPending
            }
            className="min-h-9"
          >
            <Save aria-hidden="true" className="size-4" />
            Save draft
          </Button>
          <Button
            type="button"
            disabled={isSubmitting || postBill.isPending}
            onClick={() => {
              void handleSubmit(() => setPostConfirmOpen(true))();
            }}
            className="min-h-9"
          >
            <Send aria-hidden="true" className="size-4" />
            Post purchase bill
          </Button>
      </PageActions>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h1 className="mt-1 mb-0">
            {savedDraftId ? "Edit purchase draft" : "Record purchase bill"}
          </h1>
        </div>
        {statusMessage && (
          <span role="status" className="text-xs text-muted-foreground">
            {statusMessage}
          </span>
        )}
      </div>

      {reviewId && (
        <Alert
          role="region"
          aria-labelledby="supplier-invoice-review-title"
          variant={currentImport?.result === "unavailable" ? "destructive" : "default"}
        >
          <AlertTitle id="supplier-invoice-review-title">Supplier invoice review</AlertTitle>
          <AlertDescription>
            <p role="status">
              {currentImport?.result === "applied"
                ? "Check the prefilled values against the invoice before saving or posting."
                : currentImport?.result === "blocked"
                  ? "This editor already has changes or is not a new purchase bill. No invoice values were applied."
                  : currentImport?.result === "unavailable"
                    ? "This review is unavailable or expired. Extract the invoice again in Wally, or continue manually."
                    : !reviewKey ? "Select a business and financial year to load the invoice review."
                      : "Loading the local invoice review…"}
            </p>
            {currentImport?.result === "applied" && (
              <>
                {currentImport.supplier && <p className="break-words">Supplier on invoice: {currentImport.supplier}</p>}
                {!watched.vendor_id && <p>Select or add the supplier using the Vendor field.</p>}
                {watched.lines?.some((line) => !line.unit_price?.trim()) && (
                  <p>Enter any missing unit prices before saving or posting.</p>
                )}
                <p>Discarding the extraction keeps values already in this form.</p>
                {!!currentImport.warnings?.length && (
                  <ul className="list-disc pl-5">
                    {currentImport.warnings.map((warning, idx) => <li key={idx} className="break-words">{warning}</li>)}
                  </ul>
                )}
              </>
            )}
            <div className="flex flex-wrap gap-2">
              {currentImport?.result !== "applied" && (
                <Button type="button" size="sm" variant="outline" onClick={removeReviewParam} disabled={discardingReview}>
                  Continue without review
                </Button>
              )}
              {(currentImport?.result === "blocked" || currentImport?.result === "applied") && (
                <Button type="button" size="sm" variant="outline" onClick={() => void discardReview()} disabled={discardingReview}>
                  {discardingReview ? "Discarding…" : "Discard extraction"}
                </Button>
              )}
            </div>
            {discardReviewError && <p role="alert" className="text-destructive">Could not discard the extraction. Try again.</p>}
          </AlertDescription>
        </Alert>
      )}

      {(submitError || errorList.length > 0) && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {submitError && <p className="m-0 font-medium">{submitError}</p>}
          {errorList.length > 0 && (
            <ul className="mt-1 list-disc pl-5">
              {errorList.map((msg) => (
                <li key={msg}>{msg}</li>
              ))}
            </ul>
          )}
        </div>
      )}

      <form
        id="purchases-document-editor"
        onSubmit={(e) => {
          void handleSubmit(onSaveDraft)(e);
        }}
        noValidate
        className="space-y-5"
      >
        {selectedVendor?.gstin_status === "cancelled" && (
          <p
            role="alert"
            className="m-0 rounded-md border border-destructive p-3 text-sm text-destructive"
          >
            The supplier&apos;s GSTIN is marked cancelled. Verify it on the GST
            portal before posting this bill.
          </p>
        )}
        <div className="diagnostic grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <label htmlFor="doc_type" className="block text-sm font-medium">
              Document type *
            </label>
            <select
              id="doc_type"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("doc_type", { onChange: () => setSelectedTemplate(null) })}
            >
              <option value="purchase_bill">Purchase Bill</option>
              <option value="purchase_order">Purchase Order (PO)</option>
              <option value="purchase_return">Purchase Return (Debit Note)</option>
            </select>
          </div>

          <div>
            <label
              htmlFor="vendor_invoice_no"
              className="block text-sm font-medium"
            >
              Vendor invoice / bill no *
            </label>
            <input
              id="vendor_invoice_no"
              type="text"
              placeholder="e.g. SUPP/26-27/042"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("vendor_invoice_no")}
            />
            {errors.vendor_invoice_no && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.vendor_invoice_no.message}
              </p>
            )}
            {duplicateCheckQuery.data && (
              <p role="alert" className="mt-1 text-xs text-destructive">
                Duplicate vendor invoice number in this financial year.
              </p>
            )}
          </div>

          <div>
            <label
              htmlFor="vendor_invoice_date"
              className="block text-sm font-medium"
            >
              Vendor invoice date *
            </label>
            <FormDatePickerInput
              id="vendor_invoice_date"
              className="mt-1 w-full"
              control={control}
              name="vendor_invoice_date"
            />
            {errors.vendor_invoice_date && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.vendor_invoice_date.message}
              </p>
            )}
          </div>

          <div>
            <label htmlFor="bill_date" className="block text-sm font-medium">
              Posting / bill date *
            </label>
            <FormDatePickerInput
              id="bill_date"
              className="mt-1 w-full"
              control={control}
              name="bill_date"
            />
            {errors.bill_date && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.bill_date.message}
              </p>
            )}
          </div>

          <div className="sm:col-span-2">
            <label htmlFor="vendor_id" className="block text-sm font-medium">
              Vendor *
            </label>
            <SelectWithAddNew
              id="vendor_id"
              value={watched.vendor_id ?? ""}
              onChange={handleVendorSelect}
              addNewLabel="+ Quick add vendor"
              onAddNew={() => setQuickAddOpen(true)}
              placeholder="Select vendor…"
              aria-invalid={errors.vendor_id ? true : undefined}
            >
              {vendors.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name} {p.gstin ? `(${p.gstin})` : "(Unregistered)"}
                </option>
              ))}
            </SelectWithAddNew>
            {errors.vendor_id && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.vendor_id.message}
              </p>
            )}
          </div>

          <div>
            <label
              htmlFor="supplier_registration_type"
              className="block text-sm font-medium"
            >
              Supplier GST status
            </label>
            <select
              id="supplier_registration_type"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("supplier_registration_type")}
            >
              <option value="regular">Regular (Registered)</option>
              <option value="composition">Composition Dealer</option>
              <option value="unregistered">Unregistered</option>
            </select>
          </div>

          <div>
            <label
              htmlFor="place_of_supply_state_code"
              className="block text-sm font-medium"
            >
              Place of supply *
            </label>
            <select
              id="place_of_supply_state_code"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("place_of_supply_state_code")}
            >
              {(statesQuery.data ?? []).map((st) => (
                <option key={st.code} value={st.code}>
                  {st.code} — {st.name}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label htmlFor="due_date" className="block text-sm font-medium">
              Due date
            </label>
            <FormDatePickerInput
              id="due_date"
              className="mt-1 w-full"
              control={control}
              name="due_date"
            />
            {errors.due_date && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.due_date.message}
              </p>
            )}
          </div>

          {warehouses.length > 1 && (
            <div>
              <label htmlFor="warehouse_id" className="block text-sm font-medium">
                Godown
              </label>
              <select
                id="warehouse_id"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("warehouse_id")}
              >
                <option value="">Default godown</option>
                {warehouses.map((warehouse) => (
                  <option key={warehouse.id} value={warehouse.id}>
                    {warehouse.name}
                    {warehouse.is_default ? " (default)" : ""}
                  </option>
                ))}
              </select>
            </div>
          )}

          <div className="flex items-center gap-4 pt-6 sm:col-span-2">
            <label className="flex min-h-11 items-center gap-2 text-sm">
              <input type="checkbox" {...register("is_reverse_charge")} />
              Reverse Charge (RCM)
            </label>
            <label className="flex min-h-11 items-center gap-2 text-sm">
              <input type="checkbox" {...register("round_off_enabled")} />
              Round-off to ₹1
            </label>
          </div>
        </div>

        {watched.doc_type === "purchase_return" && (
          <div className="diagnostic grid gap-4 sm:grid-cols-2">
            <div>
              <label
                htmlFor="linked_bill_id"
                className="block text-sm font-medium"
              >
                Original Purchase Bill *
              </label>
              <select
                id="linked_bill_id"
                value={watched.linked_bill_id ?? ""}
                aria-invalid={errors.linked_bill_id ? true : undefined}
                onChange={(e) => {
                  const id = e.target.value;
                  setValue("linked_bill_id", id, {
                    shouldDirty: true,
                    shouldValidate: true,
                  });
                  const chosen = linkedBillOptions.find((o) => o.id === id);
                  if (chosen?.vendorId && !watched.vendor_id) {
                    handleVendorSelect(chosen.vendorId);
                  }
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                <option value="">Select posted purchase bill…</option>
                {linkedBillOptions.map((opt) => (
                  <option key={opt.id} value={opt.id}>
                    {opt.label}
                  </option>
                ))}
              </select>
              {errors.linked_bill_id && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.linked_bill_id.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor="return_reason"
                className="block text-sm font-medium"
              >
                Purchase return reason
              </label>
              <input
                id="return_reason"
                type="text"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("return_reason")}
              />
            </div>
          </div>
        )}

        {isPurchaseOrder && (
          <section
            aria-labelledby="procurement-heading"
            className="diagnostic space-y-4 rounded-md border border-border p-4"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 id="procurement-heading" className="m-0 text-base">
                Procurement
              </h2>
              <span
                className="rounded-full border border-border px-3 py-1 text-xs font-medium"
                aria-label={`Workflow status: ${workflowStatusLabel(currentWorkflowStatus)}`}
              >
                Status: {workflowStatusLabel(currentWorkflowStatus)}
              </span>
            </div>

            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
              <div>
                <label
                  htmlFor="delivery_location"
                  className="block text-sm font-medium"
                >
                  Delivery location
                </label>
                <input
                  id="delivery_location"
                  type="text"
                  placeholder="Site, branch or warehouse"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.delivery_location ? true : undefined}
                  {...register("delivery_location")}
                />
                <FieldError message={errors.delivery_location?.message} />
              </div>

              <div>
                <label
                  htmlFor="expected_delivery_date"
                  className="block text-sm font-medium"
                >
                  Expected delivery date
                </label>
                <FormDatePickerInput
                  id="expected_delivery_date"
                  className="mt-1 w-full"
                  control={control}
                  name="expected_delivery_date"
                />
                <FieldError
                  message={errors.expected_delivery_date?.message}
                />
              </div>

              <div>
                <label
                  htmlFor="vendor_quote_ref"
                  className="block text-sm font-medium"
                >
                  Vendor quotation ref
                </label>
                <input
                  id="vendor_quote_ref"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.vendor_quote_ref ? true : undefined}
                  {...register("vendor_quote_ref")}
                />
                <FieldError message={errors.vendor_quote_ref?.message} />
              </div>

              <div>
                <label
                  htmlFor="vendor_quote_date"
                  className="block text-sm font-medium"
                >
                  Vendor quotation date
                </label>
                <FormDatePickerInput
                  id="vendor_quote_date"
                  className="mt-1 w-full"
                  control={control}
                  name="vendor_quote_date"
                />
                <FieldError message={errors.vendor_quote_date?.message} />
              </div>

              <div>
                <label
                  htmlFor="indent_no"
                  className="block text-sm font-medium"
                >
                  Indent / requisition no
                </label>
                <input
                  id="indent_no"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.indent_no ? true : undefined}
                  {...register("indent_no")}
                />
                <FieldError message={errors.indent_no?.message} />
              </div>

              <div>
                <label
                  htmlFor="cost_centre"
                  className="block text-sm font-medium"
                >
                  Cost centre / project
                </label>
                <input
                  id="cost_centre"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.cost_centre ? true : undefined}
                  {...register("cost_centre")}
                />
                <FieldError message={errors.cost_centre?.message} />
              </div>

              <div>
                <label
                  htmlFor="advance_percent"
                  className="block text-sm font-medium"
                >
                  Advance %
                </label>
                <input
                  id="advance_percent"
                  type="text"
                  inputMode="decimal"
                  placeholder="e.g. 10"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.advance_percent ? true : undefined}
                  {...register("advance_percent")}
                />
                <FieldError message={errors.advance_percent?.message} />
              </div>

              <div>
                <label
                  htmlFor="net_days"
                  className="block text-sm font-medium"
                >
                  Net days (credit period)
                </label>
                <input
                  id="net_days"
                  type="text"
                  inputMode="numeric"
                  placeholder="e.g. 30"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.net_days ? true : undefined}
                  {...register("net_days")}
                />
                <FieldError message={errors.net_days?.message} />
              </div>

              <div>
                <label
                  htmlFor="freight_paid_by"
                  className="block text-sm font-medium"
                >
                  Freight paid by
                </label>
                <select
                  id="freight_paid_by"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.freight_paid_by ? true : undefined}
                  {...register("freight_paid_by")}
                >
                  <option value="">Not specified</option>
                  <option value="vendor">Vendor</option>
                  <option value="buyer">Buyer</option>
                </select>
                <FieldError message={errors.freight_paid_by?.message} />
              </div>

              <div>
                <label
                  htmlFor="packing_terms"
                  className="block text-sm font-medium"
                >
                  Packing terms
                </label>
                <input
                  id="packing_terms"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.packing_terms ? true : undefined}
                  {...register("packing_terms")}
                />
                <FieldError message={errors.packing_terms?.message} />
              </div>

              <div>
                <label
                  htmlFor="insurance_terms"
                  className="block text-sm font-medium"
                >
                  Insurance terms
                </label>
                <input
                  id="insurance_terms"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.insurance_terms ? true : undefined}
                  {...register("insurance_terms")}
                />
                <FieldError message={errors.insurance_terms?.message} />
              </div>

              <div>
                <label
                  htmlFor="approved_by"
                  className="block text-sm font-medium"
                >
                  Approved by
                </label>
                <input
                  id="approved_by"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={errors.approved_by ? true : undefined}
                  {...register("approved_by")}
                />
                <FieldError message={errors.approved_by?.message} />
              </div>

              <div>
                <label
                  htmlFor="approved_on"
                  className="block text-sm font-medium"
                >
                  Approved on
                </label>
                <FormDatePickerInput
                  id="approved_on"
                  className="mt-1 w-full"
                  control={control}
                  name="approved_on"
                />
                <FieldError message={errors.approved_on?.message} />
              </div>

              <div className="sm:col-span-2">
                <label
                  htmlFor="quality_requirements"
                  className="block text-sm font-medium"
                >
                  Quality / warranty requirements
                </label>
                <textarea
                  id="quality_requirements"
                  rows={3}
                  className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                  aria-invalid={
                    errors.quality_requirements ? true : undefined
                  }
                  {...register("quality_requirements")}
                />
                <FieldError message={errors.quality_requirements?.message} />
              </div>

              <label className="flex min-h-11 items-center gap-2 self-end text-sm">
                <input
                  type="checkbox"
                  {...register("test_certificate_required")}
                />
                Test certificate required
              </label>
            </div>

            {poTrackingLines.length > 0 && (
              <div className="space-y-2">
                <h3 className="m-0 text-sm font-semibold">
                  Received / pending
                </h3>
                <p className="m-0 text-xs text-muted-foreground">
                  Derived from posted vendor bills linked to this purchase
                  order. Read-only.
                </p>
                <table data-slot="table"
                  className="w-full border-collapse text-sm"
                  aria-label="Purchase order received and pending quantities"
                >
                  <thead>
                    <tr className="border-b border-border text-left">
                      <th scope="col" className="py-1 pr-3 font-medium">
                        #
                      </th>
                      <th scope="col" className="py-1 pr-3 font-medium">
                        Item
                      </th>
                      <th scope="col" className="py-1 pr-3 text-right font-medium">
                        Ordered
                      </th>
                      <th scope="col" className="py-1 pr-3 text-right font-medium">
                        Received
                      </th>
                      <th scope="col" className="py-1 text-right font-medium">
                        Pending
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {poTrackingLines.map((line) => (
                      <tr
                        key={line.line_id}
                        className="border-b border-border/60"
                      >
                        <td className="py-1 pr-3">{line.line_no}</td>
                        <td className="py-1 pr-3">{line.item_name}</td>
                        <td className="py-1 pr-3 text-right">
                          {line.ordered_qty}
                        </td>
                        <td className="py-1 pr-3 text-right">
                          {line.received_qty}
                        </td>
                        <td className="py-1 text-right">{line.pending_qty}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>
        )}

        <div className="flex justify-end">
          <Button
            type="button"
            variant="secondary"
            className="min-h-11"
            disabled={
              !watched.lines?.some((line) => {
                const item = itemsQuery.data?.items.find(
                  (candidate) => candidate.id === line.item_id,
                );
                return item?.is_variant_parent ?? false;
              })
            }
            onClick={() => {
              const parentLine = (watched.lines ?? []).find((line) => {
                const item = itemsQuery.data?.items.find(
                  (candidate) => candidate.id === line.item_id,
                );
                return item?.is_variant_parent ?? false;
              });
              const parentItem = itemsQuery.data?.items.find(
                (candidate) => candidate.id === parentLine?.item_id,
              );
              if (parentItem) setGridParent(parentItem);
            }}
          >
            Grid entry (variants)
          </Button>
        </div>

        <DocumentLineItemsSection
          fields={fields}
          lines={watched.lines ?? []}
          lineErrors={errors.lines}
          previewLines={previewQuery.data?.lines}
          discountLabel="Bill discount %"
          invoiceDiscountPctProps={register("bill_discount_pct")}
          onApplyInvoiceDiscount={applyBillDiscountToLines}
          onAddLine={() => append(emptyPurchaseLine())}
          onRemoveLine={remove}
          onPickItem={(idx) => setPickingLineIndex(idx)}
          registerQuantity={(idx) => register(`lines.${idx}.quantity`)}
          registerUnit={(idx) => register(`lines.${idx}.unit_code`)}
          unitOptions={(idx) =>
            (watched.lines?.[idx]?.unit_options ?? [])
              .filter((option) => Boolean(option.unit_code))
              .map((option) => ({ unit_code: option.unit_code as string }))
          }
          onQtyRef={(idx, el) => {
            qtyRefs.current[idx] = el;
          }}
          registerUnitPrice={(idx) => register(`lines.${idx}.unit_price`)}
          registerDiscountKind={(idx) =>
            register(`lines.${idx}.discount_kind`)
          }
          registerDiscountValue={(idx) =>
            register(`lines.${idx}.discount_value`)
          }
          registerTreatment={(idx) => register(`lines.${idx}.treatment`)}
          registerTaxInclusive={(idx) =>
            register(`lines.${idx}.tax_inclusive`)
          }
          extraVersions={watched.lines?.map((line) => {
            const lastPoRate = lastPoRateByItem.get(line.item_id ?? "");
            return [
              line.item_id ?? "",
              line.itc_eligibility ?? "",
              JSON.stringify(lastPoRate ?? null),
            ].join("|");
          })}
          renderLineExtra={(idx) => {
            const lineItc = watched.lines?.[idx]?.itc_eligibility;
            const itcErr = errors.lines?.[idx]?.itc_reason;
            const requiredByErr = errors.lines?.[idx]?.required_by_date;
            const lastPoRate = lastPoRateByItem.get(
              watched.lines?.[idx]?.item_id ?? "",
            );
            return (
              <>
                {!watched.lines?.[idx]?.item_id && watched.lines?.[idx]?.item_name && (
                  <p className="m-0 text-xs text-muted-foreground">Select a catalog item for this invoice line.</p>
                )}
                {watched.lines?.[idx]?.variant_label && (
                  <p className="m-0 text-xs text-muted-foreground">
                    Variant: {watched.lines[idx]?.variant_label}
                  </p>
                )}
                <BatchTrackingFields
                  control={control}
                  index={idx}
                  line={watched.lines?.[idx]}
                  flags={trackingByItem.get(watched.lines?.[idx]?.item_id ?? "")}
                  register={register}
                  setValue={setValue}
                />
                <div className="grid gap-2 border-t border-border/60 pt-2 sm:grid-cols-12">
                  <div className="sm:col-span-4">
                    <label
                      htmlFor={`line_itc_${idx}`}
                      className="block text-xs font-medium"
                    >
                      ITC Eligibility (GSTR-3B) *
                    </label>
                    <select
                      id={`line_itc_${idx}`}
                      className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-xs"
                      {...register(`lines.${idx}.itc_eligibility`)}
                    >
                      <option value="eligible">Eligible ITC (Table 4A)</option>
                      <option value="blocked_17_5">
                        Blocked u/s 17(5) (Table 4B(1))
                      </option>
                      <option value="ineligible">Ineligible (Table 4D)</option>
                    </select>
                  </div>
                  <div className="sm:col-span-8">
                    <label
                      htmlFor={`line_itc_reason_${idx}`}
                      className="block text-xs font-medium"
                    >
                      ITC Classification Reason
                      {lineItc && lineItc !== "eligible" ? " *" : " (optional)"}
                    </label>
                    <input
                      id={`line_itc_reason_${idx}`}
                      type="text"
                      placeholder={
                        lineItc === "blocked_17_5"
                          ? "e.g. Motor vehicle <= 13 seats / Staff food & catering"
                          : "Optional ITC note"
                      }
                      className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                      {...register(`lines.${idx}.itc_reason`)}
                    />
                    {itcErr && (
                      <p role="alert" className="mt-1 text-xs text-destructive">
                        {itcErr.message}
                      </p>
                    )}
                  </div>
                </div>
                {isPurchaseOrder && (
                  <div className="grid gap-2 border-t border-border/60 pt-2 sm:grid-cols-12">
                    <div className="sm:col-span-5">
                      <label
                        htmlFor={`line_vendor_part_${idx}`}
                        className="block text-xs font-medium"
                      >
                        Vendor part code
                      </label>
                      <input
                        id={`line_vendor_part_${idx}`}
                        type="text"
                        className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                        {...register(`lines.${idx}.vendor_part_code`)}
                      />
                    </div>
                    <div className="sm:col-span-5">
                      <label
                        htmlFor={`line_required_by_${idx}`}
                        className="block text-xs font-medium"
                      >
                        Required by
                      </label>
                      <FormDatePickerInput
                        id={`line_required_by_${idx}`}
                        className="mt-1 w-full"
                        control={control}
                        name={`lines.${idx}.required_by_date`}
                      />
                      {requiredByErr && (
                        <p
                          role="alert"
                          className="mt-1 text-xs text-destructive"
                        >
                          {requiredByErr.message}
                        </p>
                      )}
                    </div>
                    {lastPoRate && (
                      <p className="m-0 text-xs text-muted-foreground sm:col-span-12">
                        {formatLastPoRateHint(lastPoRate)}
                      </p>
                    )}
                  </div>
                )}
              </>
            );
          }}
        />

        <div className="grid gap-4 lg:grid-cols-2">
          <div className="diagnostic">
            <label htmlFor="purchase_notes" className="block text-sm font-medium">
              Notes
            </label>
            <textarea
              id="purchase_notes"
              rows={4}
              className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("notes")}
            />
          </div>

          <div
            className="diagnostic space-y-1 text-sm"
            aria-label="Live totals preview"
          >
            <h2 className="m-0 mb-2">
              Totals preview (authoritative Rust GST)
            </h2>
            {previewQuery.data ? (
              <>
                <div className="flex justify-between">
                  <span>Taxable value</span>
                  <span>{formatINR(previewQuery.data.total_taxable)}</span>
                </div>
                <div className="flex justify-between">
                  <span>CGST</span>
                  <span>{formatINR(previewQuery.data.total_cgst)}</span>
                </div>
                <div className="flex justify-between">
                  <span>SGST / UTGST</span>
                  <span>{formatINR(previewQuery.data.total_sgst)}</span>
                </div>
                <div className="flex justify-between">
                  <span>IGST</span>
                  <span>{formatINR(previewQuery.data.total_igst)}</span>
                </div>
                <div className="flex justify-between">
                  <span>Cess</span>
                  <span>{formatINR(previewQuery.data.total_cess)}</span>
                </div>
                <div className="flex justify-between">
                  <span>Round-off</span>
                  <span>{formatINR(previewQuery.data.round_off)}</span>
                </div>
                <div className="flex justify-between border-t border-border pt-2 text-base font-semibold">
                  <span>Grand Total</span>
                  <span>{formatINR(previewQuery.data.grand_total)}</span>
                </div>
                {watched.is_reverse_charge && (
                  <p className="m-0 pt-1 text-xs font-medium text-warning">
                    RCM active: Buyer self-assesses GST; Vendor Payable excludes
                    GST ({formatINR(previewQuery.data.total_taxable)}).
                  </p>
                )}
                <p className="m-0 pt-1 text-xs text-muted-foreground">
                  {previewQuery.data.amount_in_words}
                </p>
              </>
            ) : (
              <p className="m-0 text-muted-foreground">
                Select an item on a line to compute GST totals.
              </p>
            )}
          </div>
        </div>

        <DocumentTemplateFieldsPanel
          value={templateDraft}
          defaultAccentColor={normalizeHexColor(
            tplDesignData?.accent_color,
            "#3B0764",
          )}
          defaultLogoUrl={defaultBranding.logoUrl}
          defaultSignatureUrl={defaultBranding.signatureUrl}
          onChange={(next) => {
            if (next.templateId !== templateDraft.templateId) {
              setSelectedTemplate(next.templateId);
            }
            setTemplateDraft(next);
          }}
          onEncodeImage={async (file) => {
            const buf = Array.from(new Uint8Array(await file.arrayBuffer()));
            return encodeImage.mutateAsync(buf);
          }}
        />

      </form>

      <VariantGridDialog
        open={gridParent !== null}
        parent={gridParent}
        onClose={() => setGridParent(null)}
        onConfirm={appendVariantLines}
      />

      <Dialog
        open={pickingLineIndex !== null}
        onOpenChange={(open) => {
          if (!open) setPickingLineIndex(null);
        }}
      >
        <DialogContent className="sm:max-w-xl">
          <DialogHeader>
            <DialogTitle>Select item</DialogTitle>
            <DialogDescription>
              Search by item name, SKU, or HSN/SAC code. Uses catalog purchase
              price by default.
            </DialogDescription>
          </DialogHeader>
          {scope && pickingLineIndex !== null && (
            <ItemPicker
              onSelect={(item) => handleItemSelected(pickingLineIndex, item)}
            />
          )}
        </DialogContent>
      </Dialog>

      <QuickAddPartyDialog
        open={quickAddOpen}
        onOpenChange={setQuickAddOpen}
        defaultType="vendor"
        onCreated={(created) => {
          setExtraVendors((prev) => [...prev, created]);
          handleVendorSelect(created.id, created);
          setQuickAddOpen(false);
        }}
      />

      <Dialog open={postConfirmOpen} onOpenChange={setPostConfirmOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Post purchase bill?</DialogTitle>
            <DialogDescription>
              Once posted, supplier invoice totals, ITC classification, and
              vendor ledger entries become immutable. You can still cancel later
              with an audit reason.
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setPostConfirmOpen(false)}
              className="min-h-11"
            >
              Keep editing
            </button>
            <button
              type="button"
              disabled={postBill.isPending}
              onClick={() => {
                void onConfirmPost();
              }}
              className="min-h-11 bg-primary text-primary-foreground"
            >
              Confirm &amp; Post
            </button>
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}
