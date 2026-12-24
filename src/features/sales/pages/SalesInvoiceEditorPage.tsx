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
import { useTranslation } from "react-i18next";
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
  TransportDispatchSection,
  type DocumentTemplateDraftState,
} from "@/components";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import { BatchTrackingFields } from "@/components/common/BatchTrackingFields";
import { VariantGridDialog } from "@/components/common/VariantGridDialog";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import { useStockOnHandMap } from "@/features/inventory/api/inventory-api";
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
import { compareDecimalStrings, formatINR } from "@/lib/format";
import { exportHints } from "@/features/sales/lib/export-hints";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { useQuery } from "@tanstack/react-query";
import { useWorkGuard } from "@/features/updates/api/updates-api";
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
import { useWarehouses } from "@/features/inventory/api/inventory-api";
import {
  useCreateSalesDraft,
  useInvoicePreview,
  useIssueSalesInvoice,
  useLastSaleRates,
  useSalesInvoiceDetail,
  useSalesInvoicesList,
  useSaveConstructionDetails,
  useUpdateSalesDraft,
} from "@/features/sales/api/sales-api";
import {
  bpsToPercentString,
  emptyConstructionFormValues,
  percentStringToBps,
  salesInvoiceFormSchema,
  type SalesInvoiceFormValues,
  type SalesLineFormValues,
} from "@/features/sales/schemas/sales-schema";
import { buildConstructionLineInputs } from "@/features/sales/lib/construction";
import { ConstructionBillingPanel } from "@/features/sales/components/ConstructionBillingPanel";
import {
  CommercialDetailsPanel,
  SalesLineExtras,
} from "@/features/documents/CommercialDetailsPanel";
import {
  formToCommercialDetails,
  isCommercialDocType,
  useSaveCommercialDetails,
} from "@/features/documents/api/commercial-api";
import type {
  InvoicePreviewInput,
  ItemDto,
  PartyDto,
  ConstructionInvoiceInput,
  PreviewBuyerType,
  PreviewDiscount,
  PreviewDiscountStep,
  PreviewRegistrationType,
  PreviewTaxTreatment,
  SalesInvoiceInput,
  SalesInvoiceDto,
  SalesInvoiceLineDto,
} from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function addDaysISO(iso: string, days: number): string {
  const [year, month, day] = iso.split("-").map(Number);
  const date = new Date(Date.UTC(year, month - 1, day + days));
  return date.toISOString().slice(0, 10);
}

function emptyCommercialFormValues(): Partial<SalesInvoiceFormValues> {
  return {
    valid_until: "",
    purpose: "",
    reference_quotation_id: "",
    reference_text: "",
    advance_requested: "",
    advance_requested_percent: "0",
    advance_due_date: "",
    early_pay_discount_percent: "",
    early_pay_within_days: "",
    lock_quoted_prices: false,
    enquiry_ref: "",
    enquiry_date: "",
    kind_attention: "",
    subject: "",
    project_name: "",
    delivery_time: "",
    delivery_basis: "",
    payment_terms_text: "",
    gst_basis: "",
    warranty_text: "",
    inclusions_text: "",
    exclusions_text: "",
    challan_purpose: "",
    consignee_type: "",
    ship_from_address: "",
    ship_to_address: "",
    reference_doc: "",
    expected_return_date: "",
    packages: "",
    gross_weight: "",
    net_weight: "",
  };
}

function commercialFormFromDto(
  dto: NonNullable<SalesInvoiceDto["commercial"]>,
): Partial<SalesInvoiceFormValues> {
  return {
    valid_until: dto.valid_until ?? "",
    purpose: (dto.purpose ?? "") as SalesInvoiceFormValues["purpose"],
    reference_quotation_id: dto.reference_quotation_id ?? "",
    reference_text: dto.reference_text ?? "",
    advance_requested: dto.advance_requested ?? "",
    advance_requested_percent: dto.advance_requested_percent ?? "0",
    advance_due_date: dto.advance_due_date ?? "",
    early_pay_discount_percent: dto.early_pay_discount_percent ?? "",
    early_pay_within_days:
      dto.early_pay_within_days != null
        ? String(dto.early_pay_within_days)
        : "",
    lock_quoted_prices: Boolean(dto.lock_quoted_prices),
    enquiry_ref: dto.enquiry_ref ?? "",
    enquiry_date: dto.enquiry_date ?? "",
    kind_attention: dto.kind_attention ?? "",
    subject: dto.subject ?? "",
    project_name: dto.project_name ?? "",
    delivery_time: dto.delivery_time ?? "",
    delivery_basis: (dto.delivery_basis ??
      "") as SalesInvoiceFormValues["delivery_basis"],
    payment_terms_text: dto.payment_terms_text ?? "",
    gst_basis: (dto.gst_basis ?? "") as SalesInvoiceFormValues["gst_basis"],
    warranty_text: dto.warranty_text ?? "",
    inclusions_text: dto.inclusions_text ?? "",
    exclusions_text: dto.exclusions_text ?? "",
    challan_purpose: (dto.challan_purpose ??
      "") as SalesInvoiceFormValues["challan_purpose"],
    consignee_type: (dto.consignee_type ??
      "") as SalesInvoiceFormValues["consignee_type"],
    ship_from_address: dto.ship_from_address ?? "",
    ship_to_address: dto.ship_to_address ?? "",
    reference_doc: dto.reference_doc ?? "",
    expected_return_date: dto.expected_return_date ?? "",
    packages: dto.packages != null ? String(dto.packages) : "",
    gross_weight: dto.gross_weight ?? "",
    net_weight: dto.net_weight ?? "",
  };
}

function lineExtrasFromDto(
  line: SalesInvoiceLineDto,
): Pick<
  SalesLineFormValues,
  | "is_optional"
  | "packages"
  | "gross_weight"
  | "net_weight"
  | "batch_no"
  | "serial_no"
  | "expiry_date"
  | "condition_note"
> {
  return {
    is_optional: line.is_optional,
    packages: line.packages != null ? String(line.packages) : "",
    gross_weight: line.gross_weight ?? "",
    net_weight: line.net_weight ?? "",
    batch_no: line.batch_no ?? "",
    serial_no: line.serial_no ?? "",
    expiry_date: line.expiry_date ?? "",
    condition_note: line.condition_note ?? "",
  };
}

type ConstructionFormValues = SalesInvoiceFormValues["construction"];

function emptyTransport(): SalesInvoiceFormValues["transport"] {
  return {
    transporter_name: "",
    transporter_id: "",
    transport_mode: "",
    vehicle_no: "",
    vehicle_type: "",
    driver_name: "",
    driver_mobile: "",
    transport_doc_type: "",
    transport_doc_no: "",
    transport_doc_date: "",
    dispatch_from: "",
    destination: "",
    eway_bill_no: "",
    eway_bill_valid_until: "",
    supplier_ref: "",
    other_ref: "",
    distance_km: "",
  };
}

function toTransportInput(
  transport: Partial<SalesInvoiceFormValues["transport"]> | null | undefined,
): NonNullable<SalesInvoiceInput["transport"]> | null {
  const values = Object.values(transport ?? {}).filter((value) =>
    (value ?? "").trim(),
  );
  if (values.length === 0) return null;
  return {
    transporter_name: (transport?.transporter_name ?? "").trim() || null,
    transporter_id: (transport?.transporter_id ?? "").trim() || null,
    transport_mode: transport?.transport_mode || null,
    vehicle_no: (transport?.vehicle_no ?? "").trim() || null,
    vehicle_type: transport?.vehicle_type || null,
    driver_name: (transport?.driver_name ?? "").trim() || null,
    driver_mobile: (transport?.driver_mobile ?? "").trim() || null,
    transport_doc_type: transport?.transport_doc_type || null,
    transport_doc_no: (transport?.transport_doc_no ?? "").trim() || null,
    transport_doc_date: (transport?.transport_doc_date ?? "").trim() || null,
    dispatch_from: (transport?.dispatch_from ?? "").trim() || null,
    destination: (transport?.destination ?? "").trim() || null,
    eway_bill_no: (transport?.eway_bill_no ?? "").trim() || null,
    eway_bill_valid_until:
      (transport?.eway_bill_valid_until ?? "").trim() || null,
    supplier_ref: (transport?.supplier_ref ?? "").trim() || null,
    other_ref: (transport?.other_ref ?? "").trim() || null,
    distance_km: (transport?.distance_km ?? "").trim()
      ? parseInt(transport!.distance_km!.trim(), 10)
      : null,
  };
}

function transportFromDto(
  transport: SalesInvoiceDto["transport"],
): SalesInvoiceFormValues["transport"] {
  if (!transport) return emptyTransport();
  return {
    transporter_name: transport.transporter_name ?? "",
    transporter_id: transport.transporter_id ?? "",
    transport_mode: (transport.transport_mode ?? "") as SalesInvoiceFormValues["transport"]["transport_mode"],
    vehicle_no: transport.vehicle_no ?? "",
    vehicle_type: (transport.vehicle_type ?? "") as SalesInvoiceFormValues["transport"]["vehicle_type"],
    driver_name: transport.driver_name ?? "",
    driver_mobile: transport.driver_mobile ?? "",
    transport_doc_type: (transport.transport_doc_type ?? "") as SalesInvoiceFormValues["transport"]["transport_doc_type"],
    transport_doc_no: transport.transport_doc_no ?? "",
    transport_doc_date: transport.transport_doc_date ?? "",
    dispatch_from: transport.dispatch_from ?? "",
    destination: transport.destination ?? "",
    eway_bill_no: transport.eway_bill_no ?? "",
    eway_bill_valid_until: transport.eway_bill_valid_until ?? "",
    supplier_ref: transport.supplier_ref ?? "",
    other_ref: transport.other_ref ?? "",
    distance_km: transport.distance_km ? String(transport.distance_km) : "",
  };
}

function moneyExceeds(raw: string, limitPaise: bigint): boolean {
  const [whole = "0", fraction = ""] = raw.trim().split(".");
  try {
    return (
      BigInt(whole) * 100n + BigInt(fraction.padEnd(2, "0").slice(0, 2)) >
      limitPaise
    );
  } catch {
    return false;
  }
}

function emptyLine(): SalesLineFormValues {
  return {
    item_id: "",
    item_name: "",
    hsn_sac: "",
    unit_code: "NOS",
    unit_options: [],
    gst_rate_bps: 0,
    cess_bps: 0,
    quantity: "",
    unit_price: "",
    discount_kind: "none",
    discount_value: "",
    scheme_discount_steps: [],
    price_resolved: false,
    price_source: "",
    price_list_label: "",
    scheme_label: "",
    scheme_gst_unconfirmed: false,
    tax_inclusive: false,
    treatment: "taxable",
    is_service: false,
    is_optional: false,
    packages: "",
    gross_weight: "",
    net_weight: "",
    variant_label: "",
    batch_no: "",
    serial_no: "",
    expiry_date: "",
    condition_note: "",
  };
}

function toPreviewDiscount(line: SalesLineFormValues): PreviewDiscount {
  // Scheme steps come first, then the typed discount, so the preview matches
  // the order Rust applies and stores on the issued line.
  const steps: PreviewDiscountStep[] = (line.scheme_discount_steps ?? []).map(
    (step) =>
      step.kind === "percent_bps"
        ? { kind: "percent_bps", value: step.value }
        : { kind: "amount", value: (step.value / 100).toFixed(2) },
  );
  if (line.discount_kind === "percent") {
    const bps = percentStringToBps(line.discount_value);
    if (bps !== null && bps > 0) {
      steps.push({ kind: "percent_bps", value: bps });
    }
  } else if (line.discount_kind === "amount") {
    const amt = line.discount_value.trim();
    if (amt) steps.push({ kind: "amount", value: amt });
  }
  if (steps.length === 0) return { kind: "none" };
  if (steps.length === 1) return steps[0];
  return { kind: "compound", value: steps };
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
  const { t } = useTranslation();

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const queryDocType = searchParams.get("docType");
  const queryLinkedId = searchParams.get("linkedInvoiceId") ?? "";
  const queryTemplate = searchParams.get("template");

  const settingsQuery = useBusinessSettings(scope);
  const salesmenQuery = useQuery({
    queryKey: ["salesmen", "active"],
    queryFn: () => unwrapCommand(commands.listSalesmen(true)),
  });
  const costCentresQuery = useQuery({
    queryKey: ["cost-centres", "active"],
    queryFn: () => unwrapCommand(commands.listCostCentres(true)),
  });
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
  const warehousesQuery = useWarehouses(scope);
  const warehouses = useMemo(() => {
    const list = warehousesQuery.data ?? [];
    return [
      ...list.filter((warehouse) => warehouse.is_default),
      ...list.filter((warehouse) => !warehouse.is_default),
    ];
  }, [warehousesQuery.data]);

  const existingDraftQuery = useSalesInvoiceDetail(scope, invoiceId);
  const linkedInvoiceQuery = useSalesInvoiceDetail(
    scope,
    !invoiceId && queryLinkedId ? queryLinkedId : undefined,
  );

  const createDraft = useCreateSalesDraft(scope);
  const updateDraft = useUpdateSalesDraft(scope);
  const issueInvoice = useIssueSalesInvoice(scope);
  const saveConstruction = useSaveConstructionDetails(scope);
  const saveCommercial = useSaveCommercialDetails(scope);

  const [savedDraftId, setSavedDraftId] = useState<string | null>(
    invoiceId ?? null,
  );
  const [autosaveStatus, setAutosaveStatus] = useState<string | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [issueConfirmOpen, setIssueConfirmOpen] = useState(false);
  const [quickAddPartyOpen, setQuickAddPartyOpen] = useState(false);
  const [pickingLineIndex, setPickingLineIndex] = useState<number | null>(null);
  // B06 grid entry: the parent whose variants are being filled in.
  const [gridParent, setGridParent] = useState<ItemDto | null>(null);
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
    queryDocType === "delivery_challan" ||
    queryDocType === "sales_order"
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
      salesman_id: "",
      cost_centre_id: "",
      linked_invoice_id: queryLinkedId,
      note_reason: "",
      doc_date: todayISO(),
      due_date: "",
      warehouse_id: "",
      party_id: "",
      buyer_type: "registered",
      supply_type: "b2b",
      buyer_gstin: "",
      buyer_state_code: "",
      place_of_supply_state_code: supplierStateCode,
      place_of_supply_reason: "",
      customer_po_no: "",
      customer_po_date: "",
      challan_ref: "",
      payment_mode: "",
      received_now: "",
      declaration_text: "",
      jurisdiction_text: "",
      cheque_note: "",
      transport: emptyTransport(),
      is_reverse_charge: false,
      round_off_enabled: true,
      invoice_discount_pct: "",
      notes: settingsQuery.data?.profile.invoice_terms ?? "",
      ...emptyCommercialFormValues(),
      construction: emptyConstructionFormValues(),
      lines: [emptyLine()],
    },
  });

  const { fields, append, remove } = useFieldArray({
    control,
    name: "lines",
  });
  useWorkGuard("dirty_form", isDirty);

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
          d.doc_type === "delivery_challan" ||
          d.doc_type === "sales_order"
            ? d.doc_type
            : "sales_invoice",
        salesman_id: d.salesman_id ?? "",
        cost_centre_id: d.cost_centre_id ?? "",
        linked_invoice_id: d.linked_invoice_id ?? "",
        note_reason: d.note_reason ?? "",
        doc_date: d.doc_date,
        due_date: d.due_date ?? "",
        warehouse_id: d.warehouse_id ?? "",
        party_id: d.party_id,
        buyer_type: toBuyerType(d.buyer_type),
        supply_type: d.supply_type as SalesInvoiceFormValues["supply_type"],
        buyer_gstin: d.party_gstin_snapshot ?? "",
        buyer_state_code: d.party_billing_state_code_snapshot ?? "",
        place_of_supply_state_code: d.place_of_supply_state_code,
        place_of_supply_reason: d.place_of_supply_reason ?? "",
        customer_po_no: d.customer_po_no ?? "",
        customer_po_date: d.customer_po_date ?? "",
        challan_ref: d.challan_ref ?? "",
        payment_mode: (d.payment_mode ?? "") as SalesInvoiceFormValues["payment_mode"],
        received_now: d.received_now ?? "",
        declaration_text: d.declaration_text ?? "",
        jurisdiction_text: d.jurisdiction_text ?? "",
        cheque_note: d.cheque_note ?? "",
        transport: transportFromDto(d.transport),
        is_reverse_charge: d.is_reverse_charge,
        round_off_enabled: d.round_off_enabled,
        invoice_discount_pct: "",
        notes: d.notes ?? "",
        ...emptyCommercialFormValues(),
        ...(d.commercial ? commercialFormFromDto(d.commercial) : {}),
        lines:
          d.lines.length > 0
            ? d.lines.map((l) => ({
                item_id: l.item_id,
                item_name: l.item_name_snapshot,
                hsn_sac: l.hsn_sac_snapshot,
                unit_code: l.unit_code_snapshot,
                unit_options: [
                  {
                    unit_code: l.unit_code_snapshot,
                    conversion_ratio_thousandths:
                      l.unit_conversion_ratio_thousandths || 1000,
                  },
                ],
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
                ...lineExtrasFromDto(l),
              }))
            : [emptyLine()],
        construction: d.construction
          ? {
              active: true,
              project_id: d.construction.project_id,
              work_order_id: d.construction.work_order_id,
              bill_type: d.construction.bill_type as ConstructionFormValues["bill_type"],
              bill_period_from: d.construction.bill_period_from ?? "",
              bill_period_to: d.construction.bill_period_to ?? "",
              role_preset:
                (d.construction.role_preset as ConstructionFormValues["role_preset"]) ?? "",
              retention_percent: d.construction.deductions.retention_percent,
              advance_recovery_amount:
                d.construction.deductions.advance_recovery_amount,
              other_deduction_amount:
                d.construction.deductions.other_deduction_amount,
              other_deduction_label: "",
              labour_cess_percent:
                d.construction.deductions.labour_cess_percent,
              tds_info_amount: d.construction.deductions.tds_info_amount,
              groups: d.construction.groups.map((group) => ({
                id: group.id,
                group_kind: group.group_kind as ConstructionFormValues["groups"][number]["group_kind"],
                label: group.label,
                default_sac: group.default_sac ?? "",
                default_rate: group.default_rate ?? "",
                sort_order: group.sort_order,
              })),
              lines: d.construction.lines.map((line) => ({
                group_id: line.group_id ?? "",
                boq_item_no: line.boq_item_no ?? "",
                contract_qty: line.contract_qty ?? "",
                previous_qty: line.previous_qty,
                this_bill_qty: line.this_bill_qty,
                cumulative_qty: line.cumulative_qty,
                percent_complete: line.percent_complete,
                is_variation: line.is_variation,
              })),
            }
          : emptyConstructionFormValues(),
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
        warehouse_id: src.warehouse_id ?? "",
        party_id: src.party_id,
        buyer_type: toBuyerType(src.buyer_type),
        supply_type: src.supply_type as SalesInvoiceFormValues["supply_type"],
        buyer_gstin: src.party_gstin_snapshot ?? "",
        buyer_state_code: src.party_billing_state_code_snapshot ?? "",
        place_of_supply_state_code: src.place_of_supply_state_code,
        place_of_supply_reason: src.place_of_supply_reason ?? "",
        customer_po_no: src.customer_po_no ?? "",
        customer_po_date: src.customer_po_date ?? "",
        challan_ref: src.challan_ref ?? "",
        payment_mode: (src.payment_mode ?? "") as SalesInvoiceFormValues["payment_mode"],
        received_now: src.received_now ?? "",
        declaration_text: src.declaration_text ?? "",
        jurisdiction_text: src.jurisdiction_text ?? "",
        cheque_note: src.cheque_note ?? "",
        transport: transportFromDto(src.transport),
        is_reverse_charge: src.is_reverse_charge,
        round_off_enabled: src.round_off_enabled,
        invoice_discount_pct: "",
        notes: src.notes ?? "",
        ...emptyCommercialFormValues(),
        ...(src.commercial ? commercialFormFromDto(src.commercial) : {}),
        lines: src.lines.map((l) => ({
          item_id: l.item_id,
          item_name: l.item_name_snapshot,
          hsn_sac: l.hsn_sac_snapshot,
          unit_code: l.unit_code_snapshot,
          unit_options: [
            {
              unit_code: l.unit_code_snapshot,
              conversion_ratio_thousandths:
                l.unit_conversion_ratio_thousandths || 1000,
            },
          ],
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
          ...lineExtrasFromDto(l),
        })),
        construction: emptyConstructionFormValues(),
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

  // Default validity when the document type changes and the field is empty.
  const lastDocTypeRef = useRef<string | null>(null);
  useEffect(() => {
    const docType = watched.doc_type;
    if (!docType || lastDocTypeRef.current === docType) return;
    lastDocTypeRef.current = docType;
    if (docType === "proforma_invoice") {
      if (!getValues("valid_until")?.trim()) {
        setValue("valid_until", addDaysISO(todayISO(), 7), {
          shouldDirty: false,
        });
      }
      if (!getValues("advance_requested_percent")?.trim()) {
        setValue("advance_requested_percent", "0", { shouldDirty: false });
      }
    } else if (docType === "quotation") {
      if (!getValues("valid_until")?.trim()) {
        setValue("valid_until", addDaysISO(todayISO(), 15), {
          shouldDirty: false,
        });
      }
    }
  }, [watched.doc_type, getValues, setValue]);

  // Keep the parallel construction line-detail array aligned with invoice lines.
  useEffect(() => {
    const current = getValues("construction");
    if (!current?.active) return;
    const count = watched.lines?.length ?? 0;
    const detail = current.lines ?? [];
    if (detail.length === count) return;
    const next = Array.from({ length: count }, (_, index) => {
      const existing = detail[index];
      if (existing) return existing;
      return {
        group_id: "",
        boq_item_no: "",
        contract_qty: "",
        previous_qty: "0",
        this_bill_qty: watched.lines?.[index]?.quantity ?? "",
        cumulative_qty: "",
        percent_complete: "0",
        is_variation: false,
      };
    });
    setValue("construction.lines", next, { shouldDirty: false });
  }, [watched.lines, getValues, setValue]);
  const canonicalTemplate = useEditorLayout(
    savedDraftId ? { sales: savedDraftId } : null,
    businessId,
    watched.party_id,
    watched.doc_type ?? initialDocType,
  );
  const [selectedTemplate, setSelectedTemplate] =
    useState<DocumentTemplateDraftState["templateId"] | null>(null);

  // The router reuses this editor when only `?docType=` changes (for example
  // between the sidebar's New invoice, Proforma, Quotations and Delivery
  // challan links). Keep the open form in step with the URL so back-to-back
  // sub-menu clicks switch the document type instead of silently keeping the
  // first one.
  const lastQueryDocTypeRef = useRef(initialDocType);
  useEffect(() => {
    if (lastQueryDocTypeRef.current === initialDocType) return;
    lastQueryDocTypeRef.current = initialDocType;
    setSelectedTemplate(null);
    setValue("doc_type", initialDocType, { shouldDirty: false });
  }, [initialDocType, setValue]);
  const tplDesignData = templateDesignQuery.data;
  const defaultsHydratedRef = useRef(false);
  useEffect(() => {
    if (defaultsHydratedRef.current || !tplDesignData) return;
    defaultsHydratedRef.current = true;
    if (!getValues("declaration_text")?.trim()) {
      setValue("declaration_text", tplDesignData.default_declaration ?? "", {
        shouldDirty: false,
      });
    }
    if (!getValues("jurisdiction_text")?.trim()) {
      setValue("jurisdiction_text", tplDesignData.default_jurisdiction_text ?? "", {
        shouldDirty: false,
      });
    }
    if (!getValues("cheque_note")?.trim()) {
      setValue("cheque_note", tplDesignData.default_cheque_note ?? "", {
        shouldDirty: false,
      });
    }
  }, [tplDesignData, getValues, setValue]);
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

  const constructionMode = templateDraft.templateId === "construction_work";
  useEffect(() => {
    const current = getValues("construction") ?? emptyConstructionFormValues();
    if (constructionMode && !current.active) {
      setValue(
        "construction",
        { ...emptyConstructionFormValues(), ...current, active: true },
        { shouldDirty: false },
      );
    } else if (!constructionMode && current.active) {
      setValue("construction", { ...current, active: false }, {
        shouldDirty: false,
      });
    }
  }, [constructionMode, getValues, setValue]);

  const isNoteDoc =
    watched.doc_type === "credit_note" || watched.doc_type === "debit_note";
  const issuedInvoicesQuery = useSalesInvoicesList(
    isNoteDoc ? scope : null,
    {
      docType: "sales_invoice",
      status: "issued",
      partyId: watched.party_id ?? "",
      projectId: "",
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

  const selectedPartyForWarning = useMemo(
    () => parties.find((p) => p.id === watched.party_id),
    [parties, watched.party_id],
  );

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
        received_now: watched.received_now?.trim() || null,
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

  // B07: credit and overdue evaluation runs on the latest authoritative total
  // so the editor can warn before the user presses Issue.
  const creditQuery = useQuery({
    queryKey: [
      "pricing",
      "credit",
      watched.party_id ?? "",
      previewQuery.data?.grand_total ?? "0",
    ],
    queryFn: () =>
      unwrapCommand(
        commands.getCreditCheck({
          party_id: watched.party_id ?? "",
          document_total: previewQuery.data?.grand_total ?? "0",
        }),
      ),
    enabled:
      scope !== null &&
      Boolean(watched.party_id) &&
      watched.doc_type === "sales_invoice" &&
      previewQuery.data?.grand_total !== undefined,
  });
  const credit = creditQuery.data;
  const { map: stockOnHandByItem } = useStockOnHandMap(scope);

  // B05: item tracking flags decide whether a line shows batch/serial fields.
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
    for (const item of itemsQuery.data?.items ?? []) {
      out.set(item.id, {
        track_batch: item.track_batch,
        track_serial: item.track_serial,
        has_expiry: item.has_expiry,
      });
    }
    return out;
  }, [itemsQuery.data?.items]);
  const lastRatesQuery = useLastSaleRates(
    scope,
    watched.party_id,
    (watched.lines ?? [])
      .map((line) => line?.item_id ?? "")
      .filter((id): id is string => Boolean(id)),
  );
  const lastRatesByItem = useMemo(
    () =>
      new Map(
        (lastRatesQuery.data ?? []).map((rate) => [rate.item_id, rate]),
      ),
    [lastRatesQuery.data],
  );
  const hints = exportHints({
    grandTotal: previewQuery.data?.grand_total ?? "0.00",
    hasGoods: (watched.lines ?? []).some(
      (line) => Boolean(line?.item_id) && !line?.is_service,
    ),
    einvoiceApplicable: Boolean(settingsQuery.data?.profile.einvoice_applicable),
  });
  const chosenParty = parties.find((p) => p.id === watched.party_id);
  const taxChipText = previewQuery.data
    ? previewQuery.data.document_kind === "bill_of_supply"
      ? "Bill of Supply — GST not charged"
      : previewQuery.data.tax_regime === "inter_state_igst"
        ? "Inter-state: IGST"
        : previewQuery.data.tax_regime === "intra_state_utgst"
          ? "Union territory: CGST + UTGST"
          : previewQuery.data.tax_regime === "intra_state_sgst"
            ? "Intra-state: CGST + SGST"
            : "No GST"
    : null;
  const posOverridden =
    Boolean(watched.buyer_state_code) &&
    watched.place_of_supply_state_code !== watched.buyer_state_code;
  const shipToDiffers =
    Boolean(chosenParty?.shipping_state_code) &&
    chosenParty?.shipping_state_code !== watched.place_of_supply_state_code;

  function buildSalesInput(data: SalesInvoiceFormValues): SalesInvoiceInput | null {
    if (!financialYearId) return null;
    return {
      doc_type: data.doc_type,
      salesman_id: data.salesman_id?.trim() || null,
      cost_centre_id: data.cost_centre_id?.trim() || null,
      linked_invoice_id: data.linked_invoice_id?.trim() || null,
      note_reason: data.note_reason?.trim() || null,
      series_id: null,
      doc_date: data.doc_date.trim(),
      due_date: data.due_date?.trim() || null,
      warehouse_id: data.warehouse_id?.trim() || null,
      financial_year_id: financialYearId,
      party_id: data.party_id,
      buyer_type: data.buyer_type,
      supply_type: data.supply_type,
      place_of_supply_state_code: data.place_of_supply_state_code,
      place_of_supply_reason: data.place_of_supply_reason?.trim() || null,
      customer_po_no: data.customer_po_no?.trim() || null,
      customer_po_date: data.customer_po_date?.trim() || null,
      challan_ref: data.challan_ref?.trim() || null,
      payment_mode: data.payment_mode || null,
      declaration_text: data.declaration_text?.trim() || null,
      jurisdiction_text: data.jurisdiction_text?.trim() || null,
      cheque_note: data.cheque_note?.trim() || null,
      received_now: data.received_now?.trim() || null,
      transport: toTransportInput(data.transport),
      is_reverse_charge: data.is_reverse_charge,
      round_off_enabled: data.round_off_enabled,
      notes: data.notes?.trim() || null,
      idempotency_key: null,
      client_expected_grand_total: previewQuery.data?.grand_total ?? null,
      lines: data.lines.map((l) => ({
        item_id: l.item_id,
        quantity: l.quantity.trim(),
        unit_code: l.unit_code.trim() || null,
        // A resolved line sends no price, so Rust applies the list/party price.
        // The form keeps its own copy purely to render.
        unit_price: l.price_resolved ? null : l.unit_price.trim(),
        discount: toPreviewDiscount(l),
        tax_inclusive: l.tax_inclusive,
        treatment: l.treatment,
        // B05: the batch/serial snapshot must reach Rust so stock moves from
        // the batch the user picked, not just a printed note.
        batch_no: l.batch_no?.trim() || null,
        serial_no: l.serial_no?.trim() || null,
        expiry_date: l.expiry_date?.trim() || null,
        condition_note: l.condition_note?.trim() || null,
        scheme_discount_steps:
          (l.scheme_discount_steps ?? []).length > 0
            ? l.scheme_discount_steps
            : null,
      })),
    };
  }

  function buildConstructionInput(
    data: SalesInvoiceFormValues,
  ): ConstructionInvoiceInput | null {
    const construction = data.construction;
    if (!construction?.active) return null;
    return {
      project_id: construction.project_id ?? "",
      work_order_id: construction.work_order_id ?? "",
      bill_type: construction.bill_type,
      bill_period_from: construction.bill_period_from?.trim() || null,
      bill_period_to: construction.bill_period_to?.trim() || null,
      role_preset: construction.role_preset || null,
      retention_percent: construction.retention_percent.trim() || null,
      advance_recovery_amount:
        construction.advance_recovery_amount.trim() || null,
      other_deduction_amount:
        construction.other_deduction_amount.trim() || null,
      other_deduction_label:
        construction.other_deduction_label?.trim() || null,
      labour_cess_percent: construction.labour_cess_percent.trim() || null,
      tds_info_amount: construction.tds_info_amount.trim() || null,
      groups: construction.groups.map((group) => ({
        id: group.id,
        group_kind: group.group_kind,
        label: group.label,
        default_sac: group.default_sac?.trim() || null,
        default_rate: group.default_rate?.trim() || null,
        sort_order: group.sort_order,
      })),
      lines: buildConstructionLineInputs(construction.lines, data.lines),
    };
  }

  // Persist commercial details after the draft row exists.
  async function persistCommercialFor(
    docId: string,
    data: SalesInvoiceFormValues,
  ) {
    if (!isCommercialDocType(data.doc_type)) return;
    await saveCommercial.mutateAsync({
      doc_type: data.doc_type,
      id: docId,
      details: formToCommercialDetails(
        data,
        existingDraftQuery.data?.commercial ?? null,
      ),
    });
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
      const constructionPayload = buildConstructionInput(parsed.data);
      setAutosaveStatus("Autosaving draft…");
      const run = savedDraftId
        ? updateDraft.mutateAsync({ id: savedDraftId, input: payload })
        : createDraft.mutateAsync(payload);
      void run
        .then(async (saved) => {
          setSavedDraftId(saved.id);
          if (constructionPayload) {
            await saveConstruction.mutateAsync({
              invoiceId: saved.id,
              input: constructionPayload,
            });
          }
          await persistCommercialFor(saved.id, parsed.data);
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
        party.billing_state_code ??
        party.shipping_state_code ??
        supplierStateCode;
      setValue("place_of_supply_state_code", pos, {
        shouldDirty: true,
        shouldValidate: true,
      });
      setValue("buyer_state_code", party.billing_state_code ?? "", {
        shouldDirty: true,
      });
      setValue("buyer_gstin", party.gstin ?? "", { shouldDirty: true });
      setValue(
        "buyer_type",
        party.gstin ? "registered" : "unregistered",
        { shouldDirty: true },
      );
      setValue(
        "supply_type",
        watched.supply_type === "sez" || watched.supply_type === "export"
          ? watched.supply_type
          : party.gstin
            ? "b2b"
            : "b2c",
        { shouldDirty: true },
      );
    }
  }

  /**
   * B07: asks Rust for the price this party should pay, honouring price lists,
   * quantity slabs and party-item prices. Only runs when a party is chosen; the
   * user can still type over the result, which marks the line manual.
   */
  async function refreshResolvedPrice(idx: number, itemId: string) {
    const partyId = getValues("party_id");
    if (!partyId || !itemId) return;
    const quantity = getValues(`lines.${idx}.quantity`)?.trim() || "1";
    try {
      const result = await unwrapCommand(
        commands.resolvePrices({
          party_id: partyId,
          doc_date: getValues("doc_date"),
          lines: [
            {
              item_id: itemId,
              quantity,
              unit_code: getValues(`lines.${idx}.unit_code`)?.trim() || null,
            },
          ],
        }),
      );
      const resolved = result.lines[0];
      if (!resolved) return;
      // Do not clobber a price the user has since typed on this line.
      if (getValues(`lines.${idx}.item_id`) !== itemId) return;
      setValue(`lines.${idx}.unit_price`, resolved.unit_price, {
        shouldDirty: true,
        shouldValidate: true,
      });
      setValue(`lines.${idx}.price_resolved`, true, { shouldDirty: true });
      setValue(`lines.${idx}.price_source`, resolved.price_source, {
        shouldDirty: true,
      });
      setValue(
        `lines.${idx}.price_list_label`,
        resolved.price_list_name ?? "",
        { shouldDirty: true },
      );
      setValue(`lines.${idx}.scheme_label`, resolved.scheme_label ?? "", {
        shouldDirty: true,
      });
      setValue(
        `lines.${idx}.scheme_discount_steps`,
        resolved.discount_steps.map((step) => ({
          kind: step.kind === "amount_paise" ? "amount_paise" : "percent_bps",
          value: step.value,
        })) as SalesLineFormValues["scheme_discount_steps"],
        { shouldDirty: true },
      );
      setValue(
        `lines.${idx}.scheme_gst_unconfirmed`,
        resolved.scheme_gst_unconfirmed,
        { shouldDirty: true },
      );
    } catch {
      // A failed lookup leaves the catalogue price in place; the user can retry
      // or type a price. It must never block billing.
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
    setValue(
      `lines.${idx}.unit_options`,
      [
        { unit_code: item.unit_code, conversion_ratio_thousandths: 1000 },
        ...item.alternate_units.map((alt) => ({
          unit_code: alt.unit_code,
          unit_description: alt.unit_description,
          conversion_ratio_thousandths: alt.conversion_ratio_thousandths,
        })),
      ],
      { shouldDirty: true },
    );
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
    setValue(`lines.${idx}.price_resolved`, false, { shouldDirty: true });
    setValue(`lines.${idx}.tax_inclusive`, item.tax_inclusive, {
      shouldDirty: true,
    });
    setValue(`lines.${idx}.is_service`, item.is_service, {
      shouldDirty: true,
    });
    void refreshResolvedPrice(idx, item.id);
    setPickingLineIndex(null);
    setTimeout(() => {
      qtyRefs.current[idx]?.focus();
    }, 0);
  }

  function appendVariantLines(lines: { item: ItemDto; quantity: string }[]) {
    for (const { item, quantity } of lines) {
      const line = emptyLine();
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
        unit_price: item.sale_price,
        tax_inclusive: item.tax_inclusive,
        is_service: item.is_service,
        variant_label: item.variant_attributes
          .map((a) => a.attribute_value)
          .join(" / "),
      });
    }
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
      const constructionPayload = buildConstructionInput(data);
      if (constructionPayload) {
        await saveConstruction.mutateAsync({
          invoiceId: saved.id,
          input: constructionPayload,
        });
      }
      await persistCommercialFor(saved.id, data);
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
      documentKind: prev?.document_kind ?? "tax_invoice",
      supplyType: watched.supply_type ?? "b2b",
      taxRegime: prev?.tax_regime ?? "intra_state_sgst",
      isReverseCharge: Boolean(watched.is_reverse_charge),
      isInterState: prev?.tax_regime === "inter_state_igst",
      placeOfSupplyStateCode: watched.place_of_supply_state_code || supplierStateCode,
      placeOfSupplyReason: watched.place_of_supply_reason || null,
      customerPoNo: watched.customer_po_no || null,
      customerPoDate: watched.customer_po_date || null,
      challanRef: watched.challan_ref || null,
      paymentMode: watched.payment_mode || null,
      declarationText: watched.declaration_text || null,
      jurisdictionText: watched.jurisdiction_text || null,
      chequeNote: watched.cheque_note || null,
      receivedNow: watched.received_now?.trim() || "0.00",
      settledAmount: "0.00",
      balanceDue: prev?.balance_due ?? "0.00",
      transport: toTransportInput(watched.transport ?? emptyTransport()),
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
      construction: existingDraftQuery.data?.construction ?? null,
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
      <PageActions>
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
        <div className="flex flex-wrap items-center gap-2">
          <h1 className="mt-1 mb-0">
            {savedDraftId ? "Edit draft" : "New sales document"}
          </h1>
          {existingDraftQuery.data?.created_by_agent &&
            existingDraftQuery.data.status === "draft" && (
              <span
                className="inline-flex items-center rounded border border-border bg-muted px-2 py-1 text-xs font-medium text-muted-foreground"
                title={t("documentWorkflow.action.createdByAssistant")}
              >
                {t("documentWorkflow.action.createdByAssistant")}
              </span>
            )}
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

      {(credit?.exceeded || (credit?.overdue_invoices ?? 0) > 0) && (
        <div
          role="status"
          className="space-y-1 rounded-md border border-amber-300 bg-amber-50 p-3 text-sm text-amber-900"
        >
          {credit?.exceeded && (
            <p className="m-0">
              <strong>
                {credit.credit_action === "block"
                  ? "Credit limit blocks this bill."
                  : "Credit limit warning."}
              </strong>{" "}
              Outstanding {formatINR(credit.outstanding)} plus this bill is{" "}
              {formatINR(credit.projected)}, against a limit of{" "}
              {formatINR(credit.credit_limit)}.
            </p>
          )}
          {(credit?.overdue_invoices ?? 0) > 0 && (
            <p className="m-0">
              <strong>
                {credit?.overdue_action === "block"
                  ? "Overdue invoices block this bill."
                  : "Overdue invoices."}
              </strong>{" "}
              {credit?.overdue_invoices} invoice(s),{" "}
              {formatINR(credit?.overdue_amount ?? "0.00")} past due.
            </p>
          )}
        </div>
      )}

      {(hints.ewayMayApply || hints.einvoiceMayApply) && (
        <div className="space-y-1 rounded-md border border-amber-300 bg-amber-50 p-3 text-sm text-amber-900">
          {hints.ewayMayApply && (
            <p className="m-0">
              <strong>E-way bill may be required.</strong> The consignment
              value including tax is above ₹50,000. This is a hint, not a legal
              determination.
            </p>
          )}
          {hints.einvoiceMayApply && (
            <p className="m-0">
              <strong>E-invoice may apply.</strong> The business profile marks
              turnover above the e-invoice threshold. Generate the IRN first if
              the transaction is covered.
            </p>
          )}
          {savedDraftId && (
            <Link to={`/sales/${savedDraftId}`} className="font-medium underline">
              Open GST portal export
            </Link>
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
        {selectedPartyForWarning?.gstin_status === "cancelled" && (
          <p
            role="alert"
            className="m-0 rounded-md border border-destructive p-3 text-sm text-destructive"
          >
            The party&apos;s GSTIN is marked cancelled. Verify it on the GST
            portal before issuing documents.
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
              <option value="sales_invoice">Tax Sales Invoice</option>
              <option value="proforma_invoice">Proforma Invoice</option>
              <option value="quotation">Quotation / Estimate</option>
              <option value="delivery_challan">E-Way Bill</option>
              <option value="sales_order">Sales Order</option>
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

          <div>
            <label htmlFor="supply_type" className="block text-sm font-medium">
              Supply type *
            </label>
            <select
              id="supply_type"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("supply_type", {
                onChange: (event) => {
                  const value = String(
                    (event.target as HTMLSelectElement).value,
                  ) as SalesInvoiceFormValues["supply_type"];
                  const derived =
                    value === "b2c"
                      ? "unregistered"
                      : value === "sez"
                        ? "sez_without_payment"
                        : value === "export"
                          ? "export_without_payment"
                          : value === "nil_rated" && !watched.buyer_gstin
                            ? "unregistered"
                            : "registered";
                  setValue("buyer_type", derived as SalesInvoiceFormValues["buyer_type"], {
                    shouldDirty: true,
                  });
                },
              })}
            >
              <option value="b2b">B2B — registered buyer</option>
              <option value="b2c">B2C — unregistered buyer</option>
              <option value="sez">SEZ</option>
              <option value="export">Export</option>
              <option value="deemed_export">Deemed export</option>
              <option value="nil_rated">Nil-rated</option>
            </select>
            {errors.supply_type && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.supply_type.message}
              </p>
            )}
            {watched.supply_type === "sez" || watched.supply_type === "export" ? (
              <select
                aria-label="SEZ or export GST payment"
                className="mt-2 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                {...register("buyer_type")}
              >
                <option value="export_with_payment">Export / SEZ — pay IGST</option>
                <option value="export_without_payment">Export / SEZ — LUT or bond</option>
                <option value="sez_with_payment">SEZ — pay IGST</option>
                <option value="sez_without_payment">SEZ — LUT or bond</option>
              </select>
            ) : (
              <input type="hidden" {...register("buyer_type")} />
            )}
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

        <div className="diagnostic grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <div className="flex items-end">
            {taxChipText && (
              <span className="rounded-full border border-border bg-muted px-3 py-1.5 text-xs font-medium">
                {taxChipText}
              </span>
            )}
          </div>
          {posOverridden && (
            <div className="sm:col-span-2">
              <label
                htmlFor="place_of_supply_reason"
                className="block text-sm font-medium"
              >
                Place-of-supply override reason *
              </label>
              <input
                id="place_of_supply_reason"
                type="text"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("place_of_supply_reason")}
              />
              {errors.place_of_supply_reason && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.place_of_supply_reason.message}
                </p>
              )}
            </div>
          )}
          <div>
            <label
              htmlFor="customer_po_no"
              className="block text-sm font-medium"
            >
              Customer PO no.
            </label>
            <input
              id="customer_po_no"
              type="text"
              maxLength={30}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("customer_po_no")}
            />
            {errors.customer_po_no && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.customer_po_no.message}
              </p>
            )}
          </div>
          <div>
            <label
              htmlFor="customer_po_date"
              className="block text-sm font-medium"
            >
              Customer PO date
            </label>
            <FormDatePickerInput
              id="customer_po_date"
              className="mt-1 w-full"
              control={control}
              name="customer_po_date"
            />
            {errors.customer_po_date && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.customer_po_date.message}
              </p>
            )}
          </div>
          <div>
            <label htmlFor="challan_ref" className="block text-sm font-medium">
              Challan reference
            </label>
            <input
              id="challan_ref"
              type="text"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("challan_ref")}
            />
          </div>
          <div>
            <label htmlFor="payment_mode" className="block text-sm font-medium">
              Payment mode
            </label>
            <select
              id="payment_mode"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("payment_mode")}
            >
              <option value="">Not specified</option>
              <option value="cash">Cash</option>
              <option value="upi">UPI</option>
              <option value="cheque">Cheque</option>
              <option value="neft_rtgs">NEFT / RTGS</option>
              <option value="credit">Credit</option>
            </select>
            {errors.payment_mode && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.payment_mode.message}
              </p>
            )}
          </div>
          <div>
            <label htmlFor="salesman_id" className="block text-sm font-medium">
              Salesman / broker (commission report only)
            </label>
            <select
              id="salesman_id"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("salesman_id")}
            >
              <option value="">None</option>
              {(Array.isArray(salesmenQuery.data) ? salesmenQuery.data : []).map((sm) => (
                <option key={sm.id} value={sm.id}>
                  {sm.name} ({(sm.commission_rate_bps / 100).toFixed(2)}%)
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="cost_centre_id" className="block text-sm font-medium">
              Cost centre / project
            </label>
            <select
              id="cost_centre_id"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("cost_centre_id")}
            >
              <option value="">None</option>
              {(Array.isArray(costCentresQuery.data) ? costCentresQuery.data : []).map((cc) => (
                <option key={cc.id} value={cc.id}>
                  {cc.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="received_now" className="block text-sm font-medium">
              Received now
            </label>
            <input
              id="received_now"
              type="text"
              inputMode="decimal"
              placeholder="0.00"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("received_now")}
            />
            {errors.received_now && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.received_now.message}
              </p>
            )}
          </div>
          {shipToDiffers && (
            <p className="text-xs text-muted-foreground sm:col-span-2 lg:col-span-4">
              Ship-to state differs from the place of supply. The standalone
              e-way bill export requires the buyer&apos;s state as place of
              supply with no separate shipping address; this is a warning, not
              a block.
            </p>
          )}
          {previewQuery.data?.document_kind === "bill_of_supply" && (
            <p className="rounded border border-border bg-muted px-3 py-2 text-xs font-medium sm:col-span-2 lg:col-span-4">
              Bill of Supply: the supplier&apos;s registration does not permit
              charging GST. Tax columns are hidden on the statutory layout.
            </p>
          )}
          <div className="sm:col-span-2">
            <label
              htmlFor="declaration_text"
              className="block text-sm font-medium"
            >
              Declaration
            </label>
            <textarea
              id="declaration_text"
              rows={2}
              className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("declaration_text")}
            />
          </div>
          <div className="sm:col-span-2">
            <label
              htmlFor="jurisdiction_text"
              className="block text-sm font-medium"
            >
              Jurisdiction
            </label>
            <textarea
              id="jurisdiction_text"
              rows={2}
              className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("jurisdiction_text")}
            />
          </div>
          <div className="sm:col-span-2">
            <label htmlFor="cheque_note" className="block text-sm font-medium">
              Cheque / remittance note
            </label>
            <textarea
              id="cheque_note"
              rows={2}
              className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("cheque_note")}
            />
          </div>
        </div>

        <CommercialDetailsPanel
          control={control}
          register={register}
          errors={errors}
          docType={watched.doc_type ?? initialDocType}
          workflowStatus={existingDraftQuery.data?.workflow_status ?? "draft"}
          revision={existingDraftQuery.data?.commercial?.revision ?? 0}
          hasSuccessor={existingDraftQuery.data?.has_successor ?? false}
          consignmentValue={
            previewQuery.data?.grand_total ??
            existingDraftQuery.data?.commercial?.consignment_value ??
            "0.00"
          }
        />

        <TransportDispatchSection
          control={control}
          register={register}
          defaultOpen={
            templateDraft.templateId === "tax_invoice_format" ||
            moneyExceeds(previewQuery.data?.grand_total ?? "0.00", 5_000_000n)
          }
        />

        {constructionMode && (
          <ConstructionBillingPanel
            scope={scope}
            invoiceId={savedDraftId}
            partyId={watched.party_id ?? ""}
            control={control}
            register={register}
            setValue={setValue}
            lines={(watched.lines ?? []) as SalesLineFormValues[]}
            constructionLineErrors={
              errors.construction?.lines as
                | Array<{ this_bill_qty?: { message?: string } } | undefined>
                | undefined
            }
            previewGrandTotal={previewQuery.data?.grand_total}
            previewTaxableTotal={previewQuery.data?.total_taxable}
            onPickItem={(index) => setPickingLineIndex(index)}
            onAddLine={() => append(emptyLine())}
          />
        )}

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
            {t("inventory.gridEntry")}
          </Button>
        </div>

        <DocumentLineItemsSection
          fields={fields}
          lines={(watched.lines ?? []) as SalesLineFormValues[]}
          lineErrors={errors.lines}
          previewLines={previewQuery.data?.lines}
          invoiceDiscountPctProps={register("invoice_discount_pct")}
          onApplyInvoiceDiscount={applyInvoiceDiscountToLines}
          onAddLine={() => append(emptyLine())}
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
          registerDiscountKind={(idx) => register(`lines.${idx}.discount_kind`)}
          registerDiscountValue={(idx) => register(`lines.${idx}.discount_value`)}
          registerTreatment={(idx) => register(`lines.${idx}.treatment`)}
          registerTaxInclusive={(idx) => register(`lines.${idx}.tax_inclusive`)}
          extraVersions={watched.lines?.map((line) => {
            const rate = lastRatesByItem.get(line.item_id ?? "");
            return [
              line.item_id ?? "",
              JSON.stringify(rate ?? null),
              existingDraftQuery.data?.has_successor ?? false,
            ].join("|");
          })}
          renderLineExtra={(idx) => {
            const itemMeta = itemsQuery.data?.items.find(
              (candidate) => candidate.id === watched.lines?.[idx]?.item_id,
            );
            const linePrice = watched.lines?.[idx]?.unit_price ?? "";
            const belowCost =
              itemMeta !== undefined &&
              linePrice.trim() !== "" &&
              compareDecimalStrings(linePrice.trim(), itemMeta.purchase_price) <
                0;
            const stock = stockOnHandByItem.get(
              watched.lines?.[idx]?.item_id ?? "",
            );
            const outOfStock =
              itemMeta !== undefined &&
              itemMeta.track_stock &&
              stock !== undefined &&
              compareDecimalStrings(stock.current_stock, "0") === 0;
            const rate = lastRatesByItem.get(
              watched.lines?.[idx]?.item_id ?? "",
            );
            const line = watched.lines?.[idx];
            const schemeLabel = line?.scheme_label?.trim() ?? "";
            const schemeGstUnconfirmed = line?.scheme_gst_unconfirmed === true;
            const priceSource = line?.price_source ?? "";
            const priceListLabel = line?.price_list_label?.trim() ?? "";
            const priceSourceText =
              priceSource === "party_price_list" ||
              priceSource === "default_price_list"
                ? priceListLabel === ""
                  ? t("sales.priceFromItem")
                  : t("sales.priceFromList", { name: priceListLabel })
                : priceSource === "party_item_price"
                  ? t("sales.priceFromPartyItem")
                  : priceSource === "item_price"
                    ? t("sales.priceFromItem")
                    : "";
            return (
              <div className="space-y-1">
                {belowCost && (
                  <p role="status" className="m-0 text-xs text-amber-700">
                    {t("sales.belowCost", {
                      price: formatINR(itemMeta?.purchase_price ?? "0.00"),
                    })}
                  </p>
                )}
                {outOfStock && (
                  <p role="status" className="m-0 text-xs text-amber-700">
                    {t("sales.outOfStock")}
                  </p>
                )}
                {watched.lines?.[idx]?.variant_label && (
                  <p className="m-0 text-xs text-muted-foreground">
                    Variant: {watched.lines[idx]?.variant_label}
                  </p>
                )}
                {rate && (
                  <p className="m-0 text-xs text-muted-foreground">
                    {t("sales.lastRate", {
                      price: formatINR(rate.unit_price),
                      date: rate.doc_date,
                      number: rate.doc_number,
                    })}
                  </p>
                )}
                {schemeLabel !== "" && (
                  <p className="m-0 text-xs text-muted-foreground">
                    {t("sales.schemeApplied", { name: schemeLabel })}
                  </p>
                )}
                {schemeGstUnconfirmed && (
                  <p role="status" className="m-0 text-xs text-amber-700">
                    {t("sales.schemeGstUnconfirmed")}
                  </p>
                )}
                {priceSourceText !== "" && !schemeGstUnconfirmed && (
                  <p className="m-0 text-xs text-muted-foreground">
                    {priceSourceText}
                  </p>
                )}
                <BatchTrackingFields
                  control={control}
                  index={idx}
                  line={watched.lines?.[idx]}
                  flags={trackingByItem.get(watched.lines?.[idx]?.item_id ?? "")}
                  disabled={existingDraftQuery.data?.has_successor ?? false}
                  register={register}
                  setValue={setValue}
                />
                <SalesLineExtras
                  register={register}
                  index={idx}
                  docType={watched.doc_type ?? initialDocType}
                  disabled={existingDraftQuery.data?.has_successor ?? false}
                  lineErrors={
                    (
                      errors.lines as unknown as
                        | Array<
                            | {
                                packages?: { message?: string };
                                gross_weight?: { message?: string };
                                net_weight?: { message?: string };
                              }
                            | undefined
                          >
                        | undefined
                    )?.[idx]
                  }
                />
              </div>
            );
          }}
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
                <div className="flex justify-between">
                  <span>Received now</span>
                  <span>
                    {formatINR(watched.received_now?.trim() || "0.00")}
                  </span>
                </div>
                <div className="flex justify-between font-semibold">
                  <span>Balance due</span>
                  <span>{formatINR(previewQuery.data.balance_due ?? "0.00")}</span>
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
          <VariantGridDialog
        open={gridParent !== null}
        parent={gridParent}
        onClose={() => setGridParent(null)}
        onConfirm={appendVariantLines}
      />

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
        allowProspect={watched.doc_type === "quotation"}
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
