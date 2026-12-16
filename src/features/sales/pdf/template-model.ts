// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { hexToRgb, normalizeHexColor, pickReadableTextColor } from "@/components/common/ColorWheelPicker";
import { formatDate } from "@/lib/format";
import type {
  BusinessProfileDto,
  DocumentTemplateConfigDto,
  InvoiceTransport,
  PurchaseBillDto,
  SalesInvoiceDto,
  TemplateDesignSettingsDto,
} from "@/types/generated/bindings";

export type InvoiceDesignTemplate =
  | "tax_gst_bill"
  | "tax_invoice_format"
  | "construction_work"
  | "proforma_invoice"
  | "quotation"
  | "delivery_challan"
  | "purchase_order"
  | "classic"
  | "modern_blue";

export interface TemplateCatalogEntry {
  id: InvoiceDesignTemplate;
  name: string;
  shortLabel: string;
  purpose: string;
  description: string;
  suggestedAccent: string;
  attachedReference: boolean;
}

export const TEMPLATE_CATALOG: readonly TemplateCatalogEntry[] = [
  {
    id: "tax_gst_bill",
    name: "Tax GST Bill Template",
    shortLabel: "Tax GST Bill",
    purpose: "Tax Invoices / Services & Goods",
    description:
      "Full-bordered structured Indian GST bill with centered company block, Bill To & Place of Supply panes, invoice grid, HSN/Qty/Units/Rate table, embedded discount & CGST/SGST/IGST summary rows, amount in words, PAN, cheque note, and signatory.",
    suggestedAccent: "#1E293B",
    attachedReference: true,
  },
  {
    id: "tax_invoice_format",
    name: "Tax Invoice Format (Dispatch Grid)",
    shortLabel: "Tax Invoice Format",
    purpose: "Tax Invoices with Transport & E-Way Dispatch",
    description:
      "Shaded Tax Invoice banner with top-right LOGO box, 12-field dispatch/transport table (Due Date, Destination, Suppliers Ref, Order No, Reference No, Vehicle No, E-way Bill No, Driver M.No, Transporter Name, Mode of Payment), Buyer Details & Terms, zebra-striped SL NO/HSN/Unit table, Total Qty/Sub Total blocks, words, round-off, and declaration.",
    suggestedAccent: "#475569",
    attachedReference: true,
  },
  {
    id: "construction_work",
    name: "Invoice Template for Construction Work",
    shortLabel: "Construction Work",
    purpose: "Work / Construction & Service Billing",
    description:
      "Accent header with logo upload box, Billed by & Billed to tinted cards (with Email, Phone, Tax/GSTIN, PAN), solid accent item table, Bank Account Details card, Terms & Conditions, Additional Notes, and handwritten signature signatory block.",
    suggestedAccent: "#0284C7",
    attachedReference: true,
  },
  {
    id: "proforma_invoice",
    name: "Proforma Invoice Template",
    shortLabel: "Proforma Invoice",
    purpose: "Proforma Invoices",
    description:
      "Vibrant accent title with logo, Billed by & Billed to cards, Place & Country of Supply bar, 8-column CGST/SGST/IGST table, Bank & Payment Details with UPI QR, Terms, Additional Notes, green discount row, Total in words, EarlyPay Discount & EarlyPay Amount.",
    suggestedAccent: "#6D28D9",
    attachedReference: true,
  },
  {
    id: "quotation",
    name: "Quotation Template",
    shortLabel: "Quotation",
    purpose: "Quotations & Estimates",
    description:
      "Accent Quotation header with Quotation# & Quotation Date, logo, Quotation by & Quotation to cards, Place & Country of Supply, clean 4-column item rate table, Terms, Additional Notes, enquiry footer, green discount, Total in words, and Authorized Signature.",
    suggestedAccent: "#7C3AED",
    attachedReference: true,
  },
  {
    id: "delivery_challan",
    name: "Delivery Challan & E-Way Bill Template",
    shortLabel: "Delivery Challan",
    purpose: "Delivery Challans & Dispatch Notes",
    description:
      "Delivery Challan header (Delivery #, Delivery Date, Payment due Date, E-commerce Operator / E-way Bill), Challan by & Challan to tinted cards, accent product table, togglable Bank & UPI QR card, Terms, Additional Notes, INR summary & words, and signatory box.",
    suggestedAccent: "#6D28D9",
    attachedReference: true,
  },
  {
    id: "purchase_order",
    name: "Purchase Order Template",
    shortLabel: "Purchase Order",
    purpose: "Purchase Orders & Vendor Requests",
    description:
      "Format of Purchase Order header (Purchase Order No# & Date), logo slot, Order by & Order to tinted cards (Email, Phone, GSTIN, PAN), deep accent item table, Bank Account Details card, Terms & Conditions, Additional Notes, Totals, and signature block.",
    suggestedAccent: "#3B0764",
    attachedReference: true,
  },
  {
    id: "classic",
    name: "Classic Clean GST (Default)",
    shortLabel: "Classic Clean",
    purpose: "Clean Horizontal Sales Invoice",
    description:
      "Crisp white layout with uppercase TAX INVOICE header, 3-column metadata & address grid, horizontal item rules, UPI QR, bank details, and signatory block.",
    suggestedAccent: "#1D4ED8",
    attachedReference: false,
  },
  {
    id: "modern_blue",
    name: "Modern Blue Banner",
    shortLabel: "Modern Banner",
    purpose: "Full-Width Banner Invoice",
    description:
      "Full-width accent header banner with 4-column summary strip, tinted rounded item header, bank & UPI section, and highlighted Total Due bar.",
    suggestedAccent: "#0B74E5",
    attachedReference: false,
  },
];

export const ALL_TEMPLATE_IDS = TEMPLATE_CATALOG.map((t) => t.id);

export function normalizeInvoiceDesignTemplate(
  raw?: string | null,
): InvoiceDesignTemplate {
  const found = TEMPLATE_CATALOG.find((t) => t.id === raw);
  return found ? found.id : "classic";
}

export function resolveDefaultTemplateForDocType(
  docType: string,
  settingsDefault?: string | null,
): InvoiceDesignTemplate {
  switch (docType) {
    case "proforma_invoice":
      return "proforma_invoice";
    case "quotation":
      return "quotation";
    case "delivery_challan":
      return "delivery_challan";
    case "purchase_order":
      return "purchase_order";
    case "purchase_bill":
    case "purchase_return":
      return normalizeInvoiceDesignTemplate(settingsDefault || "tax_invoice_format");
    default:
      return normalizeInvoiceDesignTemplate(settingsDefault || "classic");
  }
}

export interface AccentPalette {
  accent: string;
  textOnAccent: "#FFFFFF" | "#0F172A" | "#000000";
  softBg: string;
  headerBg: string;
  zebraBg: string;
  borderAccent: string;
}

export function resolveAccentPalette(hex?: string | null): AccentPalette {
  const accent = normalizeHexColor(hex, "#1D4ED8");
  const [r, g, b] = hexToRgb(accent);
  const textOnAccent = pickReadableTextColor(accent);
  return {
    accent,
    textOnAccent,
    softBg: `rgba(${r}, ${g}, ${b}, 0.06)`,
    headerBg: `rgba(${r}, ${g}, ${b}, 0.14)`,
    zebraBg: `rgba(${r}, ${g}, ${b}, 0.04)`,
    borderAccent: `rgba(${r}, ${g}, ${b}, 0.35)`,
  };
}

/** Mixes #RRGGBB toward white cleanly for pdfmake (which expects #RRGGBB hex). */
export function tintHexForPdf(hex: string, whiteRatio: number): string {
  const [r, g, b] = hexToRgb(hex);
  const mix = (ch: number) =>
    Math.min(255, Math.max(0, Math.round(ch * (1 - whiteRatio) + 255 * whiteRatio)))
      .toString(16)
      .padStart(2, "0")
      .toUpperCase();
  return `#${mix(r)}${mix(g)}${mix(b)}`;
}

export interface PrintableTemplateMeta {
  // Dispatch & E-Way details
  destination: string;
  supplier_ref: string;
  order_no: string;
  reference_no: string;
  eway_bill_no: string;
  vehicle_no: string;
  transporter_name: string;
  driver_mobile: string;
  payment_mode: string;
  ecommerce_operator: string;
  country_of_supply: string;
  // Financial/display options
  early_pay_discount_pct: string;
  early_pay_cutoff: string;
  cheque_favor_note: string;
  bank_account_holder: string;
  bank_account_type: string;
  hide_bank_details: boolean;
  hide_upi_details: boolean;
  hide_signature: boolean;
  // Editable copy / party / business text overrides
  terms_text: string;
  additional_notes: string;
  declaration_text: string;
  enquiry_email: string;
  enquiry_phone: string;
  issuer_name: string;
  issuer_address: string;
  issuer_gstin: string;
  issuer_pan: string;
  issuer_email: string;
  issuer_phone: string;
  buyer_name: string;
  buyer_billing_address: string;
  buyer_shipping_address: string;
  buyer_gstin: string;
  buyer_pan: string;
  buyer_email: string;
  buyer_phone: string;
  sub_heading: string;
  line_notes: Record<string, string>;
}

export interface TemplatePresetOverride {
  document_title?: string;
  accent_color?: string;
  terms_text?: string;
  additional_notes?: string;
  declaration_text?: string;
  cheque_favor_note?: string;
  hide_bank_details?: boolean;
  hide_upi_details?: boolean;
}

export type SavedTemplatePresets = Partial<
  Record<InvoiceDesignTemplate, TemplatePresetOverride>
>;

export function parseSavedPresets(raw?: string | null): SavedTemplatePresets {
  if (!raw) return {};
  try {
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return {};
    }
    return parsed as SavedTemplatePresets;
  } catch {
    return {};
  }
}

export function emptyTemplateMeta(
  defaults?: Partial<PrintableTemplateMeta>,
): PrintableTemplateMeta {
  return {
    destination: "",
    supplier_ref: "",
    order_no: "",
    reference_no: "",
    eway_bill_no: "",
    vehicle_no: "",
    transporter_name: "",
    driver_mobile: "",
    payment_mode: "",
    ecommerce_operator: "",
    country_of_supply: "India",
    early_pay_discount_pct: "",
    early_pay_cutoff: "",
    cheque_favor_note: "",
    bank_account_holder: "",
    bank_account_type: "Current",
    hide_bank_details: false,
    hide_upi_details: false,
    hide_signature: false,
    terms_text: "",
    additional_notes: "",
    declaration_text:
      "We declare that this invoice shows the actual price of the goods described and that all particulars are true and correct.",
    enquiry_email: "",
    enquiry_phone: "",
    issuer_name: "",
    issuer_address: "",
    issuer_gstin: "",
    issuer_pan: "",
    issuer_email: "",
    issuer_phone: "",
    buyer_name: "",
    buyer_billing_address: "",
    buyer_shipping_address: "",
    buyer_gstin: "",
    buyer_pan: "",
    buyer_email: "",
    buyer_phone: "",
    sub_heading: "",
    line_notes: {},
    ...defaults,
  };
}

export function parseTemplateMeta(
  rawJson?: string | null,
  defaults?: Partial<PrintableTemplateMeta>,
): PrintableTemplateMeta {
  const base = emptyTemplateMeta(defaults);
  if (!rawJson) return base;
  try {
    const parsed: unknown = JSON.parse(rawJson);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return base;
    }
    const rec = parsed as Record<string, unknown>;
    const str = (key: keyof PrintableTemplateMeta, fallback: string) =>
      typeof rec[key] === "string" ? (rec[key] as string) : fallback;
    const bool = (key: keyof PrintableTemplateMeta, fallback: boolean) =>
      typeof rec[key] === "boolean" ? (rec[key] as boolean) : fallback;
    const lineNotes: Record<string, string> = {};
    if (
      typeof rec.line_notes === "object" &&
      rec.line_notes !== null &&
      !Array.isArray(rec.line_notes)
    ) {
      for (const [k, v] of Object.entries(rec.line_notes as Record<string, unknown>)) {
        if (typeof v === "string") lineNotes[k] = v;
      }
    }
    return {
      destination: str("destination", base.destination),
      supplier_ref: str("supplier_ref", base.supplier_ref),
      order_no: str("order_no", base.order_no),
      reference_no: str("reference_no", base.reference_no),
      eway_bill_no: str("eway_bill_no", base.eway_bill_no),
      vehicle_no: str("vehicle_no", base.vehicle_no),
      transporter_name: str("transporter_name", base.transporter_name),
      driver_mobile: str("driver_mobile", base.driver_mobile),
      payment_mode: str("payment_mode", base.payment_mode),
      ecommerce_operator: str("ecommerce_operator", base.ecommerce_operator),
      country_of_supply: str("country_of_supply", base.country_of_supply),
      early_pay_discount_pct: str("early_pay_discount_pct", base.early_pay_discount_pct),
      early_pay_cutoff: str("early_pay_cutoff", base.early_pay_cutoff),
      cheque_favor_note: str("cheque_favor_note", base.cheque_favor_note),
      bank_account_holder: str("bank_account_holder", base.bank_account_holder),
      bank_account_type: str("bank_account_type", base.bank_account_type),
      hide_bank_details: bool("hide_bank_details", base.hide_bank_details),
      hide_upi_details: bool("hide_upi_details", base.hide_upi_details),
      hide_signature: bool("hide_signature", base.hide_signature),
      terms_text: str("terms_text", base.terms_text),
      additional_notes: str("additional_notes", base.additional_notes),
      declaration_text: str("declaration_text", base.declaration_text),
      enquiry_email: str("enquiry_email", base.enquiry_email),
      enquiry_phone: str("enquiry_phone", base.enquiry_phone),
      issuer_name: str("issuer_name", base.issuer_name),
      issuer_address: str("issuer_address", base.issuer_address),
      issuer_gstin: str("issuer_gstin", base.issuer_gstin),
      issuer_pan: str("issuer_pan", base.issuer_pan),
      issuer_email: str("issuer_email", base.issuer_email),
      issuer_phone: str("issuer_phone", base.issuer_phone),
      buyer_name: str("buyer_name", base.buyer_name),
      buyer_billing_address: str("buyer_billing_address", base.buyer_billing_address),
      buyer_shipping_address: str("buyer_shipping_address", base.buyer_shipping_address),
      buyer_gstin: str("buyer_gstin", base.buyer_gstin),
      buyer_pan: str("buyer_pan", base.buyer_pan),
      buyer_email: str("buyer_email", base.buyer_email),
      buyer_phone: str("buyer_phone", base.buyer_phone),
      sub_heading: str("sub_heading", base.sub_heading),
      line_notes: lineNotes,
    };
  } catch {
    return base;
  }
}

/**
 * Computes EarlyPay discount and net payable from exact decimal money & percent
 * strings using pure integer arithmetic (zero floating point).
 */
export function computeEarlyPayExact(
  grandTotalStr: string,
  discountPctStr: string,
): { discountAmount: string; payableAmount: string } | null {
  const cleanPct = discountPctStr.trim();
  if (!cleanPct || !/^(0|[1-9]\d*)(\.\d{1,2})?$/.test(cleanPct)) return null;
  const [pw = "0", pf = ""] = cleanPct.split(".");
  const bps = BigInt(pw) * 100n + BigInt(pf.padEnd(2, "0"));
  if (bps <= 0n || bps > 10_000n) return null;

  const cleanTotal = grandTotalStr.trim();
  if (!/^-?\d+(\.\d{1,2})?$/.test(cleanTotal) || cleanTotal.startsWith("-")) {
    return null;
  }
  const [tw = "0", tf = ""] = cleanTotal.split(".");
  const totalPaise = BigInt(tw) * 100n + BigInt(tf.padEnd(2, "0"));
  // Half-up division by 10_000n
  const discPaise = (totalPaise * bps + 5_000n) / 10_000n;
  const netPaise = totalPaise >= discPaise ? totalPaise - discPaise : 0n;

  const fmt = (p: bigint) => {
    const w = p / 100n;
    const f = (p % 100n).toString().padStart(2, "0");
    return `${w}.${f}`;
  };
  return {
    discountAmount: fmt(discPaise),
    payableAmount: fmt(netPaise),
  };
}

export interface PrintableLineItem {
  id: string;
  line_no: number;
  name: string;
  description_note: string;
  hsn_sac: string;
  unit_code: string;
  quantity: string;
  unit_price: string;
  discount_amount: string;
  gross: string;
  taxable_value: string;
  gst_rate_bps: number;
  cess_bps: number;
  cgst: string;
  sgst: string;
  igst: string;
  cess: string;
  total_tax: string;
  line_total: string;
  is_service: boolean;
  /** Quotation optional/alternative line: printed but excluded from totals. */
  is_optional?: boolean;
  /** Dispatch extras carried by delivery challans. */
  packages?: number | null;
  gross_weight?: string | null;
  net_weight?: string | null;
  batch_no?: string | null;
  serial_no?: string | null;
  expiry_date?: string | null;
  condition_note?: string | null;
  /** Scheme that produced this line, shown for a zero-priced free line. */
  scheme_label?: string | null;
}

/** One line of purchase-order received / pending tracking (read-only). */
export interface PrintablePoLineTracking {
  line_id: string;
  line_no: number;
  item_id: string;
  item_name: string;
  ordered_qty: string;
  received_qty: string;
  pending_qty: string;
  vendor_part_code?: string | null;
  required_by_date?: string | null;
}

/**
 * Print-facing mirror of the commercial fields shared by proforma, quotation,
 * delivery challan and purchase order documents. Kept optional because older
 * documents, pickles and tests may not carry every field.
 */
export interface PrintableCommercialDetails {
  workflow_status: string;
  valid_until?: string | null;
  purpose?: string | null;
  advance_requested: string;
  advance_requested_percent: string;
  advance_due_date?: string | null;
  early_pay_discount_percent: string;
  early_pay_within_days?: number | null;
  revision: number;
  enquiry_ref?: string | null;
  enquiry_date?: string | null;
  kind_attention?: string | null;
  subject?: string | null;
  project_name?: string | null;
  delivery_time?: string | null;
  delivery_basis?: string | null;
  payment_terms_text?: string | null;
  gst_basis?: string | null;
  warranty_text?: string | null;
  inclusions_text?: string | null;
  exclusions_text?: string | null;
  challan_purpose?: string | null;
  consignee_type?: string | null;
  ship_from_address?: string | null;
  ship_to_address?: string | null;
  expected_return_date?: string | null;
  reference_doc?: string | null;
  packages?: number | null;
  gross_weight?: string | null;
  net_weight?: string | null;
  receiver_name?: string | null;
  receiver_ack_at?: string | null;
  consignment_value: string;
  delivery_location?: string | null;
  expected_delivery_date?: string | null;
  vendor_quote_ref?: string | null;
  vendor_quote_date?: string | null;
  indent_no?: string | null;
  cost_centre?: string | null;
  advance_percent: string;
  net_days?: number | null;
  freight_paid_by?: string | null;
  packing_terms?: string | null;
  insurance_terms?: string | null;
  quality_requirements?: string | null;
  test_certificate_required: boolean;
  approved_by?: string | null;
  approved_on?: string | null;
  po_lines?: PrintablePoLineTracking[];
}

export interface PrintableDocumentModel {
  docScope: "sales" | "purchase";
  id: string;
  docType: string;
  docNumber: string | null;
  docDate: string;
  dueDate: string | null;
  status: string;
  documentKind: string;
  supplyType: string;
  taxRegime: string;
  isReverseCharge: boolean;
  isInterState: boolean;
  placeOfSupplyStateCode: string;
  placeOfSupplyReason: string | null;
  customerPoNo: string | null;
  customerPoDate: string | null;
  challanRef: string | null;
  paymentMode: string | null;
  declarationText: string | null;
  jurisdictionText: string | null;
  chequeNote: string | null;
  receivedNow: string;
  settledAmount: string;
  balanceDue: string;
  transport: InvoiceTransport | null;
  linkedDocNumber: string | null;
  linkedDocDate: string | null;
  noteReason: string | null;
  issuerName: string;
  issuerAddress: string;
  issuerGstin: string | null;
  issuerPan: string | null;
  issuerEmail: string | null;
  issuerPhone: string | null;
  buyerLabel: string;
  issuerLabel: string;
  buyerName: string;
  buyerBillingAddress: string | null;
  buyerShippingAddress: string | null;
  buyerGstin: string | null;
  buyerPan: string | null;
  totalGross: string;
  totalDiscount: string;
  totalTaxable: string;
  totalCgst: string;
  totalSgst: string;
  totalIgst: string;
  totalCess: string;
  totalTax: string;
  roundOff: string;
  grandTotal: string;
  amountInWords: string;
  hsnSummary: SalesInvoiceDto["hsn_summary"];
  lines: PrintableLineItem[];
  notes: string | null;
  /** Construction work billing snapshot, when this document carries one. */
  construction: SalesInvoiceDto["construction"] | null;
  /** Commercial workflow state (sent, paid, expired, converted…). */
  workflowStatus?: string;
  /** True when a quotation/proforma is past its validity. */
  workflowExpired?: boolean;
  /** Revision number for quotations; printed only when greater than zero. */
  revision?: number;
  /** Commercial detail snapshot for quotation / proforma / challan / PO. */
  commercial?: PrintableCommercialDetails | null;
}

export function resolveDefaultTitleForDoc(
  docType: string,
  documentKind: string,
  design: InvoiceDesignTemplate,
): string {
  if (docType === "credit_note") return "CREDIT NOTE";
  if (docType === "debit_note") return "DEBIT NOTE";
  if (docType === "quotation" || design === "quotation") return "Quotation";
  if (docType === "proforma_invoice" || design === "proforma_invoice") {
    return "Proforma Invoice";
  }
  if (docType === "delivery_challan" || design === "delivery_challan") {
    return "Delivery Challan";
  }
  if (docType === "purchase_order" || design === "purchase_order") {
    return "Purchase Order";
  }
  if (docType === "purchase_return") return "PURCHASE RETURN";
  if (docType === "purchase_bill") return "PURCHASE BILL";
  if (design === "construction_work") return "Construction Work Invoice";
  if (documentKind === "bill_of_supply") return "BILL OF SUPPLY";
  if (documentKind === "non_gst_invoice") return "INVOICE";
  return design === "tax_invoice_format" ? "Tax Invoice" : "TAX INVOICE";
}

export function formatBusinessAddr(business: BusinessProfileDto): string {
  return [
    business.address_line1,
    business.address_line2,
    [business.city, business.pincode].filter(Boolean).join(" - "),
  ]
    .filter((s): s is string => Boolean(s && s.trim()))
    .join(", ");
}

export function mapSalesDtoToPrintable(
  invoice: SalesInvoiceDto,
  business: BusinessProfileDto,
  meta?: PrintableTemplateMeta,
): PrintableDocumentModel {
  const defaultIssuerName = business.trade_name?.trim() || business.legal_name;
  const defaultIssuerAddr = formatBusinessAddr(business);

  return {
    docScope: "sales",
    id: invoice.id,
    docType: invoice.doc_type,
    docNumber: invoice.doc_number ?? null,
    docDate: invoice.doc_date,
    dueDate: invoice.due_date ?? null,
    status: invoice.status,
    documentKind: invoice.document_kind,
    supplyType: invoice.supply_type,
    taxRegime: invoice.tax_regime,
    isReverseCharge: invoice.is_reverse_charge,
    isInterState: invoice.tax_regime === "inter_state_igst",
    placeOfSupplyStateCode: invoice.place_of_supply_state_code,
    placeOfSupplyReason: invoice.place_of_supply_reason ?? null,
    customerPoNo: invoice.customer_po_no ?? null,
    customerPoDate: invoice.customer_po_date ?? null,
    challanRef: invoice.challan_ref ?? null,
    paymentMode: invoice.payment_mode ?? null,
    declarationText: invoice.declaration_text ?? null,
    jurisdictionText: invoice.jurisdiction_text ?? null,
    chequeNote: invoice.cheque_note ?? null,
    receivedNow: invoice.received_now,
    settledAmount: invoice.settled_amount,
    balanceDue: invoice.balance_due,
    transport: invoice.transport ?? null,
    linkedDocNumber: invoice.linked_invoice_number ?? null,
    linkedDocDate: invoice.linked_invoice_date ?? null,
    noteReason: invoice.note_reason ?? null,
    issuerName: meta?.issuer_name.trim() || defaultIssuerName,
    issuerAddress: meta?.issuer_address.trim() || defaultIssuerAddr,
    issuerGstin:
      meta?.issuer_gstin.trim() ||
      invoice.supplier_gstin ||
      business.gstin ||
      null,
    issuerPan: meta?.issuer_pan.trim() || business.pan || null,
    issuerEmail: meta?.issuer_email.trim() || business.email || null,
    issuerPhone: meta?.issuer_phone.trim() || business.phone || null,
    issuerLabel:
      invoice.doc_type === "delivery_challan"
        ? "Challan by"
        : invoice.doc_type === "quotation"
          ? "Quotation by"
          : "Billed by",
    buyerLabel:
      invoice.doc_type === "delivery_challan"
        ? "Challan to"
        : invoice.doc_type === "quotation"
          ? "Quotation to"
          : "Billed to",
    buyerName: meta?.buyer_name.trim() || invoice.party_name_snapshot,
    buyerBillingAddress:
      meta?.buyer_billing_address.trim() ||
      invoice.party_billing_address_snapshot ||
      null,
    buyerShippingAddress:
      meta?.buyer_shipping_address.trim() ||
      invoice.party_shipping_address_snapshot ||
      null,
    buyerGstin: meta?.buyer_gstin.trim() || invoice.party_gstin_snapshot || null,
    buyerPan: meta?.buyer_pan.trim() || invoice.party_pan_snapshot || null,
    totalGross: invoice.total_gross,
    totalDiscount: invoice.total_discount,
    totalTaxable: invoice.total_taxable,
    totalCgst: invoice.total_cgst,
    totalSgst: invoice.total_sgst,
    totalIgst: invoice.total_igst,
    totalCess: invoice.total_cess,
    totalTax: invoice.total_tax,
    roundOff: invoice.round_off,
    grandTotal: invoice.grand_total,
    amountInWords: invoice.amount_in_words,
    hsnSummary: invoice.hsn_summary,
    construction: invoice.construction ?? null,
    workflowStatus: invoice.workflow_status,
    workflowExpired: invoice.workflow_expired,
    revision: invoice.commercial?.revision ?? 0,
    commercial: invoice.commercial ?? null,
    lines: invoice.lines.map((l) => ({
      id: l.id,
      line_no: l.line_no,
      name: l.item_name_snapshot,
      description_note: meta?.line_notes[l.id] ?? "",
      hsn_sac: l.hsn_sac_snapshot,
      unit_code: l.unit_code_snapshot,
      quantity: l.quantity,
      unit_price: l.unit_price,
      discount_amount: l.discount_amount,
      gross: l.gross,
      taxable_value: l.taxable_value,
      gst_rate_bps: l.gst_rate_bps,
      cess_bps: l.cess_bps,
      cgst: l.cgst,
      sgst: l.sgst,
      igst: l.igst,
      cess: l.cess,
      total_tax: l.total_tax,
      line_total: l.line_total,
      is_service: l.is_service_snapshot,
      is_optional: l.is_optional ?? false,
      packages: l.packages ?? null,
      gross_weight: l.gross_weight ?? null,
      net_weight: l.net_weight ?? null,
      batch_no: l.batch_no ?? null,
      serial_no: l.serial_no ?? null,
      expiry_date: l.expiry_date ?? null,
      condition_note: l.condition_note ?? null,
      // A free scheme line prints its reason; the price itself is 0.00.
      scheme_label: l.scheme_label ?? null,
    })),
    notes: invoice.notes ?? null,
  };
}

export function mapPurchaseDtoToPrintable(
  bill: PurchaseBillDto,
  business: BusinessProfileDto,
  meta?: PrintableTemplateMeta,
): PrintableDocumentModel {
  const myCompanyName = business.trade_name?.trim() || business.legal_name;
  const myAddress = formatBusinessAddr(business);
  const isPo = bill.doc_type === "purchase_order";

  // For a Purchase Order issued by us, "Order by" = our company, "Order to" = Vendor!
  // For a Purchase Bill recorded from a vendor, "Billed by" = Vendor, "Billed to" = our company.
  const issuerName = meta?.issuer_name.trim() || (isPo ? myCompanyName : bill.vendor_name_snapshot);
  const issuerAddress =
    meta?.issuer_address.trim() || (isPo ? myAddress : bill.vendor_address_snapshot ?? "");
  const issuerGstin =
    meta?.issuer_gstin.trim() ||
    (isPo ? bill.buyer_gstin_snapshot || business.gstin : bill.vendor_gstin_snapshot);
  const issuerPan = meta?.issuer_pan.trim() || (isPo ? business.pan : bill.vendor_pan_snapshot);
  const buyerName = meta?.buyer_name.trim() || (isPo ? bill.vendor_name_snapshot : myCompanyName);
  const buyerBillingAddress =
    meta?.buyer_billing_address.trim() ||
    (isPo ? bill.vendor_address_snapshot : myAddress);
  const buyerGstin =
    meta?.buyer_gstin.trim() ||
    (isPo ? bill.vendor_gstin_snapshot : bill.buyer_gstin_snapshot || business.gstin);
  const buyerPan = meta?.buyer_pan.trim() || (isPo ? bill.vendor_pan_snapshot : business.pan);

  return {
    docScope: "purchase",
    id: bill.id,
    docType: bill.doc_type,
    docNumber: bill.doc_number ?? (isPo ? null : bill.vendor_invoice_no),
    docDate: bill.bill_date,
    dueDate: bill.due_date ?? null,
    status: bill.status,
    documentKind: "tax_invoice",
    supplyType: "b2b",
    taxRegime: bill.tax_regime,
    isReverseCharge: bill.is_reverse_charge,
    isInterState: bill.tax_regime === "inter_state_igst",
    placeOfSupplyStateCode: bill.place_of_supply_state_code,
    placeOfSupplyReason: null,
    customerPoNo: null,
    customerPoDate: null,
    challanRef: null,
    paymentMode: null,
    declarationText: null,
    jurisdictionText: null,
    chequeNote: null,
    receivedNow: "0.00",
    settledAmount: "0.00",
    balanceDue: bill.grand_total,
    transport: null,
    linkedDocNumber: bill.linked_bill_number ?? null,
    linkedDocDate: null,
    noteReason: bill.return_reason ?? null,
    issuerName,
    issuerAddress,
    issuerGstin: issuerGstin ?? null,
    issuerPan: issuerPan ?? null,
    issuerEmail: meta?.issuer_email.trim() || (isPo ? (business.email ?? null) : null),
    issuerPhone: meta?.issuer_phone.trim() || (isPo ? (business.phone ?? null) : null),
    issuerLabel: isPo ? "Order by" : "Supplier",
    buyerLabel: isPo ? "Order to" : "Buyer",
    buyerName,
    buyerBillingAddress: buyerBillingAddress ?? null,
    buyerShippingAddress: meta?.buyer_shipping_address.trim() || buyerBillingAddress || null,
    buyerGstin: buyerGstin ?? null,
    buyerPan: buyerPan ?? null,
    totalGross: bill.total_gross,
    totalDiscount: bill.total_discount,
    totalTaxable: bill.total_taxable,
    totalCgst: bill.total_cgst,
    totalSgst: bill.total_sgst,
    totalIgst: bill.total_igst,
    totalCess: bill.total_cess,
    totalTax: bill.total_tax,
    roundOff: bill.round_off,
    grandTotal: bill.grand_total,
    amountInWords: bill.amount_in_words,
    hsnSummary: bill.hsn_summary,
    lines: bill.lines.map((l) => ({
      id: l.id,
      line_no: l.line_no,
      name: l.item_name_snapshot,
      description_note: meta?.line_notes[l.id] ?? "",
      hsn_sac: l.hsn_sac_snapshot,
      unit_code: l.unit_code_snapshot,
      quantity: l.quantity,
      unit_price: l.unit_price,
      discount_amount: l.discount_amount,
      gross: l.gross,
      taxable_value: l.taxable_value,
      gst_rate_bps: l.gst_rate_bps,
      cess_bps: l.cess_bps,
      cgst: l.cgst,
      sgst: l.sgst,
      igst: l.igst,
      cess: l.cess,
      total_tax: l.total_tax,
      line_total: l.line_total,
      is_service: l.is_service_snapshot,
    })),
    notes: bill.notes ?? null,
    construction: null,
    workflowStatus: bill.workflow_status,
    workflowExpired: bill.workflow_status === "expired",
    revision: bill.po_tracking?.revision ?? 0,
    commercial: bill.po_tracking ?? null,
  };
}

export function resolveEffectiveMediaUrls(params: {
  business: BusinessProfileDto;
  templateSettings?: TemplateDesignSettingsDto | null;
  docConfig?: DocumentTemplateConfigDto | null;
}): {
  logoDataUrl: string | null;
  signatureDataUrl: string | null;
} {
  const { business, templateSettings, docConfig } = params;
  let logo: string | null = business.logo_data_url ?? null;
  if (docConfig?.logo_mode === "hidden") {
    logo = null;
  } else if (docConfig?.logo_mode === "custom" && docConfig.logo_data_url) {
    logo = docConfig.logo_data_url;
  }

  let signature: string | null = templateSettings?.signature_data_url ?? null;
  if (docConfig?.signature_mode === "hidden") {
    signature = null;
  } else if (docConfig?.signature_mode === "custom" && docConfig.signature_data_url) {
    signature = docConfig.signature_data_url;
  }

  return { logoDataUrl: logo, signatureDataUrl: signature };
}

const POSITIVE_MONEY_RE = /^(?!0+(\.0{1,2})?$)\d+(\.\d{1,2})?$/;

/** True for a decimal rupee string that is strictly greater than zero. */
export function isPositiveDecimalString(
  raw: string | null | undefined,
): boolean {
  return typeof raw === "string" && POSITIVE_MONEY_RE.test(raw.trim());
}

/**
 * Amount the payment block should collect for a proforma: the advance
 * requested when set, otherwise the full grand total. Values already come from
 * Rust; this only selects one of them and never performs arithmetic.
 */
export function resolvePayNowAmount(doc: PrintableDocumentModel): string {
  const advance = doc.commercial?.advance_requested;
  return isPositiveDecimalString(advance)
    ? (advance as string).trim()
    : doc.grandTotal;
}

/** "QT-0012 Rev 2" when revision > 0, otherwise the plain document number. */
export function formatDocumentNumberWithRevision(
  docNumber: string | null | undefined,
  revision: number | null | undefined,
): string {
  const base = docNumber?.trim() || "DRAFT";
  return revision && revision > 0 ? `${base} Rev ${revision}` : base;
}

export function isDocumentExpired(doc: PrintableDocumentModel): boolean {
  return doc.workflowExpired === true || doc.workflowStatus === "expired";
}

/** Formats a date or ISO date-time for print without throwing on bad input. */
export function formatPrintDateTime(raw: string): string {
  const datePart = raw.slice(0, 10);
  const timePart =
    raw.length >= 16 && raw.includes("T") ? raw.slice(11, 16) : "";
  let date = datePart;
  try {
    date = formatDate(datePart);
  } catch {
    // Keep the original string when it is not a calendar date.
  }
  return timePart ? `${date} ${timePart}` : date;
}

function labelForEnum(
  raw: string | null | undefined,
  labels: Record<string, string>,
): string {
  const value = raw?.trim();
  if (!value) return "";
  const known = labels[value];
  if (known) return known;
  return value
    .replace(/[_-]+/g, " ")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

const PROFORMA_PURPOSE_LABELS: Record<string, string> = {
  advance_request: "Advance request",
  full_prepayment: "Full prepayment",
  export_customs: "Export / customs",
  internal_approval: "Internal approval",
  credit_support: "Credit or loan support",
};

const CHALLAN_PURPOSE_LABELS: Record<string, string> = {
  supply_invoice_to_follow: "Supply — invoice to follow",
  job_work_out: "Job work — sent out",
  job_work_in: "Job work — received back",
  stock_transfer: "Stock transfer",
  on_approval: "On approval / consignment / sample",
  sales_return: "Sales return",
  other: "Other",
};

const DELIVERY_BASIS_LABELS: Record<string, string> = {
  ex_works: "Ex-works",
  for_destination: "FOR destination",
  freight_extra: "Freight extra",
  other: "Other",
};

const GST_BASIS_LABELS: Record<string, string> = {
  extra: "GST extra",
  inclusive: "GST inclusive",
};

const CONSIGNEE_TYPE_LABELS: Record<string, string> = {
  party: "Party",
  warehouse: "Warehouse",
  job_worker: "Job worker",
};

const FREIGHT_PAID_BY_LABELS: Record<string, string> = {
  vendor: "Vendor",
  buyer: "Buyer",
};

export const formatProformaPurpose = (raw?: string | null): string =>
  labelForEnum(raw, PROFORMA_PURPOSE_LABELS);
export const formatChallanPurpose = (raw?: string | null): string =>
  labelForEnum(raw, CHALLAN_PURPOSE_LABELS);
export const formatDeliveryBasis = (raw?: string | null): string =>
  labelForEnum(raw, DELIVERY_BASIS_LABELS);
export const formatGstBasis = (raw?: string | null): string =>
  labelForEnum(raw, GST_BASIS_LABELS);
export const formatConsigneeType = (raw?: string | null): string =>
  labelForEnum(raw, CONSIGNEE_TYPE_LABELS);
export const formatFreightPaidBy = (raw?: string | null): string =>
  labelForEnum(raw, FREIGHT_PAID_BY_LABELS);

/** Human-readable PO payment terms assembled from already-stored values. */
export function formatPaymentTermsSummary(
  commercial: PrintableCommercialDetails | null | undefined,
): string {
  if (!commercial) return "";
  const parts: string[] = [];
  if (isPositiveDecimalString(commercial.advance_percent)) {
    parts.push(`${commercial.advance_percent.trim()}% advance`);
  }
  if (
    typeof commercial.net_days === "number" &&
    Number.isFinite(commercial.net_days) &&
    commercial.net_days > 0
  ) {
    parts.push(`Net ${commercial.net_days} days`);
  }
  if (commercial.payment_terms_text?.trim()) {
    parts.push(commercial.payment_terms_text.trim());
  }
  return parts.join(" · ");
}

/** Human-readable PO delivery terms from freight, packing and insurance. */
export function formatDeliveryTermsSummary(
  commercial: PrintableCommercialDetails | null | undefined,
): string {
  if (!commercial) return "";
  const parts: string[] = [];
  const freight = formatFreightPaidBy(commercial.freight_paid_by);
  if (freight) parts.push(`Freight paid by ${freight.toLowerCase()}`);
  if (commercial.packing_terms?.trim()) {
    parts.push(`Packing: ${commercial.packing_terms.trim()}`);
  }
  if (commercial.insurance_terms?.trim()) {
    parts.push(`Insurance: ${commercial.insurance_terms.trim()}`);
  }
  return parts.join(" · ");
}
