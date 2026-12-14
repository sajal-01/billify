// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";
import { purchaseBillFormSchema } from "@/features/purchases/schemas/purchase-schema";
import { salesInvoiceFormSchema } from "@/features/sales/schemas/sales-schema";
import type { InvoiceDesignTemplate } from "@/features/sales/pdf/template-model";

export type DocType =
  | "SALES_TAX_INVOICE"
  | "CONSTRUCTION_INVOICE"
  | "PROFORMA"
  | "QUOTATION"
  | "DELIVERY_CHALLAN"
  | "PURCHASE_ORDER";
export type ConversionTarget = DocType | "PURCHASE_BILL";
export type BackendDocType =
  | "sales_invoice"
  | "proforma_invoice"
  | "quotation"
  | "delivery_challan"
  | "purchase_order";

export const legacyLayoutIds = {
  tax_gst_bill: "LAY-TGB",
  tax_invoice_format: "LAY-TIF",
  classic: "LAY-CLS",
  modern_blue: "LAY-MBL",
  construction_work: "LAY-CWI",
  proforma_invoice: "LAY-PRF",
  quotation: "LAY-QTN",
  delivery_challan: "LAY-DLC",
  purchase_order: "LAY-PUR",
} as const satisfies Record<InvoiceDesignTemplate, `LAY-${string}`>;
export type LayoutId = (typeof legacyLayoutIds)[InvoiceDesignTemplate];

type Visibility =
  | "optional"
  | "separateShipTo"
  | "runningBill"
  | "advanceRequested"
  | "returnable"
  | "printOnly"
  | "readOnly";
interface Config<T extends DocType> {
  id: T;
  label: `documentTypes.${T}`;
  backendDocType: BackendDocType;
  layoutIds: readonly LayoutId[];
  sections: readonly string[];
  fieldVisibilityRules: Readonly<
    Partial<Record<Visibility, readonly string[]>>
  >;
  zodSchema: z.ZodType;
  accounting: {
    postsLedger: boolean;
    movesStock:
      "out" | "tracked_material_lines" | "by_purpose_at_dispatch" | "none";
    hasGstLiability: boolean;
    editableAfterIssue:
      | "locked"
      | "revision"
      | "revision_until_paid_or_converted"
      | "revision_before_dispatch";
  };
  seriesPrefix: string;
  statuses: readonly string[];
  allowedConversions: readonly ConversionTarget[];
  purposes?: typeof challanPurposes;
}

export const challanPurposes = {
  supply_invoice_to_follow: {
    billable: true,
    returnable: false,
    valueRequired: true,
    stock: "out",
  },
  job_work_out: {
    billable: false,
    returnable: true,
    valueRequired: true,
    stock: "to_at_party",
  },
  job_work_in: {
    billable: false,
    returnable: false,
    valueRequired: false,
    stock: "from_at_party",
  },
  stock_transfer: {
    billable: false,
    returnable: false,
    valueRequired: true,
    stock: "between_locations",
  },
  on_approval: {
    billable: "conditional",
    returnable: true,
    valueRequired: true,
    stock: "to_at_party",
  },
  sales_return: {
    billable: false,
    returnable: false,
    valueRequired: true,
    stock: "in",
  },
  other: {
    billable: false,
    returnable: "conditional",
    valueRequired: false,
    stock: "per_setting",
  },
} as const;

const header = [
  "header",
  "supplier",
  "billTo",
  "shipTo",
  "placeOfSupply",
] as const;
const summary = ["extras", "totals", "footer"] as const;
const invoiceStatuses = ["draft", "issued", "cancelled"] as const;
const commitment = {
  postsLedger: false,
  movesStock: "none",
  hasGstLiability: false,
  editableAfterIssue: "revision",
} as const;
const invoice = {
  postsLedger: true,
  movesStock: "out",
  hasGstLiability: true,
  editableAfterIssue: "locked",
} as const;

/** Describes document capabilities, not permissions, transitions or posting commands. */
export const docTypeConfig = {
  SALES_TAX_INVOICE: {
    id: "SALES_TAX_INVOICE",
    label: "documentTypes.SALES_TAX_INVOICE",
    backendDocType: "sales_invoice",
    layoutIds: ["LAY-TGB", "LAY-TIF", "LAY-CLS", "LAY-MBL"],
    sections: [...header, "lines", "transport", ...summary],
    fieldVisibilityRules: {
      separateShipTo: ["shipping_address"],
      optional: [
        "customer_po_no",
        "customer_po_date",
        "challan_reference",
        "transport",
      ],
    },
    zodSchema: salesInvoiceFormSchema.safeExtend({
      doc_type: z.literal("sales_invoice"),
    }),
    accounting: invoice,
    seriesPrefix: "INV",
    statuses: invoiceStatuses,
    allowedConversions: [],
  },
  CONSTRUCTION_INVOICE: {
    id: "CONSTRUCTION_INVOICE",
    label: "documentTypes.CONSTRUCTION_INVOICE",
    backendDocType: "sales_invoice",
    layoutIds: ["LAY-CWI"],
    sections: [
      ...header,
      "project",
      "workOrder",
      "lines",
      "extras",
      "totals",
      "deductions",
      "footer",
    ],
    fieldVisibilityRules: {
      optional: ["site_address", "deductions"],
      runningBill: [
        "ra_no",
        "previous_qty",
        "this_bill_qty",
        "cumulative_qty",
        "percent_complete",
      ],
      readOnly: ["previous_qty", "cumulative_qty", "percent_complete"],
    },
    zodSchema: salesInvoiceFormSchema.safeExtend({
      doc_type: z.literal("sales_invoice"),
    }),
    accounting: { ...invoice, movesStock: "tracked_material_lines" },
    seriesPrefix: "INV",
    statuses: invoiceStatuses,
    allowedConversions: [],
  },
  PROFORMA: {
    id: "PROFORMA",
    label: "documentTypes.PROFORMA",
    backendDocType: "proforma_invoice",
    layoutIds: ["LAY-PRF"],
    sections: [
      ...header,
      "validity",
      "purpose",
      "lines",
      "extras",
      "totals",
      "paymentInstructions",
      "delivery",
      "footer",
    ],
    fieldVisibilityRules: {
      advanceRequested: ["advance_due_date"],
      optional: [
        "reference_quotation_id",
        "early_pay_discount_percent",
        "delivery",
      ],
      printOnly: ["proforma_legend"],
    },
    zodSchema: salesInvoiceFormSchema.safeExtend({
      doc_type: z.literal("proforma_invoice"),
    }),
    accounting: {
      ...commitment,
      editableAfterIssue: "revision_until_paid_or_converted",
    },
    seriesPrefix: "PI",
    statuses: ["draft", "sent", "paid", "rejected", "expired", "converted"],
    allowedConversions: ["SALES_TAX_INVOICE"],
  },
  QUOTATION: {
    id: "QUOTATION",
    label: "documentTypes.QUOTATION",
    backendDocType: "quotation",
    layoutIds: ["LAY-QTN"],
    sections: [
      ...header,
      "enquiry",
      "validity",
      "lines",
      ...summary,
      "commercialTerms",
      "acceptance",
    ],
    fieldVisibilityRules: {
      optional: ["kind_attention", "subject", "project_name", "is_optional"],
      printOnly: ["acceptance"],
    },
    zodSchema: salesInvoiceFormSchema.safeExtend({
      doc_type: z.literal("quotation"),
    }),
    accounting: commitment,
    seriesPrefix: "QT",
    statuses: ["draft", "sent", "accepted", "rejected", "expired", "converted"],
    allowedConversions: [
      "PROFORMA",
      "SALES_TAX_INVOICE",
      "CONSTRUCTION_INVOICE",
    ],
  },
  DELIVERY_CHALLAN: {
    id: "DELIVERY_CHALLAN",
    label: "documentTypes.DELIVERY_CHALLAN",
    backendDocType: "delivery_challan",
    layoutIds: ["LAY-DLC"],
    sections: [
      "purpose",
      "header",
      "consignee",
      "shipFrom",
      "shipTo",
      "lines",
      "transport",
      "consignmentValue",
      "footer",
      "acknowledgement",
    ],
    fieldVisibilityRules: {
      returnable: ["expected_return_date"],
      optional: ["transport", "reference_doc"],
      printOnly: ["acknowledgement"],
    },
    purposes: challanPurposes,
    zodSchema: salesInvoiceFormSchema.safeExtend({
      doc_type: z.literal("delivery_challan"),
    }),
    accounting: {
      ...commitment,
      movesStock: "by_purpose_at_dispatch",
      editableAfterIssue: "revision_before_dispatch",
    },
    seriesPrefix: "DC",
    statuses: [
      "draft",
      "issued",
      "delivered",
      "returned",
      "partially_billed",
      "billed",
      "cancelled",
    ],
    allowedConversions: ["SALES_TAX_INVOICE"],
  },
  PURCHASE_ORDER: {
    id: "PURCHASE_ORDER",
    label: "documentTypes.PURCHASE_ORDER",
    backendDocType: "purchase_order",
    layoutIds: ["LAY-PUR"],
    sections: [
      "header",
      "orderBy",
      "vendor",
      "delivery",
      "lines",
      "commercialTerms",
      "quality",
      "approval",
      "totals",
      "footer",
    ],
    fieldVisibilityRules: {
      optional: [
        "vendor_quote_ref",
        "indent_no",
        "required_by_date",
        "test_certificate_required",
      ],
      readOnly: ["received_qty", "pending_qty"],
    },
    zodSchema: purchaseBillFormSchema.safeExtend({
      doc_type: z.literal("purchase_order"),
    }),
    accounting: commitment,
    seriesPrefix: "PO",
    statuses: [
      "draft",
      "approved",
      "sent",
      "partially_received",
      "closed",
      "cancelled",
    ],
    allowedConversions: ["PURCHASE_BILL"],
  },
} as const satisfies { [T in DocType]: Config<T> };

export const layoutDocTypes = Object.fromEntries(
  Object.values(docTypeConfig).flatMap((config) =>
    config.layoutIds.map((id) => [id, config.backendDocType] as const),
  ),
) as Record<LayoutId, BackendDocType>;

const layoutTypes = Object.fromEntries(
  Object.values(docTypeConfig).flatMap((config) =>
    config.layoutIds.map((id) => [id, config.id] as const),
  ),
) as Record<LayoutId, DocType>;

/** Compatibility lookup only. A print override is not proof of the stored document type. */
export function docTypeByLayout(
  id: string | null | undefined,
): DocType | undefined {
  if (!id) return undefined;
  const layout = Object.prototype.hasOwnProperty.call(legacyLayoutIds, id)
    ? legacyLayoutIds[id as InvoiceDesignTemplate]
    : id;
  return Object.prototype.hasOwnProperty.call(layoutTypes, layout)
    ? layoutTypes[layout as LayoutId]
    : undefined;
}
