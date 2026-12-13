// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  templateForConfigWrite,
  useEditorLayout,
} from "@/features/documents/editor-layout";
import { Save, Send } from "lucide-react";
import { PageActions } from "@/components/common/PageActions";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Button } from "@/components/ui/button";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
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
import { DynamicDocumentTemplateRenderer } from "@/features/sales/components/InvoicePreviewLayouts";
import {
  emptyTemplateMeta,
  normalizeInvoiceDesignTemplate,
  parseSavedPresets,
  parseTemplateMeta,
  resolveDefaultTemplateForDocType,
  resolveDefaultTitleForDoc,
  type PrintableDocumentModel,
} from "@/features/sales/pdf/template-model";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  resolveDocumentMedia,
  useInvoiceBranding,
} from "@/features/sales/hooks/use-invoice-branding";
import {
  useBusinessSettings,
  useDocumentTemplateConfig,
  useInvoiceTemplatePreference,
  useSaveDocumentTemplateConfig,
  useStates,
  useTemplateDesignSettings,
  useValidateAndEncodeImage,
} from "@/features/setup/api/setup-api";
import { usePartiesList } from "@/features/parties/api/parties-api";
import {
  useCreateSalesDraft,
  useInvoicePreview,
  useIssueSalesInvoice,
  useSalesInvoiceDetail,
  useSalesInvoicesList,
  useUpdateSalesDraft,
} from "@/features/sales/api/sales-api";
import {
  bpsToPercentString,
  percentStringToBps,
  salesInvoiceFormSchema,
  type SalesInvoiceFormValues,
  type SalesLineFormValues,
} from "@/features/sales/schemas/sales-schema";
import type {
  InvoicePreviewInput,
  ItemDto,
  PartyDto,
  PreviewBuyerType,
  PreviewDiscount,
  PreviewRegistrationType,
  PreviewTaxTreatment,
  SalesInvoiceInput,
} from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function emptyLine(): SalesLineFormValues {
  return {
    item_id: "",
    item_name: "",
    hsn_sac: "",
    unit_code: "NOS",
    gst_rate_bps: 0,
    cess_bps: 0,
    quantity: "",
    unit_price: "",
    discount_kind: "none",
    discount_value: "",
    tax_inclusive: false,
    treatment: "taxable",
  };
}

function toPreviewDiscount(line: SalesLineFormValues): PreviewDiscount {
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

function toRegistrationType(raw?: string): PreviewRegistrationType {
  if (raw === "composition" || raw === "unregistered") return raw;
  return "regular";
}

function toBuyerType(raw: string): PreviewBuyerType {
  if (
    raw === "registered" ||
    raw === "unregistered" ||
    raw === "export_with_payment" ||
    raw === "export_without_payment" ||
    raw === "sez_with_payment" ||
    raw === "sez_without_payment"
  ) {
    return raw;
  }
  return "registered";
}

function toTreatment(raw: string): PreviewTaxTreatment {
  if (
    raw === "taxable" ||
    raw === "exempt" ||
    raw === "nil_rated" ||
    raw === "zero_rated" ||
    raw === "non_gst"
  ) {
    return raw;
  }
  return "taxable";
}

export function SalesInvoiceEditorPage() {
  const { invoiceId } = useParams();
  const [searchParams] = useSearchParams();
  const navigate = useNavigate();

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const queryDocType = searchParams.get("docType");
  const queryLinkedId = searchParams.get("linkedInvoiceId") ?? "";
  const queryTemplate = searchParams.get("template");

  const settingsQuery = useBusinessSettings(scope);
  const templatePrefQuery = useInvoiceTemplatePreference(scope);
  const templateDesignQuery = useTemplateDesignSettings(scope);
  const docConfigQuery = useDocumentTemplateConfig(scope, "sales", invoiceId);
  const saveDocConfig = useSaveDocumentTemplateConfig(scope);
  const encodeImage = useValidateAndEncodeImage();
  const statesQuery = useStates();
  const partiesQuery = usePartiesList(scope, {
    search: "",
    partyType: "all",
    activeFilter: "active",
    sortBy: "name",
    sortDir: "asc",
    limit: 500,
    offset: 0,
  });

  const existingDraftQuery = useSalesInvoiceDetail(scope, invoiceId);
  const linkedInvoiceQuery = useSalesInvoiceDetail(
    scope,
    !invoiceId && queryLinkedId ? queryLinkedId : undefined,
  );

  const createDraft = useCreateSalesDraft(scope);
  const updateDraft = useUpdateSalesDraft(scope);
  const issueInvoice = useIssueSalesInvoice(scope);

  const [savedDraftId, setSavedDraftId] = useState<string | null>(
    invoiceId ?? null,
  );
  const [autosaveStatus, setAutosaveStatus] = useState<string | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [issueConfirmOpen, setIssueConfirmOpen] = useState(false);
  const [quickAddPartyOpen, setQuickAddPartyOpen] = useState(false);
  const [pickingLineIndex, setPickingLineIndex] = useState<number | null>(null);
  const [extraParties, setExtraParties] = useState<PartyDto[]>([]);

  const qtyRefs = useRef<(HTMLInputElement | null)[]>([]);
  const hydratedRef = useRef(false);

  const supplierStateCode =
    settingsQuery.data?.profile.state_code ?? "27";
  const supplierRegType = toRegistrationType(
    settingsQuery.data?.profile.registration_type,
  );

  const initialDocType =
    queryDocType === "credit_note" ||
    queryDocType === "debit_note" ||
    queryDocType === "proforma_invoice" ||
    queryDocType === "quotation" ||
    queryDocType === "delivery_challan"
      ? queryDocType
      : "sales_invoice";

  const [editorMode, setEditorMode] = useState<"form" | "template">("form");
  const [templateOverride, setTemplateOverride] =
    useState<DocumentTemplateDraftState | null>(null);

  const {
    register,
    control,
    handleSubmit,
    reset,
    getValues,
    setValue,
    setError,
    formState: { errors, isDirty, isSubmitting },
  } = useForm<SalesInvoiceFormValues>({
    resolver: zodResolver(salesInvoiceFormSchema),
    defaultValues: {
      doc_type: initialDocType,
      linked_invoice_id: queryLinkedId,
      note_reason: "",
      doc_date: todayISO(),
      due_date: "",
      party_id: "",
      buyer_type: "registered",
      place_of_supply_state_code: supplierStateCode,
      is_reverse_charge: false,
      round_off_enabled: true,
      invoice_discount_pct: "",
      notes: settingsQuery.data?.profile.invoice_terms ?? "",
      lines: [emptyLine()],
    },
  });

  const { fields, append, remove } = useFieldArray({
    control,
    name: "lines",
  });

  // Hydrate when editing an existing draft or creating a linked note
  useEffect(() => {
    if (hydratedRef.current) return;
    if (invoiceId && existingDraftQuery.data) {
      const d = existingDraftQuery.data;
      hydratedRef.current = true;
      reset({
        doc_type:
          d.doc_type === "credit_note" ||
          d.doc_type === "debit_note" ||
          d.doc_type === "proforma_invoice" ||
          d.doc_type === "quotation" ||
          d.doc_type === "delivery_challan"
            ? d.doc_type
            : "sales_invoice",
        linked_invoice_id: d.linked_invoice_id ?? "",
        note_reason: d.note_reason ?? "",
        doc_date: d.doc_date,
        due_date: d.due_date ?? "",
        party_id: d.party_id,
        buyer_type: toBuyerType(d.buyer_type),
        place_of_supply_state_code: d.place_of_supply_state_code,
        is_reverse_charge: d.is_reverse_charge,
        round_off_enabled: d.round_off_enabled,
        invoice_discount_pct: "",
        notes: d.notes ?? "",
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
              }))
            : [emptyLine()],
      });
    } else if (!invoiceId && queryLinkedId && linkedInvoiceQuery.data) {
      const src = linkedInvoiceQuery.data;
      hydratedRef.current = true;
      reset({
        doc_type: initialDocType,
        linked_invoice_id: src.id,
        note_reason: "",
        doc_date: todayISO(),
        due_date: "",
        party_id: src.party_id,
        buyer_type: toBuyerType(src.buyer_type),
        place_of_supply_state_code: src.place_of_supply_state_code,
        is_reverse_charge: src.is_reverse_charge,
        round_off_enabled: src.round_off_enabled,
        invoice_discount_pct: "",
        notes: src.notes ?? "",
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
        })),
      });
    }
  }, [
    invoiceId,
    queryLinkedId,
    initialDocType,
    existingDraftQuery.data,
    linkedInvoiceQuery.data,
    reset,
  ]);

  // Keyboard shortcut: Ctrl+Enter / Alt+N appends a new line
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey && event.key === "Enter") || (event.altKey && event.key.toLowerCase() === "n")) {
        event.preventDefault();
        append(emptyLine());
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [append]);

  const watched = useWatch({ control });
  const canonicalTemplate = useEditorLayout(
    savedDraftId ? { sales: savedDraftId } : null,
    businessId,
    watched.party_id,
    watched.doc_type ?? initialDocType,
  );
  const [selectedTemplate, setSelectedTemplate] =
    useState<DocumentTemplateDraftState["templateId"] | null>(null);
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

  // Hydrate template defaults reactively from persisted config or settings without an effect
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
    const resolvedTpl = queryTemplate
      ? normalizeInvoiceDesignTemplate(queryTemplate)
      : canonicalTemplate ?? resolveDefaultTemplateForDocType(
          watched.doc_type ?? initialDocType,
          templatePrefQuery.data?.template_id ??
            tplDesignData?.default_sales_template ??
            "classic",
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
        cheque_favor_note:
          preset?.cheque_favor_note ??
          tplDesignData?.default_cheque_note ??
          "",
        declaration_text:
          preset?.declaration_text ??
          tplDesignData?.default_declaration ??
          undefined,
        terms_text:
          preset?.terms_text ??
          settingsQuery.data?.profile.invoice_terms ??
          "",
        additional_notes: preset?.additional_notes ?? "",
        hide_bank_details: Boolean(preset?.hide_bank_details),
        hide_upi_details: Boolean(preset?.hide_upi_details),
      }),
    };
  }, [
    canonicalTemplate,
    docConfigQuery.data,
    queryTemplate,
    watched.doc_type,
    initialDocType,
    templatePrefQuery.data?.template_id,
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

  const isNoteDoc =
    watched.doc_type === "credit_note" || watched.doc_type === "debit_note";
  const issuedInvoicesQuery = useSalesInvoicesList(
    isNoteDoc ? scope : null,
    {
      docType: "sales_invoice",
      status: "issued",
      partyId: watched.party_id ?? "",
      dateFrom: "",
      dateTo: "",
      search: "",
      sortBy: "doc_date",
      sortDir: "desc",
      limit: 200,
      offset: 0,
    },
  );
  const linkedInvoiceOptions = useMemo(() => {
    const map = new Map<
      string,
      { id: string; label: string; partyId: string }
    >();
    for (const inv of issuedInvoicesQuery.data?.items ?? []) {
      map.set(inv.id, {
        id: inv.id,
        label: `${inv.doc_number ?? "Invoice"} — ${inv.party_name_snapshot} (${formatINR(inv.grand_total)})`,
        partyId: inv.party_id,
      });
    }
    const curId = watched.linked_invoice_id?.trim() ?? "";
    if (curId && !map.has(curId)) {
      if (linkedInvoiceQuery.data?.id === curId) {
        const d = linkedInvoiceQuery.data;
        map.set(curId, {
          id: curId,
          label: `${d.doc_number ?? "Invoice"} — ${d.party_name_snapshot} (${formatINR(d.grand_total)})`,
          partyId: d.party_id,
        });
      } else if (existingDraftQuery.data?.linked_invoice_id === curId) {
        const d = existingDraftQuery.data;
        map.set(curId, {
          id: curId,
          label: `${d.linked_invoice_number ?? "Linked Invoice"} — ${d.party_name_snapshot}`,
          partyId: d.party_id,
        });
      }
    }
    return Array.from(map.values());
  }, [
    issuedInvoicesQuery.data?.items,
    watched.linked_invoice_id,
    linkedInvoiceQuery.data,
    existingDraftQuery.data,
  ]);

  const parties = useMemo(() => {
    const base = partiesQuery.data?.items ?? [];
    const seen = new Set(base.map((p) => p.id));
    return [...base, ...extraParties.filter((p) => !seen.has(p.id))];
  }, [partiesQuery.data?.items, extraParties]);

  // Debounced live preview input for Rust calc_invoice_preview
  const [debouncedPreviewInput, setDebouncedPreviewInput] =
    useState<InvoicePreviewInput | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => {
      const lines = (watched.lines ?? []).filter(
        (l): l is SalesLineFormValues =>
          Boolean(l?.item_id && l?.quantity && l?.unit_price),
      );
      if (lines.length === 0 || !watched.place_of_supply_state_code) {
        setDebouncedPreviewInput(null);
        return;
      }
      setDebouncedPreviewInput({
        registration_type: supplierRegType,
        supplier_state_code: supplierStateCode,
        place_of_supply_state_code: watched.place_of_supply_state_code,
        buyer_type: toBuyerType(watched.buyer_type ?? "registered"),
        is_reverse_charge: Boolean(watched.is_reverse_charge),
        round_off_enabled: watched.round_off_enabled ?? true,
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
  }, [watched, supplierRegType, supplierStateCode]);

  const previewQuery = useInvoicePreview(debouncedPreviewInput);

  function buildSalesInput(data: SalesInvoiceFormValues): SalesInvoiceInput | null {
    if (!financialYearId) return null;
    return {
      doc_type: data.doc_type,
      linked_invoice_id: data.linked_invoice_id?.trim() || null,
      note_reason: data.note_reason?.trim() || null,
      series_id: null,
      doc_date: data.doc_date.trim(),
      due_date: data.due_date?.trim() || null,
      financial_year_id: financialYearId,
      party_id: data.party_id,
      buyer_type: data.buyer_type,
      place_of_supply_state_code: data.place_of_supply_state_code,
      is_reverse_charge: data.is_reverse_charge,
      round_off_enabled: data.round_off_enabled,
      notes: data.notes?.trim() || null,
      idempotency_key: null,
      client_expected_grand_total: previewQuery.data?.grand_total ?? null,
      lines: data.lines.map((l) => ({
        item_id: l.item_id,
        quantity: l.quantity.trim(),
        unit_price: l.unit_price.trim(),
        discount: toPreviewDiscount(l),
        tax_inclusive: l.tax_inclusive,
        treatment: l.treatment,
      })),
    };
  }

  // Debounced autosave draft to Rust (never localStorage)
  useEffect(() => {
    if (!isDirty || !financialYearId) return;
    const timer = setTimeout(() => {
      const current = getValues();
      const parsed = salesInvoiceFormSchema.safeParse(current);
      if (!parsed.success) return;
      const payload = buildSalesInput(parsed.data);
      if (!payload) return;
      setAutosaveStatus("Autosaving draft…");
      const run = savedDraftId
        ? updateDraft.mutateAsync({ id: savedDraftId, input: payload })
        : createDraft.mutateAsync(payload);
      void run
        .then((saved) => {
          setSavedDraftId(saved.id);
          setAutosaveStatus("Draft autosaved");
        })
        .catch(() => {
          setAutosaveStatus(null);
        });
    }, 1500);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [watched, isDirty, financialYearId]);

  function handlePartySelected(partyId: string, overrideParty?: PartyDto) {
    setValue("party_id", partyId, { shouldDirty: true, shouldValidate: true });
    const party = overrideParty ?? parties.find((p) => p.id === partyId);
    if (party) {
      const pos =
        party.shipping_state_code ??
        party.billing_state_code ??
        supplierStateCode;
      setValue("place_of_supply_state_code", pos, {
        shouldDirty: true,
        shouldValidate: true,
      });
      setValue(
        "buyer_type",
        party.gstin ? "registered" : "unregistered",
        { shouldDirty: true },
      );
    }
  }

  function handleItemSelected(idx: number, item: ItemDto) {
    setValue(`lines.${idx}.item_id`, item.id, {
      shouldDirty: true,
      shouldValidate: true,
    });
    setValue(`lines.${idx}.item_name`, item.name, { shouldDirty: true });
    setValue(`lines.${idx}.hsn_sac`, item.hsn_sac_code ?? "", {
      shouldDirty: true,
    });
    setValue(`lines.${idx}.unit_code`, item.unit_code, { shouldDirty: true });
    setValue(`lines.${idx}.gst_rate_bps`, item.tax_rate_bps ?? 0, {
      shouldDirty: true,
    });
    setValue(`lines.${idx}.cess_bps`, item.cess_bps ?? 0, {
      shouldDirty: true,
    });
    if (!getValues(`lines.${idx}.quantity`)?.trim()) {
      setValue(`lines.${idx}.quantity`, "1", {
        shouldDirty: true,
        shouldValidate: true,
      });
    }
    setValue(`lines.${idx}.unit_price`, item.sale_price, {
      shouldDirty: true,
      shouldValidate: true,
    });
    setValue(`lines.${idx}.tax_inclusive`, item.tax_inclusive, {
      shouldDirty: true,
    });
    setPickingLineIndex(null);
    setTimeout(() => {
      qtyRefs.current[idx]?.focus();
    }, 0);
  }

  function applyInvoiceDiscountToLines() {
    const pct = getValues("invoice_discount_pct").trim();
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
          setError(field as keyof SalesInvoiceFormValues, {
            type: "server",
            message,
          });
        }
      }
    } else {
      setSubmitError("Unable to save document. Please try again.");
    }
  }

  async function persistTemplateConfigForDoc(docId: string) {
    const template = await templateForConfigWrite(
      { sales: docId }, explicitTemplate, !!templateOverride, templateDraft.templateId,
    );
    if (!template) return;
    await saveDocConfig.mutateAsync({
      doc_scope: "sales",
      doc_id: docId,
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

  async function saveDraftAndReturnId(
    data: SalesInvoiceFormValues,
  ): Promise<string | null> {
    setSubmitError(null);
    const payload = buildSalesInput(data);
    if (!payload) return null;
    try {
      const saved = savedDraftId
        ? await updateDraft.mutateAsync({ id: savedDraftId, input: payload })
        : await createDraft.mutateAsync(payload);
      setSavedDraftId(saved.id);
      await persistTemplateConfigForDoc(saved.id);
      setAutosaveStatus("Draft saved");
      return saved.id;
    } catch (err: unknown) {
      mapServerErrors(err);
      return null;
    }
  }

  async function onSaveDraft(data: SalesInvoiceFormValues) {
    const id = await saveDraftAndReturnId(data);
    if (id) {
      void navigate(`/sales/${id}`);
    }
  }

  async function onConfirmIssue() {
    const valid = await handleSubmit(async (data) => {
      const id = await saveDraftAndReturnId(data);
      if (!id) {
        setIssueConfirmOpen(false);
        return;
      }
      try {
        const issued = await issueInvoice.mutateAsync(id);
        setIssueConfirmOpen(false);
        void navigate(`/sales/${issued.id}`);
      } catch (err: unknown) {
        setIssueConfirmOpen(false);
        mapServerErrors(err);
      }
    })();
    return valid;
  }

  const stateNames = useMemo(() => {
    const map: Record<string, string> = {};
    for (const st of statesQuery.data ?? []) {
      map[st.code] = st.name;
    }
    return map;
  }, [statesQuery.data]);

  const livePrintableModel: PrintableDocumentModel | null = useMemo(() => {
    const biz = settingsQuery.data?.profile;
    if (!biz) return null;
    const chosenParty = parties.find((p) => p.id === watched.party_id);
    const defaultIssuerName = biz.trade_name?.trim() || biz.legal_name;
    const defaultIssuerAddr = [
      biz.address_line1,
      biz.address_line2,
      [biz.city, biz.pincode].filter(Boolean).join(" - "),
    ]
      .filter((s): s is string => Boolean(s && s.trim()))
      .join(", ");
    const prev = previewQuery.data;
    const previewLines = prev?.lines ?? [];
    const lines = (watched.lines ?? []).map((l, idx) => {
      const pl = previewLines[idx];
      return {
        id: `draft-line-${idx}`,
        line_no: idx + 1,
        name: l.item_name || `Item ${idx + 1}`,
        description_note: templateDraft.meta.line_notes[`draft-line-${idx}`] ?? "",
        hsn_sac: l.hsn_sac || "",
        unit_code: l.unit_code || "NOS",
        quantity: l.quantity || "0",
        unit_price: l.unit_price || "0.00",
        discount_amount: pl?.discount ?? "0.00",
        gross: pl?.gross ?? "0.00",
        taxable_value: pl?.taxable_value ?? "0.00",
        gst_rate_bps: l.gst_rate_bps ?? 0,
        cess_bps: l.cess_bps ?? 0,
        cgst: pl?.cgst ?? "0.00",
        sgst: pl?.sgst ?? "0.00",
        igst: pl?.igst ?? "0.00",
        cess: pl?.cess ?? "0.00",
        total_tax: pl?.total_tax ?? "0.00",
        line_total: pl?.line_total ?? "0.00",
        is_service: false,
      };
    });
    return {
      docScope: "sales",
      id: savedDraftId ?? "new-draft",
      docType: watched.doc_type ?? initialDocType,
      docNumber: existingDraftQuery.data?.doc_number ?? null,
      docDate: watched.doc_date ?? todayISO(),
      dueDate: watched.due_date || null,
      status: existingDraftQuery.data?.status ?? "draft",
      documentKind: "tax_invoice",
      taxRegime: prev?.tax_regime ?? "intra_state_sgst",
      isReverseCharge: Boolean(watched.is_reverse_charge),
      isInterState: prev?.tax_regime === "inter_state_igst",
      placeOfSupplyStateCode: watched.place_of_supply_state_code || supplierStateCode,
      linkedDocNumber: existingDraftQuery.data?.linked_invoice_number ?? null,
      linkedDocDate: existingDraftQuery.data?.linked_invoice_date ?? null,
      noteReason: watched.note_reason || null,
      issuerName: templateDraft.meta.issuer_name.trim() || defaultIssuerName,
      issuerAddress: templateDraft.meta.issuer_address.trim() || defaultIssuerAddr,
      issuerGstin: templateDraft.meta.issuer_gstin.trim() || biz.gstin || null,
      issuerPan: templateDraft.meta.issuer_pan.trim() || biz.pan || null,
      issuerEmail: templateDraft.meta.issuer_email.trim() || biz.email || null,
      issuerPhone: templateDraft.meta.issuer_phone.trim() || biz.phone || null,
      issuerLabel:
        watched.doc_type === "delivery_challan"
          ? "Challan by"
          : watched.doc_type === "quotation"
            ? "Quotation by"
            : "Billed by",
      buyerLabel:
        watched.doc_type === "delivery_challan"
          ? "Challan to"
          : watched.doc_type === "quotation"
            ? "Quotation to"
            : "Billed to",
      buyerName:
        templateDraft.meta.buyer_name.trim() ||
        chosenParty?.name ||
        "Select Customer",
      buyerBillingAddress:
        templateDraft.meta.buyer_billing_address.trim() ||
        chosenParty?.billing_address_line1 ||
        null,
      buyerShippingAddress:
        templateDraft.meta.buyer_shipping_address.trim() ||
        chosenParty?.shipping_address_line1 ||
        null,
      buyerGstin: templateDraft.meta.buyer_gstin.trim() || chosenParty?.gstin || null,
      buyerPan: templateDraft.meta.buyer_pan.trim() || chosenParty?.pan || null,
      totalGross: prev?.total_gross ?? "0.00",
      totalDiscount: prev?.total_discount ?? "0.00",
      totalTaxable: prev?.total_taxable ?? "0.00",
      totalCgst: prev?.total_cgst ?? "0.00",
      totalSgst: prev?.total_sgst ?? "0.00",
      totalIgst: prev?.total_igst ?? "0.00",
      totalCess: prev?.total_cess ?? "0.00",
      totalTax: prev?.total_tax ?? "0.00",
      roundOff: prev?.round_off ?? "0.00",
      grandTotal: prev?.grand_total ?? "0.00",
      amountInWords: prev?.amount_in_words ?? "Rupees Zero Only",
      hsnSummary: prev?.hsn_summary ?? [],
      lines,
      notes: watched.notes ?? null,
    };
  }, [
    settingsQuery.data?.profile,
    parties,
    watched,
    previewQuery.data,
    templateDraft.meta,
    savedDraftId,
    initialDocType,
    existingDraftQuery.data,
    supplierStateCode,
  ]);

  const errorList = Object.entries(errors)
    .map(([k, v]) => `${k}: ${v?.message ?? "Invalid"}`)
    .filter(Boolean);

  if (invoiceId && existingDraftQuery.data && existingDraftQuery.data.status !== "draft") {
    return (
      <div className="diagnostic space-y-3" role="status">
        <p>This document is already {existingDraftQuery.data.status} and cannot be edited.</p>
        <Link to={`/sales/${invoiceId}`} className="text-primary underline">
          View read-only document
        </Link>
      </div>
    );
  }

  return (
    <section
      aria-label="Sales invoice editor"
      className="space-y-4"
    >
      <PageActions backTo="/sales">
          <Button
            type="submit" form="sales-document-editor" variant="outline"
            disabled={isSubmitting || createDraft.isPending || updateDraft.isPending}
            className="min-h-9"
          >
            <Save aria-hidden="true" className="size-4" />
            Save draft
          </Button>
          <Button
            type="button"
            disabled={isSubmitting || issueInvoice.isPending}
            onClick={() => {
              void handleSubmit(() => setIssueConfirmOpen(true))();
            }}
            className="min-h-9"
          >
            <Send aria-hidden="true" className="size-4" />
            Issue invoice
          </Button>
      </PageActions>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h1 className="mt-1 mb-0">
            {savedDraftId ? "Edit draft" : "New sales document"}
          </h1>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {autosaveStatus && (
            <span role="status" className="text-xs text-muted-foreground">
              {autosaveStatus}
            </span>
          )}
          <Tabs value={editorMode} onValueChange={(value) => {
            if (value === "form" || value === "template") setEditorMode(value);
          }}>
            <TabsList aria-label="Editor view">
              <TabsTrigger value="form">Form Editor</TabsTrigger>
              <TabsTrigger value="template">Live Template Preview &amp; Edit</TabsTrigger>
            </TabsList>
          </Tabs>
        </div>
      </div>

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
        id="sales-document-editor"
        onSubmit={(e) => {
          void handleSubmit(onSaveDraft)(e);
        }}
        noValidate
        className="space-y-5"
      >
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
              <option value="sales_invoice">Tax Sales Invoice</option>
              <option value="proforma_invoice">Proforma Invoice</option>
              <option value="quotation">Quotation / Estimate</option>
              <option value="delivery_challan">E-Way Bill</option>
              <option value="credit_note">Credit Note</option>
              <option value="debit_note">Debit Note</option>
            </select>
          </div>

          <div>
            <label htmlFor="doc_date" className="block text-sm font-medium">
              Document date *
            </label>
            <FormDatePickerInput
              id="doc_date"
              className="mt-1 w-full"
              control={control}
              name="doc_date"
            />
            {errors.doc_date && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.doc_date.message}
              </p>
            )}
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

          <div>
            <label htmlFor="buyer_type" className="block text-sm font-medium">
              Buyer / Supply type
            </label>
            <select
              id="buyer_type"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("buyer_type")}
            >
              <option value="registered">Registered (B2B)</option>
              <option value="unregistered">Unregistered (B2C)</option>
              <option value="export_with_payment">Export (with IGST)</option>
              <option value="export_without_payment">Export (LUT/Bond)</option>
              <option value="sez_with_payment">SEZ (with IGST)</option>
              <option value="sez_without_payment">SEZ (LUT/Bond)</option>
            </select>
          </div>

          <div className="sm:col-span-2">
            <label htmlFor="party_id" className="block text-sm font-medium">
              Party (Customer) *
            </label>
            <SelectWithAddNew
              id="party_id"
              value={watched.party_id ?? ""}
              onChange={handlePartySelected}
              addNewLabel="+ Quick add party"
              onAddNew={() => setQuickAddPartyOpen(true)}
              placeholder="Select party…"
              aria-invalid={errors.party_id ? true : undefined}
            >
              {parties.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                  {p.gstin ? ` (${p.gstin})` : ""}
                </option>
              ))}
            </SelectWithAddNew>
            {errors.party_id && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.party_id.message}
              </p>
            )}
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
              {(statesQuery.data ?? []).length > 0 ? (
                statesQuery.data?.map((st) => (
                  <option key={st.code} value={st.code}>
                    {st.code} — {st.name}
                  </option>
                ))
              ) : (
                <option value={supplierStateCode}>{supplierStateCode}</option>
              )}
            </select>
            {errors.place_of_supply_state_code && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.place_of_supply_state_code.message}
              </p>
            )}
          </div>

          <div className="flex flex-col justify-end gap-1">
            <label className="flex min-h-11 items-center gap-2 text-sm">
              <input type="checkbox" {...register("is_reverse_charge")} />
              Reverse charge (RCM)
            </label>
            <label className="flex min-h-11 items-center gap-2 text-sm">
              <input type="checkbox" {...register("round_off_enabled")} />
              Round-off to ₹1
            </label>
          </div>
        </div>

        {(watched.doc_type === "credit_note" ||
          watched.doc_type === "debit_note") && (
          <div className="diagnostic grid gap-4 sm:grid-cols-2">
            <div>
              <label
                htmlFor="linked_invoice_id"
                className="block text-sm font-medium"
              >
                Linked Invoice *
              </label>
              <select
                id="linked_invoice_id"
                value={watched.linked_invoice_id ?? ""}
                aria-invalid={errors.linked_invoice_id ? true : undefined}
                onChange={(e) => {
                  const id = e.target.value;
                  setValue("linked_invoice_id", id, {
                    shouldDirty: true,
                    shouldValidate: true,
                  });
                  const chosen = linkedInvoiceOptions.find((o) => o.id === id);
                  if (chosen?.partyId && !watched.party_id) {
                    handlePartySelected(chosen.partyId);
                  }
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                <option value="">Select issued invoice…</option>
                {linkedInvoiceOptions.map((opt) => (
                  <option key={opt.id} value={opt.id}>
                    {opt.label}
                  </option>
                ))}
              </select>
              {errors.linked_invoice_id && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.linked_invoice_id.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor="note_reason"
                className="block text-sm font-medium"
              >
                Credit / Debit note reason
              </label>
              <input
                id="note_reason"
                type="text"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("note_reason")}
              />
            </div>
          </div>
        )}

        <DocumentLineItemsSection
          fields={fields}
          lines={watched.lines ?? []}
          lineErrors={errors.lines}
          previewLines={previewQuery.data?.lines}
          invoiceDiscountPctProps={register("invoice_discount_pct")}
          onApplyInvoiceDiscount={applyInvoiceDiscountToLines}
          onAddLine={() => append(emptyLine())}
          onRemoveLine={remove}
          onPickItem={(idx) => setPickingLineIndex(idx)}
          registerQuantity={(idx) => register(`lines.${idx}.quantity`)}
          onQtyRef={(idx, el) => {
            qtyRefs.current[idx] = el;
          }}
          registerUnitPrice={(idx) => register(`lines.${idx}.unit_price`)}
          registerDiscountKind={(idx) => register(`lines.${idx}.discount_kind`)}
          registerDiscountValue={(idx) => register(`lines.${idx}.discount_value`)}
          registerTreatment={(idx) => register(`lines.${idx}.treatment`)}
          registerTaxInclusive={(idx) => register(`lines.${idx}.tax_inclusive`)}
        />

        <div className="grid gap-4 lg:grid-cols-2">
          <div className="diagnostic">
            <label htmlFor="invoice_notes" className="block text-sm font-medium">
              Notes &amp; terms
            </label>
            <textarea
              id="invoice_notes"
              rows={4}
              className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("notes")}
            />
          </div>

          <div
            className="diagnostic space-y-1 text-sm"
            aria-label="Live totals preview"
          >
            <h2 className="m-0 mb-2">Totals preview (authoritative Rust GST)</h2>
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
            "#1D4ED8",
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

        {editorMode === "template" &&
          settingsQuery.data?.profile &&
          livePrintableModel && (
            <div className="overflow-x-auto rounded-xl border border-border bg-white p-4 text-slate-900 shadow-sm">
              <DynamicDocumentTemplateRenderer
                design={templateDraft.templateId}
                doc={livePrintableModel}
                business={settingsQuery.data.profile}
                templateSettings={tplDesignData}
                stateNames={stateNames}
                docTitle={
                  templateDraft.documentTitle.trim() ||
                  resolveDefaultTitleForDoc(
                    livePrintableModel.docType,
                    livePrintableModel.documentKind,
                    templateDraft.templateId,
                  )
                }
                copyBadge="ORIGINAL FOR RECIPIENT"
                accentColor={normalizeHexColor(
                  templateDraft.accentColorOverride || tplDesignData?.accent_color,
                  "#1D4ED8",
                )}
                safeLogo={resolveDocumentMedia(
                  templateDraft.logoMode,
                  templateDraft.logoDataUrl,
                  defaultBranding.logoUrl,
                )}
                safeSignature={resolveDocumentMedia(
                  templateDraft.signatureMode,
                  templateDraft.signatureDataUrl,
                  defaultBranding.signatureUrl,
                )}
                logoMode={templateDraft.logoMode}
                signatureMode={templateDraft.signatureMode}
                qrImgSrc={null}
                meta={templateDraft.meta}
                editMode
                onTitleChange={(next) =>
                  setTemplateDraft((prev) => ({ ...prev, documentTitle: next }))
                }
                onMetaChange={(patch) =>
                  setTemplateDraft((prev) => ({
                    ...prev,
                    meta: { ...prev.meta, ...patch },
                  }))
                }
                onLogoFileChange={(f) => {
                  void f.arrayBuffer().then((ab) =>
                    encodeImage
                      .mutateAsync(Array.from(new Uint8Array(ab)))
                      .then((url) =>
                        setTemplateDraft((prev) => ({
                          ...prev,
                          logoMode: "custom",
                          logoDataUrl: url,
                        })),
                      ),
                  );
                }}
                onLogoModeChange={(mode) =>
                  setTemplateDraft((prev) => ({
                    ...prev,
                    logoMode: mode,
                    logoDataUrl: mode === "default" ? null : prev.logoDataUrl,
                  }))
                }
                onSignatureFileChange={(f) => {
                  void f.arrayBuffer().then((ab) =>
                    encodeImage
                      .mutateAsync(Array.from(new Uint8Array(ab)))
                      .then((url) =>
                        setTemplateDraft((prev) => ({
                          ...prev,
                          signatureMode: "custom",
                          signatureDataUrl: url,
                        })),
                      ),
                  );
                }}
                onSignatureModeChange={(mode) =>
                  setTemplateDraft((prev) => ({
                    ...prev,
                    signatureMode: mode,
                    signatureDataUrl:
                      mode === "default" ? null : prev.signatureDataUrl,
                  }))
                }
              />
            </div>
          )}

      </form>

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
              Search by item name, SKU, or HSN/SAC code.
            </DialogDescription>
          </DialogHeader>
          {pickingLineIndex !== null && (
            <ItemPicker
              selectedItemId={watched.lines?.[pickingLineIndex]?.item_id}
              onSelect={(item) => handleItemSelected(pickingLineIndex, item)}
            />
          )}
        </DialogContent>
      </Dialog>

      <QuickAddPartyDialog
        open={quickAddPartyOpen}
        onOpenChange={setQuickAddPartyOpen}
        defaultType="customer"
        onCreated={(party) => {
          setExtraParties((prev) => [...prev, party]);
          handlePartySelected(party.id, party);
        }}
      />

      <Dialog open={issueConfirmOpen} onOpenChange={setIssueConfirmOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Confirm issue</DialogTitle>
            <DialogDescription>
              Issuing assigns a gapless document number and makes the invoice
              permanently immutable.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2 text-sm">
            {previewQuery.data && (
              <p className="m-0 font-semibold">
                Grand total: {formatINR(previewQuery.data.grand_total)}
              </p>
            )}
            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setIssueConfirmOpen(false)}
                className="min-h-11"
              >
                Keep as draft
              </button>
              <button
                type="button"
                disabled={issueInvoice.isPending}
                onClick={() => {
                  void onConfirmIssue();
                }}
                className="min-h-11 bg-primary text-primary-foreground"
              >
                {issueInvoice.isPending ? "Issuing…" : "Confirm issue"}
              </button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}
