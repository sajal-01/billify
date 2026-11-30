// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState } from "react";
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
import { ItemPicker, QuickAddPartyDialog } from "@/components";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { useBusinessSettings, useStates } from "@/features/setup/api/setup-api";
import { usePartiesList } from "@/features/parties/api/parties-api";
import {
  useCreateSalesDraft,
  useInvoicePreview,
  useIssueSalesInvoice,
  useSalesInvoiceDetail,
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
    quantity: "1",
    unit_price: "0.00",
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

  const settingsQuery = useBusinessSettings(scope);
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
    queryDocType === "credit_note" || queryDocType === "debit_note"
      ? queryDocType
      : "sales_invoice";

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
          d.doc_type === "credit_note" || d.doc_type === "debit_note"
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

  const errorList = Object.entries(errors)
    .map(([k, v]) => `${k}: ${v?.message ?? "Invalid"}`)
    .filter(Boolean);

  return (
    <section
      aria-label="Sales invoice editor"
      className="space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <Link to="/sales" className="text-sm text-primary underline">
            ← Back to sales
          </Link>
          <h1 className="mt-1 mb-0">
            {savedDraftId ? "Edit draft" : "New sales document"}
          </h1>
        </div>
        {autosaveStatus && (
          <span role="status" className="text-xs text-muted-foreground">
            {autosaveStatus}
          </span>
        )}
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
              className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("doc_type")}
            >
              <option value="sales_invoice">Sales Invoice</option>
              <option value="credit_note">Credit Note</option>
              <option value="debit_note">Debit Note</option>
            </select>
          </div>

          <div>
            <label htmlFor="doc_date" className="block text-sm font-medium">
              Document date *
            </label>
            <input
              id="doc_date"
              type="text"
              placeholder="YYYY-MM-DD"
              className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("doc_date")}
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
            <input
              id="due_date"
              type="text"
              placeholder="YYYY-MM-DD"
              className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("due_date")}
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
              className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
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
            <div className="flex items-center justify-between gap-2">
              <label htmlFor="party_id" className="block text-sm font-medium">
                Party (Customer) *
              </label>
              <button
                type="button"
                onClick={() => setQuickAddPartyOpen(true)}
                className="min-h-[44px] text-xs"
              >
                + Quick add party
              </button>
            </div>
            <select
              id="party_id"
              value={watched.party_id ?? ""}
              onChange={(e) => handlePartySelected(e.target.value)}
              className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
            >
              <option value="">Select party…</option>
              {parties.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                  {p.gstin ? ` (${p.gstin})` : ""}
                </option>
              ))}
            </select>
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
              className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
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
            <label className="flex min-h-[44px] items-center gap-2 text-sm">
              <input type="checkbox" {...register("is_reverse_charge")} />
              Reverse charge (RCM)
            </label>
            <label className="flex min-h-[44px] items-center gap-2 text-sm">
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
                Linked Invoice ID *
              </label>
              <input
                id="linked_invoice_id"
                type="text"
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("linked_invoice_id")}
              />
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
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("note_reason")}
              />
            </div>
          </div>
        )}

        <div className="diagnostic space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="m-0">Line items</h2>
            <div className="flex flex-wrap items-center gap-2">
              <div className="flex items-center gap-1">
                <label
                  htmlFor="invoice_discount_pct"
                  className="text-xs font-medium"
                >
                  Invoice discount %
                </label>
                <input
                  id="invoice_discount_pct"
                  type="text"
                  placeholder="0"
                  className="min-h-[44px] w-20 rounded border border-input bg-background px-2 py-1 text-sm"
                  {...register("invoice_discount_pct")}
                />
                <button
                  type="button"
                  onClick={applyInvoiceDiscountToLines}
                  className="min-h-[44px] text-xs"
                >
                  Apply to lines
                </button>
              </div>
              <button
                type="button"
                onClick={() => append(emptyLine())}
                className="min-h-[44px] bg-secondary text-secondary-foreground text-sm"
              >
                + Add line (Ctrl+Enter)
              </button>
            </div>
          </div>

          <div className="space-y-3">
            {fields.map((field, idx) => {
              const lineVal = watched.lines?.[idx];
              const previewLine = previewQuery.data?.lines[idx];
              const lineErr = errors.lines?.[idx];
              return (
                <div
                  key={field.id}
                  className="grid gap-2 rounded-md border border-border p-3 sm:grid-cols-2 lg:grid-cols-12"
                >
                  <div className="lg:col-span-3">
                    <span className="block text-xs font-medium">
                      Item #{idx + 1} *
                    </span>
                    <button
                      type="button"
                      onClick={() => setPickingLineIndex(idx)}
                      className="mt-1 flex min-h-[44px] w-full items-center justify-between rounded border border-input bg-background px-2 py-1 text-left text-sm"
                    >
                      <span className="truncate">
                        {lineVal?.item_name || "Select item…"}
                      </span>
                      {lineVal?.hsn_sac && (
                        <span className="ml-1 font-mono text-xs text-muted-foreground">
                          {lineVal.hsn_sac}
                        </span>
                      )}
                    </button>
                    {lineErr?.item_id && (
                      <p role="alert" className="mt-1 text-xs text-destructive">
                        {lineErr.item_id.message}
                      </p>
                    )}
                  </div>

                  <div className="lg:col-span-1">
                    <label
                      htmlFor={`line_qty_${idx}`}
                      className="block text-xs font-medium"
                    >
                      Qty *
                    </label>
                    <input
                      id={`line_qty_${idx}`}
                      type="text"
                      className="mt-1 min-h-[44px] w-full rounded border border-input bg-background px-2 py-1 text-sm"
                      {...register(`lines.${idx}.quantity`)}
                      ref={(el) => {
                        register(`lines.${idx}.quantity`).ref(el);
                        qtyRefs.current[idx] = el;
                      }}
                    />
                    {lineErr?.quantity && (
                      <p role="alert" className="mt-1 text-xs text-destructive">
                        {lineErr.quantity.message}
                      </p>
                    )}
                  </div>

                  <div className="lg:col-span-2">
                    <label
                      htmlFor={`line_price_${idx}`}
                      className="block text-xs font-medium"
                    >
                      Rate (₹) *
                    </label>
                    <input
                      id={`line_price_${idx}`}
                      type="text"
                      className="mt-1 min-h-[44px] w-full rounded border border-input bg-background px-2 py-1 text-sm"
                      {...register(`lines.${idx}.unit_price`)}
                    />
                    {lineErr?.unit_price && (
                      <p role="alert" className="mt-1 text-xs text-destructive">
                        {lineErr.unit_price.message}
                      </p>
                    )}
                  </div>

                  <div className="lg:col-span-2">
                    <label
                      htmlFor={`line_disc_kind_${idx}`}
                      className="block text-xs font-medium"
                    >
                      Discount
                    </label>
                    <div className="mt-1 flex gap-1">
                      <select
                        id={`line_disc_kind_${idx}`}
                        className="min-h-[44px] rounded border border-input bg-background px-1 text-xs"
                        {...register(`lines.${idx}.discount_kind`)}
                      >
                        <option value="none">None</option>
                        <option value="percent">%</option>
                        <option value="amount">₹</option>
                      </select>
                      {lineVal?.discount_kind !== "none" && (
                        <input
                          aria-label={`Line ${idx + 1} discount value`}
                          type="text"
                          className="min-h-[44px] w-full rounded border border-input bg-background px-2 py-1 text-sm"
                          {...register(`lines.${idx}.discount_value`)}
                        />
                      )}
                    </div>
                  </div>

                  <div className="lg:col-span-2">
                    <label
                      htmlFor={`line_treat_${idx}`}
                      className="block text-xs font-medium"
                    >
                      Tax &amp; Inclusive
                    </label>
                    <div className="mt-1 flex items-center gap-2">
                      <select
                        id={`line_treat_${idx}`}
                        className="min-h-[44px] flex-1 rounded border border-input bg-background px-1 text-xs"
                        {...register(`lines.${idx}.treatment`)}
                      >
                        <option value="taxable">Taxable</option>
                        <option value="exempt">Exempt</option>
                        <option value="nil_rated">Nil rated</option>
                        <option value="zero_rated">Zero rated</option>
                        <option value="non_gst">Non-GST</option>
                      </select>
                      <label className="flex min-h-[44px] items-center gap-1 text-xs">
                        <input
                          type="checkbox"
                          {...register(`lines.${idx}.tax_inclusive`)}
                        />
                        Incl.
                      </label>
                    </div>
                  </div>

                  <div className="flex items-end justify-between gap-2 lg:col-span-2">
                    <div className="text-right text-xs">
                      <div className="text-muted-foreground">Line total</div>
                      <div className="font-semibold">
                        {previewLine
                          ? formatINR(previewLine.line_total)
                          : "—"}
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={fields.length <= 1}
                      onClick={() => remove(idx)}
                      aria-label={`Remove line ${idx + 1}`}
                      className="min-h-[44px] min-w-[44px] text-xs text-destructive"
                    >
                      Delete
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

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

        <div className="flex flex-wrap justify-end gap-3">
          <button
            type="submit"
            disabled={isSubmitting || createDraft.isPending || updateDraft.isPending}
            className="min-h-[44px] min-w-[44px]"
          >
            Save draft
          </button>
          <button
            type="button"
            disabled={isSubmitting || issueInvoice.isPending}
            onClick={() => {
              void handleSubmit(() => setIssueConfirmOpen(true))();
            }}
            className="min-h-[44px] min-w-[44px] bg-primary text-primary-foreground"
          >
            Issue invoice
          </button>
        </div>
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
                className="min-h-[44px]"
              >
                Keep as draft
              </button>
              <button
                type="button"
                disabled={issueInvoice.isPending}
                onClick={() => {
                  void onConfirmIssue();
                }}
                className="min-h-[44px] bg-primary text-primary-foreground"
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
