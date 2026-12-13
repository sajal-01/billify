import { lazy, type ComponentType } from "react";
import type { InvoiceDesignTemplate } from "../pdf/template-model";
import type { TemplateLayoutProps } from "./templates/TemplateSharedParts";
import type { SalesInvoiceDto } from "@/types/generated/bindings";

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
} as const satisfies Record<InvoiceDesignTemplate, string>;
export type PrintLayoutId = (typeof legacyLayoutIds)[InvoiceDesignTemplate];
export type PrintPaper = "A4" | "A5" | "THERMAL80";
type LayoutProps = Readonly<
  TemplateLayoutProps & { rawSalesInvoice?: SalesInvoiceDto }
>;

function layout<D extends InvoiceDesignTemplate>(
  design: D,
  load: () => Promise<{ default: ComponentType<LayoutProps> }>,
  raw = false,
  supportedPaper: readonly PrintPaper[] = ["A4", "A5", "THERMAL80"],
) {
  return {
    design,
    Component: lazy(load),
    supportedPaper,
    requiredData: raw
      ? (["doc", "business", "rawSalesInvoice"] as const)
      : (["doc", "business"] as const),
  };
}
export const printLayoutRegistry = {
  "LAY-TGB": layout(
    "tax_gst_bill",
    () => import("./templates/TaxGstBillTemplate"),
  ),
  "LAY-TIF": layout(
    "tax_invoice_format",
    () => import("./templates/TaxInvoiceFormatTemplate"),
  ),
  "LAY-CLS": layout(
    "classic",
    () => import("./templates/ClassicInvoicePreview"),
    true,
  ),
  "LAY-MBL": layout(
    "modern_blue",
    () => import("./templates/ModernBlueInvoicePreview"),
    true,
  ),
  "LAY-CWI": layout(
    "construction_work",
    () => import("./templates/ConstructionWorkTemplate"),
  ),
  "LAY-PRF": layout(
    "proforma_invoice",
    () => import("./templates/ProformaInvoiceTemplate"),
  ),
  "LAY-QTN": layout("quotation", () => import("./templates/QuotationTemplate")),
  "LAY-DLC": layout(
    "delivery_challan",
    () => import("./templates/DeliveryChallanTemplate"),
  ),
  "LAY-PUR": layout(
    "purchase_order",
    () => import("./templates/PurchaseOrderTemplate"),
    false,
    ["A4", "A5"],
  ),
} satisfies Record<PrintLayoutId, ReturnType<typeof layout>>;
