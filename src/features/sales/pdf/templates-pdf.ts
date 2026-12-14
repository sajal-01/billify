// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type {
  Content,
  TableCell,
  TDocumentDefinitions,
} from "pdfmake/interfaces";
import { pickReadableTextColor } from "@/components/common/ColorWheelPicker";
import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate, richPdfText } from "./indic-text";
import {
  formatStateWithCode,
  resolveSafeLogoDataUrl,
  sumQuantitiesExact,
  type PdfCopyLabel,
} from "./invoice-doc-def";
import {
  computeEarlyPayExact,
  emptyTemplateMeta,
  formatChallanPurpose,
  formatConsigneeType,
  formatDeliveryBasis,
  formatDeliveryTermsSummary,
  formatDocumentNumberWithRevision,
  formatGstBasis,
  formatPaymentTermsSummary,
  formatPrintDateTime,
  formatProformaPurpose,
  isDocumentExpired,
  isPositiveDecimalString,
  resolvePayNowAmount,
  tintHexForPdf,
  type InvoiceDesignTemplate,
  type PrintableCommercialDetails,
  type PrintableDocumentModel,
  type PrintableTemplateMeta,
} from "./template-model";
import type { BusinessProfileDto } from "@/types/generated/bindings";

export interface BuildCustomTemplatePdfParams {
  doc: PrintableDocumentModel;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  design: InvoiceDesignTemplate;
  isA5: boolean;
  copyLabel: PdfCopyLabel;
  accentColor: string;
  docTitle: string;
  logoDataUrl: string | null;
  signatureDataUrl: string | null;
  upiQrSvg: string | null;
  meta?: PrintableTemplateMeta;
}

function pdfNum(raw: string): string {
  return formatINR(raw).replace(/^₹\s*/, "");
}

function parseMoneyPaise(raw: string): bigint {
  const value = raw.trim();
  if (!/^\d+(\.\d{1,2})?$/.test(value)) return 0n;
  const [whole = "0", frac = ""] = value.split(".");
  return BigInt(whole) * 100n + BigInt(frac.padEnd(2, "0").slice(0, 2));
}

function watermarkForDoc(
  status: string,
): TDocumentDefinitions["watermark"] | undefined {
  if (status === "cancelled") {
    return { text: "CANCELLED", color: "#DC2626", opacity: 0.16, bold: true };
  }
  if (status === "draft") {
    return { text: "DRAFT", color: "#64748B", opacity: 0.14, bold: true };
  }
  return undefined;
}

function challanCopyBadgeFor(copyLabel: PdfCopyLabel): string {
  if (copyLabel === "duplicate") return "DUPLICATE FOR TRANSPORTER";
  if (copyLabel === "triplicate") return "TRIPLICATE FOR CONSIGNOR";
  return "ORIGINAL FOR CONSIGNEE";
}

function commercialDetailRows(
  commercial: PrintableCommercialDetails | null,
): Array<[string, string]> {
  if (!commercial) return [];
  const rows: Array<[string, string]> = [];
  const push = (label: string, value: string | null | undefined) => {
    const trimmed = value?.trim();
    if (trimmed) rows.push([label, trimmed]);
  };
  push("Delivery location", commercial.delivery_location);
  push(
    "Expected delivery",
    commercial.expected_delivery_date
      ? formatPrintDateTime(commercial.expected_delivery_date)
      : null,
  );
  push(
    "Vendor quote ref",
    [
      commercial.vendor_quote_ref,
      commercial.vendor_quote_date
        ? formatPrintDateTime(commercial.vendor_quote_date)
        : null,
    ]
      .filter(Boolean)
      .join(" · "),
  );
  push("Indent no.", commercial.indent_no);
  push("Cost centre / project", commercial.cost_centre);
  push("Payment terms", formatPaymentTermsSummary(commercial));
  push("Delivery terms", formatDeliveryTermsSummary(commercial));
  push("Quality requirements", commercial.quality_requirements);
  if (commercial.test_certificate_required) {
    rows.push(["Test certificate", "Required with delivery"]);
  }
  push(
    "Approved by",
    [
      commercial.approved_by,
      commercial.approved_on
        ? formatPrintDateTime(commercial.approved_on)
        : null,
    ]
      .filter(Boolean)
      .join(" · "),
  );
  return rows;
}

function sigBlock(
  issuerName: string,
  sigDataUrl: string | null,
  label: string,
  fontSize: number,
  showForCompany = true,
): Content[] {
  const safeSig = resolveSafeLogoDataUrl(sigDataUrl);
  const items: Content[] = [];
  if (showForCompany) {
    items.push({
      text: richPdfText(`For ${issuerName}`),
      bold: true,
      fontSize,
      alignment: "center",
      margin: [0, 0, 0, 4],
    });
  }
  if (safeSig) {
    items.push({
      image: safeSig,
      fit: [100, 38],
      alignment: "center",
      margin: [0, 2, 0, 4],
    });
  } else {
    items.push({ text: "", margin: [0, 24, 0, 0] });
  }
  items.push({
    text: label,
    fontSize: Math.max(6.5, fontSize - 0.5),
    color: "#475569",
    alignment: "center",
  });
  return items;
}

function buildTaxGstBillPdf(
  params: BuildCustomTemplatePdfParams,
): TDocumentDefinitions {
  const {
    doc,
    business,
    stateNames,
    isA5,
    accentColor,
    docTitle,
    logoDataUrl,
    signatureDataUrl,
  } = params;
  const meta = params.meta ?? emptyTemplateMeta();
  const safeLogo = resolveSafeLogoDataUrl(logoDataUrl);
  const posText = formatStateWithCode(doc.placeOfSupplyStateCode, stateNames);
  const softBg = tintHexForPdf(accentColor, 0.93);
  const borderCol = accentColor;
  const fs = isA5 ? 7 : 8;
  const avgGst =
    doc.lines.length > 0 ? doc.lines[0]?.gst_rate_bps ?? 0 : 0;
  const halfRate = doc.isInterState
    ? formatBpsRate(avgGst)
    : formatBpsRate(Math.floor(avgGst / 2));
  const billOfSupply = doc.documentKind !== "tax_invoice";

  const itemBody: TableCell[][] = [
    [
      { text: "Description of Service / Goods", bold: true, fillColor: softBg },
      { text: "HSN CODE", bold: true, alignment: "center", fillColor: softBg },
      { text: "QTY", bold: true, alignment: "center", fillColor: softBg },
      { text: "Units", bold: true, alignment: "center", fillColor: softBg },
      { text: "RATE", bold: true, alignment: "center", fillColor: softBg },
      { text: "Amount", bold: true, alignment: "right", fillColor: softBg },
    ],
    ...doc.lines.map((l) => {
      const note = meta.line_notes[l.id];
      const text: Content[] = [
        { text: richPdfText(l.name), bold: true },
      ];
      if (note) {
        text.push({ text: `\n${note}`, fontSize: fs - 1, color: "#475569" });
      }
      return [
        { stack: text },
        { text: l.hsn_sac || "—", alignment: "center" },
        { text: formatQuantity(l.quantity), alignment: "center" },
        { text: l.unit_code, alignment: "center" },
        { text: pdfNum(l.unit_price), alignment: "center" },
        { text: pdfNum(l.gross), alignment: "right" },
      ] as TableCell[];
    }),
    [
      { text: "Total", bold: true },
      "",
      "",
      "",
      "",
      { text: pdfNum(doc.totalGross), bold: true, alignment: "right" },
    ],
  ];

  if (doc.totalDiscount !== "0.00") {
    itemBody.push([
      "Less Discount",
      "",
      "",
      "",
      "",
      { text: pdfNum(doc.totalDiscount), alignment: "right" },
    ]);
  }
  itemBody.push([
    { text: "Taxable Value", bold: true },
    "",
    "",
    "",
    "",
    { text: pdfNum(doc.totalTaxable), bold: true, alignment: "right" },
  ]);

  if (billOfSupply) {
    itemBody.push([
      { text: "Tax not applicable — Bill of Supply", bold: true },
      "",
      "",
      "",
      "",
      { text: "0.00", alignment: "right" },
    ]);
  } else if (doc.isInterState) {
    itemBody.push([
      { text: `ADD IGST ${halfRate}`, bold: true },
      "",
      "",
      "",
      { text: halfRate, alignment: "center" },
      { text: pdfNum(doc.totalIgst), alignment: "right" },
    ]);
  } else {
    itemBody.push([
      { text: `ADD CGST ${halfRate}`, bold: true },
      "",
      "",
      "",
      { text: halfRate, alignment: "center" },
      { text: pdfNum(doc.totalCgst), alignment: "right" },
    ]);
    itemBody.push([
      { text: `ADD SGST ${halfRate}`, bold: true },
      "",
      "",
      "",
      { text: halfRate, alignment: "center" },
      { text: pdfNum(doc.totalSgst), alignment: "right" },
    ]);
  }
  if (!billOfSupply && doc.totalCess !== "0.00") {
    itemBody.push([
      "ADD CESS",
      "",
      "",
      "",
      "",
      { text: pdfNum(doc.totalCess), alignment: "right" },
    ]);
  }
  itemBody.push([
    { text: "Total", bold: true, fillColor: softBg },
    { text: "", fillColor: softBg },
    { text: "", fillColor: softBg },
    { text: "", fillColor: softBg },
    { text: "", fillColor: softBg },
    { text: pdfNum(doc.grandTotal), bold: true, alignment: "right", fillColor: softBg },
  ]);

  const chequeNote =
    doc.chequeNote ||
    meta.cheque_favor_note ||
    `Please make cheques in favor of "${doc.issuerName}"`;
  const terms = meta.terms_text || business.invoice_terms || "";
  const declaration = doc.declarationText || meta.declaration_text;
  const jurisdiction = doc.jurisdictionText || "";

  const content: Content[] = [
    {
      table: {
        widths: safeLogo ? [55, "*", 55] : ["*"],
        body: [
          safeLogo
            ? [
                { image: safeLogo, fit: [48, 24] },
                {
                  text: docTitle.toUpperCase(),
                  bold: true,
                  color: accentColor,
                  alignment: "center",
                  fontSize: fs + 2,
                  margin: [0, 4, 0, 4],
                },
                "",
              ]
            : [
                {
                  text: docTitle.toUpperCase(),
                  bold: true,
                  color: accentColor,
                  alignment: "center",
                  fontSize: fs + 2,
                  margin: [0, 3, 0, 3],
                },
              ],
        ],
      },
      layout: {
        hLineWidth: () => 1,
        vLineWidth: () => 1,
        hLineColor: () => borderCol,
        vLineColor: () => borderCol,
      },
    },
    {
      table: {
        widths: ["*"],
        body: [
          [
            {
              stack: [
                {
                  text: richPdfText(doc.issuerName),
                  bold: true,
                  fontSize: isA5 ? 14 : 17,
                  alignment: "center",
                },
                {
                  text: richPdfText(
                    [
                      doc.issuerAddress,
                      doc.issuerPhone ? `CONTACT:- ${doc.issuerPhone}` : null,
                    ]
                      .filter(Boolean)
                      .join(", "),
                  ),
                  fontSize: fs - 0.5,
                  alignment: "center",
                  margin: [0, 2, 0, 2],
                },
                {
                  text: `GST No ${doc.issuerGstin ?? "Unregistered"}`,
                  bold: true,
                  fontSize: fs,
                  alignment: "center",
                },
              ],
              margin: [4, 6, 4, 6],
            },
          ],
        ],
      },
      layout: {
        hLineWidth: (i: number) => (i === 0 ? 0 : 1),
        vLineWidth: () => 1,
        hLineColor: () => borderCol,
        vLineColor: () => borderCol,
      },
    },
    {
      table: {
        widths: ["40%", "34%", "13%", "13%"],
        body: [
          [
            {
              stack: [
                { text: "Bill to", fontSize: fs - 1, color: "#475569" },
                { text: richPdfText(doc.buyerName), bold: true, margin: [0, 2, 0, 2] },
                { text: richPdfText(doc.buyerBillingAddress || "—"), fontSize: fs - 0.5 },
                {
                  text: `GST Tin No:- ${doc.buyerGstin ?? "Unregistered"}`,
                  bold: true,
                  fontSize: fs - 0.5,
                  margin: [0, 4, 0, 0],
                },
              ],
              margin: [3, 3, 3, 3],
            },
            {
              stack: [
                { text: "Place of Supply", fontSize: fs - 1, color: "#475569" },
                { text: richPdfText(doc.buyerName), bold: true, margin: [0, 2, 0, 1] },
                {
                  text: richPdfText(
                    doc.buyerShippingAddress || doc.buyerBillingAddress || posText,
                  ),
                  fontSize: fs - 0.5,
                },
                { text: `State: ${posText}`, fontSize: fs - 1, color: "#475569", margin: [0, 2, 0, 0] },
              ],
              margin: [3, 3, 3, 3],
            },
            {
              stack: [
                { text: "INVOICE No", bold: true, alignment: "center", fontSize: fs - 1 },
                {
                  text: doc.docNumber ?? "DRAFT",
                  bold: true,
                  alignment: "center",
                  margin: [0, 8, 0, 0],
                },
              ],
            },
            {
              stack: [
                { text: "Dated", bold: true, alignment: "center", fontSize: fs - 1 },
                {
                  text: formatDate(doc.docDate),
                  bold: true,
                  alignment: "center",
                  margin: [0, 8, 0, 0],
                },
              ],
            },
          ],
        ],
      },
      layout: {
        hLineWidth: (i: number) => (i === 0 ? 0 : 1),
        vLineWidth: () => 1,
        hLineColor: () => borderCol,
        vLineColor: () => borderCol,
      },
    },
    {
      table: {
        headerRows: 1,
        widths: ["*", 64, 34, 42, 52, 68],
        body: itemBody,
      },
      layout: {
        hLineWidth: (i: number, node: { table: { body: unknown[] } }) =>
          i === 0 ? 0 : i === 1 || i === node.table.body.length ? 1 : 0.6,
        vLineWidth: () => 1,
        hLineColor: () => borderCol,
        vLineColor: () => borderCol,
        paddingTop: () => 3,
        paddingBottom: () => 3,
      },
    },
    {
      table: {
        widths: ["68%", "32%"],
        body: [
          [
            {
              stack: [
                { text: "Amount Chargeable (in words)", fontSize: fs - 1, color: "#475569" },
                { text: richPdfText(doc.amountInWords), bold: true, margin: [0, 1, 0, 3] as [number, number, number, number] },
                ...(doc.issuerPan
                  ? [{ text: `Company's PAN : ${doc.issuerPan}`, bold: true, fontSize: fs - 0.5 }]
                  : []),
                { text: `Note- ${chequeNote}`, bold: true, fontSize: fs - 0.5, margin: [0, 6, 0, 0] as [number, number, number, number] },
                ...(terms
                  ? [{ text: richPdfText(terms), fontSize: fs - 1, color: "#475569", margin: [0, 3, 0, 0] as [number, number, number, number] }]
                  : []),
                ...(jurisdiction
                  ? [{ text: richPdfText(jurisdiction), fontSize: fs - 1, color: "#475569", margin: [0, 3, 0, 0] as [number, number, number, number] }]
                  : []),
                ...(declaration
                  ? [{ text: richPdfText(declaration), fontSize: fs - 1, color: "#475569", margin: [0, 3, 0, 0] as [number, number, number, number] }]
                  : []),
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: sigBlock(
                doc.issuerName,
                signatureDataUrl,
                "Authorized Signatory",
                fs,
              ),
              margin: [4, 4, 4, 4],
            },
          ],
        ],
      },
      layout: {
        hLineWidth: (i: number) => (i === 0 ? 0 : 1),
        vLineWidth: (i: number) => (i === 1 ? 0 : 1),
        hLineColor: () => borderCol,
        vLineColor: () => borderCol,
      },
    },
  ];

  return {
    pageSize: isA5 ? "A5" : "A4",
    pageMargins: isA5 ? [18, 18, 18, 22] : [26, 26, 26, 28],
    defaultStyle: { font: "NotoSans", fontSize: fs, color: "#0F172A" },
    watermark: watermarkForDoc(doc.status),
    footer: (currentPage: number, pageCount: number) => ({
      margin: [26, 4, 26, 0] as [number, number, number, number],
      columns: [
        {
          text:
            currentPage > 1
              ? `Continued from previous page · ${doc.docNumber ?? "DRAFT"}`
              : `${doc.docNumber ?? "DRAFT"}`,
          fontSize: fs - 1,
          color: "#475569",
        },
        {
          text: `Total ${formatINR(doc.grandTotal)} · Page ${currentPage} of ${pageCount}`,
          alignment: "right",
          fontSize: fs - 1,
          color: "#475569",
        },
      ],
    }),
    content,
  };
}

function buildTaxInvoiceFormatPdf(
  params: BuildCustomTemplatePdfParams,
): TDocumentDefinitions {
  const {
    doc,
    business,
    stateNames,
    isA5,
    accentColor,
    docTitle,
    logoDataUrl,
    signatureDataUrl,
  } = params;
  const meta = params.meta ?? emptyTemplateMeta();
  const safeLogo = resolveSafeLogoDataUrl(logoDataUrl);
  const posText = formatStateWithCode(doc.placeOfSupplyStateCode, stateNames);
  const totalQty = sumQuantitiesExact(doc.lines.map((l) => l.quantity));
  const avgRate =
    doc.lines.length > 0 ? formatBpsRate(doc.lines[0]?.gst_rate_bps ?? 0) : "0%";
  const headerBg = tintHexForPdf(accentColor, 0.85);
  const textOnAccent = pickReadableTextColor(accentColor);
  const fs = isA5 ? 6.8 : 7.8;

  const dispatchRows: TableCell[][] = [
    [
      { text: `Invoice No:\n${doc.docNumber ?? "DRAFT"}`, bold: true },
      { text: `Date:\n${formatDate(doc.docDate)}`, bold: true },
    ],
    [
      { text: `Due Date:\n${doc.dueDate ? formatDate(doc.dueDate) : "—"}` },
      { text: `Destination:\n${meta.destination || "—"}` },
    ],
    [
      { text: `Suppliers Ref:\n${meta.supplier_ref || "—"}` },
      { text: `Order No:\n${meta.order_no || "—"}` },
    ],
    [
      { text: `Reference No:\n${meta.reference_no || "—"}` },
      { text: `Vehicle No:\n${meta.vehicle_no || "—"}` },
    ],
    [
      { text: `E-way Bill No:\n${meta.eway_bill_no || "—"}` },
      { text: `Driver M.No:\n${meta.driver_mobile || "—"}` },
    ],
    [
      { text: `Transporter Name:\n${meta.transporter_name || "—"}` },
      { text: `Mode of payment:\n${meta.payment_mode || "—"}` },
    ],
  ];

  const itemsTableBody: TableCell[][] = [
    [
      { text: "SL NO", bold: true, alignment: "center", fillColor: headerBg },
      { text: "ITEM / DESCRIPTION", bold: true, fillColor: headerBg },
      { text: "HSN", bold: true, alignment: "center", fillColor: headerBg },
      { text: "QUANTITY", bold: true, alignment: "center", fillColor: headerBg },
      { text: "UNIT", bold: true, alignment: "center", fillColor: headerBg },
      { text: "PRICE/UNIT", bold: true, alignment: "right", fillColor: headerBg },
      { text: "AMOUNT", bold: true, alignment: "right", fillColor: headerBg },
    ],
    ...doc.lines.map((l, idx) => {
      const fill = idx % 2 === 1 ? headerBg : "#FFFFFF";
      return [
        { text: String(l.line_no), alignment: "center", fillColor: fill },
        { text: richPdfText(l.name), fillColor: fill },
        { text: l.hsn_sac || "—", alignment: "center", fillColor: fill },
        { text: formatQuantity(l.quantity), alignment: "center", fillColor: fill },
        { text: l.unit_code, alignment: "center", fillColor: fill },
        { text: formatINR(l.unit_price), alignment: "right", fillColor: fill },
        { text: formatINR(l.taxable_value), alignment: "right", bold: true, fillColor: fill },
      ] as TableCell[];
    }),
    [
      "",
      "",
      { text: "TOTAL QTY", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: totalQty, bold: true, alignment: "center", fillColor: headerBg },
      "",
      { text: "Sub Total", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: formatINR(doc.totalTaxable), bold: true, alignment: "right", fillColor: headerBg },
    ],
  ];

  const content: Content[] = [
    {
      table: {
        widths: ["76%", "24%"],
        body: [
          [
            {
              text: docTitle,
              bold: true,
              fontSize: isA5 ? 16 : 20,
              color: accentColor,
              alignment: "center",
              fillColor: headerBg,
              margin: [4, 10, 4, 10],
            },
            safeLogo
              ? { image: safeLogo, fit: [80, 42], alignment: "center", fillColor: headerBg }
              : {
                  text: "",
                  fillColor: headerBg,
                },
          ],
        ],
      },
    },
    {
      table: {
        widths: ["44%", "56%"],
        body: [
          [
            {
              stack: [
                { text: richPdfText(doc.issuerName), bold: true, fontSize: fs + 1 },
                { text: richPdfText(doc.issuerAddress || "—"), margin: [0, 2, 0, 2] },
                { text: `POS: ${posText}` },
                { text: `GSTIN NO: ${doc.issuerGstin ?? "—"}`, bold: true },
                { text: `EMAIL ADDRESS: ${doc.issuerEmail ?? "—"}` },
                { text: `PHONE NO: ${doc.issuerPhone ?? "—"}` },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              table: { widths: ["50%", "50%"], body: dispatchRows },
              layout: "grid",
            },
          ],
          [
            {
              stack: [
                { text: "BUYER DETAILS", bold: true, fontSize: fs - 0.5 },
                { text: richPdfText(doc.buyerName), bold: true, margin: [0, 2, 0, 1] },
                { text: richPdfText(doc.buyerBillingAddress || "—") },
                { text: `GSTIN NO: ${doc.buyerGstin ?? "Unregistered"}`, bold: true },
                { text: `EMAIL ADDRESS: ${meta.buyer_email || "—"}` },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                {
                  text: "TERMS AND CONDITIONS:",
                  bold: true,
                  fillColor: headerBg,
                  margin: [0, 0, 0, 2],
                },
                {
                  text: richPdfText(meta.terms_text || business.invoice_terms || "Standard terms apply."),
                },
                {
                  text: `PHONE NO: ${meta.buyer_phone || "—"}`,
                  bold: true,
                  margin: [0, 6, 0, 0],
                },
              ],
              margin: [4, 4, 4, 4],
            },
          ],
        ],
      },
    },
    {
      table: {
        headerRows: 1,
        widths: [28, "*", 44, 42, 34, 56, 62],
        body: itemsTableBody,
      },
    },
    {
      table: {
        widths: ["52%", "48%"],
        body: [
          [
            {
              stack: [
                { text: "TAX AMOUNT IN WORDS:", bold: true, fontSize: fs - 1 },
                { text: formatINR(doc.totalTax), margin: [0, 1, 0, 5] },
                { text: "TOTAL AMOUNT IN WORDS:", bold: true, fontSize: fs - 1 },
                { text: richPdfText(doc.amountInWords), bold: true, margin: [0, 1, 0, 6] },
                { text: "DECLARATION:", bold: true, decoration: "underline" },
                { text: richPdfText(meta.declaration_text), fontSize: fs - 0.5 },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                {
                  columns: [
                    { text: `TAX RATE(%)\n\n${avgRate}`, alignment: "center", bold: true, width: "42%" },
                    {
                      width: "58%",
                      stack: [
                        ...(doc.isInterState
                          ? [{ text: `OUTPUT IGST: ${formatINR(doc.totalIgst)}`, alignment: "right" as const }]
                          : [
                              { text: `OUTPUT CGST: ${formatINR(doc.totalCgst)}`, alignment: "right" as const },
                              { text: `OUTPUT SGST: ${formatINR(doc.totalSgst)}`, alignment: "right" as const },
                            ]),
                        { text: `TOTAL AMOUNT: ${formatINR(doc.grandTotal)}`, alignment: "right", bold: true, margin: [0, 4, 0, 0] },
                        { text: `ROUND OFF: ${formatINR(doc.roundOff)}`, alignment: "right" },
                      ],
                    },
                  ],
                  margin: [2, 2, 2, 6],
                },
                {
                  table: {
                    widths: ["45%", "55%"],
                    body: [
                      [
                        { text: "TOTAL", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
                        { text: formatINR(doc.grandTotal), bold: true, alignment: "right", fillColor: headerBg },
                      ],
                    ],
                  },
                },
                ...(signatureDataUrl
                  ? [{ stack: sigBlock(doc.issuerName, signatureDataUrl, "Authorized Signatory", fs), margin: [0, 6, 0, 0] as [number, number, number, number] }]
                  : []),
              ],
              margin: [4, 4, 4, 4],
            },
          ],
        ],
      },
    },
    {
      text: business.invoice_footer || "This is a Computer Generated Invoice",
      alignment: "center",
      fontSize: fs - 0.8,
      color: "#475569",
      margin: [0, 6, 0, 0],
    },
  ];

  return {
    pageSize: isA5 ? "A5" : "A4",
    pageMargins: isA5 ? [16, 16, 16, 20] : [24, 24, 24, 26],
    defaultStyle: { font: "NotoSans", fontSize: fs, color: "#0F172A" },
    watermark: watermarkForDoc(doc.status),
    content,
  };
}

function buildModernStyledPdf(
  params: BuildCustomTemplatePdfParams,
): TDocumentDefinitions {
  const {
    doc,
    business,
    stateNames,
    design,
    isA5,
    accentColor,
    docTitle,
    logoDataUrl,
    signatureDataUrl,
    upiQrSvg,
    copyLabel,
  } = params;
  const meta = params.meta ?? emptyTemplateMeta();
  const safeLogo = resolveSafeLogoDataUrl(logoDataUrl);
  const softBg = tintHexForPdf(accentColor, 0.93);
  const textOnAccent = pickReadableTextColor(accentColor);
  const posText = formatStateWithCode(doc.placeOfSupplyStateCode, stateNames);
  const fs = isA5 ? 7 : 8.2;

  const isPo = design === "purchase_order";
  const isWork = design === "construction_work";
  const isChallan = design === "delivery_challan";
  const isQuote = design === "quotation";
  const isProforma = design === "proforma_invoice";

  const commercial = doc.commercial ?? null;
  const revision = doc.revision ?? commercial?.revision ?? 0;
  const expired = isDocumentExpired(doc);
  const payNowAmount = isProforma ? resolvePayNowAmount(doc) : null;
  const validUntil = commercial?.valid_until || doc.dueDate;
  const challanExpectedReturn =
    commercial?.expected_return_date || doc.dueDate;
  const challanCopyBadge = isChallan ? challanCopyBadgeFor(copyLabel) : "";
  const displayDocNumber = isQuote
    ? formatDocumentNumberWithRevision(doc.docNumber, revision)
    : doc.docNumber ?? "DRAFT";

  const numLabel = isPo
    ? "Purchase Order No#"
    : isChallan
      ? "Delivery #"
      : isQuote
        ? "Quotation#"
        : "Invoice#";
  const dateLabel = isPo
    ? "Purchase Order Date"
    : isChallan
      ? "Delivery Date"
      : isQuote
        ? "Quotation Date"
        : "Invoice Date";

  const headerStack: Content[] = [
    {
      text: docTitle,
      bold: true,
      fontSize: isA5 ? 16 : 20,
      color: isChallan ? "#0F172A" : accentColor,
      margin: [0, 0, 0, 4],
    },
    ...(isChallan
      ? [
          {
            text: challanCopyBadge,
            bold: true,
            fontSize: fs,
            color: "#334155",
            margin: [0, 0, 0, 4] as [number, number, number, number],
          },
        ]
      : []),
    ...(isWork || isPo
      ? [{ text: richPdfText(doc.issuerAddress || ""), fontSize: fs - 0.5, color: "#475569", margin: [0, 0, 0, 4] as [number, number, number, number] }]
      : []),
    {
      columns: [
        { text: numLabel, width: 95, color: "#64748B" },
        { text: displayDocNumber, bold: true },
      ],
      margin: [0, 1, 0, 1],
    },
    {
      columns: [
        { text: dateLabel, width: 95, color: "#64748B" },
        { text: formatDate(doc.docDate), bold: true },
      ],
      margin: [0, 1, 0, 1],
    },
    ...(isChallan
      ? challanExpectedReturn
        ? [
            {
              columns: [
                { text: "Expected return", width: 95, color: "#64748B" },
                {
                  text: formatPrintDateTime(challanExpectedReturn),
                  bold: true,
                },
              ],
              margin: [0, 1, 0, 1] as [number, number, number, number],
            },
          ]
        : []
      : validUntil
        ? [
            {
              columns: [
                {
                  text: isQuote || isProforma ? "Valid until" : "Due Date",
                  width: 95,
                  color: "#64748B",
                },
                { text: formatPrintDateTime(validUntil), bold: true },
              ],
              margin: [0, 1, 0, 1] as [number, number, number, number],
            },
          ]
        : []),
    ...(isQuote && expired
      ? [
          {
            text: "EXPIRED",
            bold: true,
            color: "#B91C1C",
            fontSize: fs,
            margin: [0, 3, 0, 1] as [number, number, number, number],
          },
        ]
      : []),
    ...(isChallan && meta.eway_bill_no
      ? [
          {
            columns: [
              { text: "E-Way Bill No.", width: 95, color: "#64748B" },
              { text: meta.eway_bill_no, bold: true },
            ],
          },
        ]
      : []),
  ];

  // Commercial detail pairs shared by the proforma, quotation, challan and PO.
  const detailPairs: Array<[string, string]> = [];
  const pushDetail = (label: string, value: string | null | undefined) => {
    const trimmed = value?.trim();
    if (trimmed) detailPairs.push([label, trimmed]);
  };
  if (isProforma) {
    pushDetail("Purpose", formatProformaPurpose(commercial?.purpose));
    if (isPositiveDecimalString(commercial?.advance_requested)) {
      pushDetail("Advance requested", formatINR(commercial!.advance_requested));
    } else if (isPositiveDecimalString(commercial?.advance_requested_percent)) {
      pushDetail(
        "Advance requested",
        `${commercial!.advance_requested_percent.trim()}% of total`,
      );
    }
    if (commercial?.advance_due_date) {
      pushDetail(
        "Advance due",
        formatPrintDateTime(commercial.advance_due_date),
      );
    }
    if (commercial?.early_pay_within_days) {
      pushDetail("EarlyPay window", `${commercial.early_pay_within_days} days`);
    }
  } else if (isQuote) {
    const enquiry = [
      commercial?.enquiry_ref,
      commercial?.enquiry_date
        ? formatPrintDateTime(commercial.enquiry_date)
        : null,
    ]
      .filter(Boolean)
      .join(" · ");
    pushDetail("Enquiry ref", enquiry);
    pushDetail("Kind attention", commercial?.kind_attention);
    pushDetail("Subject", commercial?.subject);
    pushDetail("Project / site", commercial?.project_name);
  } else if (isChallan) {
    pushDetail("Purpose", formatChallanPurpose(commercial?.challan_purpose));
    pushDetail("Consignee type", formatConsigneeType(commercial?.consignee_type));
    pushDetail("Reference doc", commercial?.reference_doc);
    if (commercial?.packages) {
      pushDetail("Packages", String(commercial.packages));
    }
    pushDetail("Gross weight", commercial?.gross_weight);
    pushDetail("Net weight", commercial?.net_weight);
  } else if (isPo) {
    for (const [label, value] of commercialDetailRows(commercial)) {
      pushDetail(label, value);
    }
  }

  const detailTableBody: TableCell[][] = [];
  for (let i = 0; i < detailPairs.length; i += 2) {
    const cells: TableCell[] = [];
    for (let col = 0; col < 2; col += 1) {
      const pair = detailPairs[i + col];
      cells.push(
        pair
          ? {
              text: [
                { text: `${pair[0]}: `, bold: true },
                { text: richPdfText(pair[1]) },
              ],
            }
          : { text: "" },
      );
    }
    detailTableBody.push(cells);
  }
  const detailTable: Content[] =
    detailTableBody.length > 0
      ? [
          {
            table: { widths: ["50%", "50%"], body: detailTableBody },
            layout: "lightHorizontalLines",
            margin: [0, 0, 0, 8],
          },
        ]
      : [];

  // Table headers tailored to template
  let tableHeader: TableCell[];
  let widths: (string | number)[];
  let tableRows: TableCell[][];

  if (isQuote) {
    widths = ["*", 46, 72, 78];
    tableHeader = [
      { text: "Item #/Item description", bold: true, fillColor: accentColor, color: textOnAccent },
      { text: "Qty.", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: "Rate", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
      { text: "Amount", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
    ];
    tableRows = doc.lines.map((l) => [
      {
        stack: [
          {
            text: richPdfText(
              `${l.line_no}. ${l.name} (HSN: ${l.hsn_sac || "—"})`,
            ),
          },
          ...(l.is_optional
            ? [
                {
                  text: "Optional — excluded from totals",
                  italics: true,
                  fontSize: fs - 1,
                  color: "#92400E",
                },
              ]
            : []),
        ],
      },
      { text: formatQuantity(l.quantity), alignment: "center" },
      { text: formatINR(l.unit_price), alignment: "right" },
      { text: formatINR(l.line_total), alignment: "right", bold: true },
    ]);
  } else if (isProforma) {
    widths = doc.isInterState ? ["*", 44, 34, 34, 62, 54, 66] : ["*", 40, 30, 32, 56, 46, 46, 62];
    tableHeader = doc.isInterState
      ? [
          { text: "Item #/description", bold: true, fillColor: accentColor, color: textOnAccent },
          { text: "HSN", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
          { text: "Qty.", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
          { text: "GST", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
          { text: "Taxable", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
          { text: "IGST", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
          { text: "Amount", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
        ]
      : [
          { text: "Item #/description", bold: true, fillColor: accentColor, color: textOnAccent },
          { text: "HSN", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
          { text: "Qty.", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
          { text: "GST", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
          { text: "Taxable", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
          { text: "SGST", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
          { text: "CGST", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
          { text: "Amount", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
        ];
    tableRows = doc.lines.map((l) =>
      doc.isInterState
        ? [
            richPdfText(`${l.line_no}. ${l.name}`),
            { text: l.hsn_sac || "—", alignment: "center" },
            { text: formatQuantity(l.quantity), alignment: "center" },
            { text: formatBpsRate(l.gst_rate_bps), alignment: "center" },
            { text: formatINR(l.taxable_value), alignment: "right" },
            { text: formatINR(l.igst), alignment: "right" },
            { text: formatINR(l.line_total), alignment: "right", bold: true },
          ]
        : [
            richPdfText(`${l.line_no}. ${l.name}`),
            { text: l.hsn_sac || "—", alignment: "center" },
            { text: formatQuantity(l.quantity), alignment: "center" },
            { text: formatBpsRate(l.gst_rate_bps), alignment: "center" },
            { text: formatINR(l.taxable_value), alignment: "right" },
            { text: formatINR(l.sgst), alignment: "right" },
            { text: formatINR(l.cgst), alignment: "right" },
            { text: formatINR(l.line_total), alignment: "right", bold: true },
          ],
    );
  } else if (isChallan) {
    widths = [24, "*", 64, 72, 76];
    tableHeader = [
      { text: "#", bold: true, fillColor: accentColor, color: textOnAccent },
      { text: "Product Name & Details", bold: true, fillColor: accentColor, color: textOnAccent },
      { text: "Quantity", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: "Price per Unit", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
      { text: "Total Amount", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
    ];
    tableRows = doc.lines.map((l) => {
      const details = [
        `HSN: ${l.hsn_sac || "—"}`,
        l.batch_no ? `Batch: ${l.batch_no}` : null,
        l.serial_no ? `Serial: ${l.serial_no}` : null,
        l.expiry_date
          ? `Expiry: ${formatPrintDateTime(l.expiry_date)}`
          : null,
        l.condition_note ? `Condition: ${l.condition_note}` : null,
        l.is_optional ? "Optional" : null,
      ].filter((entry): entry is string => Boolean(entry));
      return [
        String(l.line_no),
        {
          stack: [
            { text: richPdfText(l.name), bold: true },
            {
              text: details.join(" · "),
              fontSize: fs - 1,
              color: "#475569",
            },
          ],
        },
        { text: `${formatQuantity(l.quantity)} ${l.unit_code}`, alignment: "center" },
        { text: formatINR(l.unit_price), alignment: "right" },
        { text: formatINR(l.line_total), alignment: "right", bold: true },
      ] as TableCell[];
    });
  } else if (isWork) {
    const construction = doc.construction;
    const detailByLine = new Map(
      (construction?.lines ?? []).map((detail) => [detail.line_no, detail]),
    );
    widths = ["*", 52, 44, 44, 44, 44, 58, 68];
    tableHeader = [
      { text: "#", bold: true, fillColor: accentColor, color: textOnAccent },
      { text: "Item / BOQ", bold: true, fillColor: accentColor, color: textOnAccent },
      { text: "Contract", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: "Previous", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: "This bill", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: "Cumulative", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
      { text: "Rate", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
      { text: "Amount", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
    ];
    const groupLabelRow = (label: string): TableCell[] => [
      {
        text: label,
        colSpan: 8,
        bold: true,
        color: accentColor,
        fillColor: softBg,
      },
      {},
      {},
      {},
      {},
      {},
      {},
      {},
    ];
    const lineRow = (line: (typeof doc.lines)[number]): TableCell[] => {
      const detail = detailByLine.get(line.line_no);
      return [
        String(line.line_no).padStart(2, "0"),
        richPdfText(
          `${line.name}${detail?.boq_item_no ? ` (BOQ ${detail.boq_item_no})` : ""}`,
        ),
        { text: detail?.contract_qty ? formatQuantity(detail.contract_qty) : "—", alignment: "center" },
        { text: detail?.previous_qty ? formatQuantity(detail.previous_qty) : "—", alignment: "center" },
        {
          text: formatQuantity(detail?.this_bill_qty ?? line.quantity),
          alignment: "center",
        },
        { text: detail?.cumulative_qty ? formatQuantity(detail.cumulative_qty) : "—", alignment: "center" },
        { text: formatINR(line.unit_price), alignment: "right" },
        { text: formatINR(line.line_total), alignment: "right", bold: true },
      ];
    };
    const sumLineTotals = (rows: Array<(typeof doc.lines)[number]>) => {
      const total = rows.reduce((acc, line) => acc + parseMoneyPaise(line.line_total), 0n);
      return `${total / 100n}.${(total % 100n).toString().padStart(2, "0")}`;
    };
    const body: TableCell[][] = [];
    const grouped = new Set<string>();
    for (const group of construction?.groups ?? []) {
      const groupLines = doc.lines.filter(
        (line) => detailByLine.get(line.line_no)?.group_id === group.id,
      );
      if (groupLines.length === 0) continue;
      grouped.add(group.id);
      body.push(groupLabelRow(group.label));
      for (const line of groupLines) body.push(lineRow(line));
      body.push([
        {
          text: `${group.label} subtotal`,
          colSpan: 7,
          alignment: "right",
          bold: true,
        },
        {},
        {},
        {},
        {},
        {},
        {},
        {
          text: formatINR(sumLineTotals(groupLines)),
          alignment: "right",
          bold: true,
        },
      ]);
    }
    const ungrouped = doc.lines.filter((line) => {
      const groupId = detailByLine.get(line.line_no)?.group_id;
      return !groupId || !grouped.has(groupId);
    });
    if (ungrouped.length > 0) {
      body.push(groupLabelRow("Ungrouped"));
      for (const line of ungrouped) body.push(lineRow(line));
    }
    tableRows = body;
  } else {
    // purchase_order
    const poTracking = new Map(
      (commercial?.po_lines ?? []).map((line) => [line.line_no, line]),
    );
    const hasTracking = poTracking.size > 0;
    if (hasTracking) {
      widths = [20, "*", 34, 44, 38, 40, 40, 40, 54];
      tableHeader = [
        { text: "#", bold: true, fillColor: accentColor, color: textOnAccent },
        { text: "Item / vendor code", bold: true, fillColor: accentColor, color: textOnAccent },
        { text: "GST %", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "Rate", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
        { text: "Qty", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "Ordered", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "Received", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "Pending", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "AMOUNT", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
      ];
      tableRows = doc.lines.map((l) => {
        const tracking = poTracking.get(l.line_no);
        const detail = [
          l.hsn_sac ? `HSN ${l.hsn_sac}` : null,
          tracking?.vendor_part_code
            ? `Vendor code ${tracking.vendor_part_code}`
            : null,
          tracking?.required_by_date
            ? `Required by ${formatPrintDateTime(tracking.required_by_date)}`
            : null,
        ].filter((entry): entry is string => Boolean(entry));
        return [
          String(l.line_no).padStart(2, "0"),
          {
            stack: [
              { text: richPdfText(l.name), bold: true },
              ...(detail.length > 0
                ? [
                    {
                      text: detail.join(" · "),
                      fontSize: fs - 1,
                      color: "#475569",
                    },
                  ]
                : []),
            ],
          },
          { text: formatBpsRate(l.gst_rate_bps), alignment: "center" },
          { text: formatINR(l.unit_price), alignment: "right" },
          { text: `${formatQuantity(l.quantity)} ${l.unit_code}`, alignment: "center" },
          { text: tracking ? formatQuantity(tracking.ordered_qty) : "—", alignment: "center" },
          { text: tracking ? formatQuantity(tracking.received_qty) : "—", alignment: "center" },
          {
            text: tracking ? formatQuantity(tracking.pending_qty) : "—",
            alignment: "center",
            bold: true,
          },
          { text: formatINR(l.line_total), alignment: "right", bold: true },
        ] as TableCell[];
      });
    } else {
      widths = [26, "*", 42, 66, 48, 76];
      tableHeader = [
        { text: "#", bold: true, fillColor: accentColor, color: textOnAccent },
        { text: "Item Name & Description", bold: true, fillColor: accentColor, color: textOnAccent },
        { text: "GST %", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "Rate", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
        { text: "Qty", bold: true, alignment: "center", fillColor: accentColor, color: textOnAccent },
        { text: "AMOUNT", bold: true, alignment: "right", fillColor: accentColor, color: textOnAccent },
      ];
      tableRows = doc.lines.map((l) => [
        String(l.line_no).padStart(2, "0"),
        richPdfText(`${l.name}${l.hsn_sac ? ` (HSN ${l.hsn_sac})` : ""}`),
        { text: formatBpsRate(l.gst_rate_bps), alignment: "center" },
        { text: formatINR(l.unit_price), alignment: "right" },
        { text: `${formatQuantity(l.quantity)} ${l.unit_code}`, alignment: "center" },
        { text: formatINR(l.line_total), alignment: "right", bold: true },
      ]);
    }
  }

  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";
  const earlyPayPct =
    meta.early_pay_discount_pct ||
    (isProforma ? (commercial?.early_pay_discount_percent ?? "") : "");
  const earlyPay = isProforma
    ? computeEarlyPayExact(doc.grandTotal, earlyPayPct)
    : null;

  const leftFooter: Content[] = [];
  if (isWork && doc.construction) {
    const construction = doc.construction;
    leftFooter.push({
      table: {
        widths: ["*", "auto"],
        body: [
          [
            {
              text: "Running bill summary",
              bold: true,
              color: accentColor,
              colSpan: 2,
              fillColor: softBg,
            },
            {},
          ],
          [
            {
              text: `${construction.project_name} · WO ${construction.work_order_no}${construction.ra_no ? ` · RA Bill No. ${construction.ra_no}` : ""}`,
            },
            { text: construction.bill_type.replace(/_/g, " "), alignment: "right" },
          ],
          ["Contract value", { text: formatINR(construction.contract_value), alignment: "right" }],
          [
            "Approved variations",
            { text: formatINR(construction.approved_variations), alignment: "right" },
          ],
          ["Billed to date", { text: formatINR(construction.billed_to_date), alignment: "right" }],
          ["This bill", { text: formatINR(doc.grandTotal), alignment: "right" }],
          ["Balance to bill", { text: formatINR(construction.balance_to_bill), alignment: "right" }],
        ],
      },
      layout: "lightHorizontalLines",
      margin: [0, 0, 0, 6],
    });
    leftFooter.push({
      table: {
        widths: ["*", "auto"],
        body: [
          [
            {
              text: "Deductions (after tax)",
              bold: true,
              color: accentColor,
              colSpan: 2,
              fillColor: softBg,
            },
            {},
          ],
          [
            `Retention (${construction.deductions.retention_percent}%)`,
            { text: formatINR(construction.deductions.retention_amount), alignment: "right" },
          ],
          [
            "Advance recovery",
            { text: formatINR(construction.deductions.advance_recovery_amount), alignment: "right" },
          ],
          [
            "Other deduction",
            { text: formatINR(construction.deductions.other_deduction_amount), alignment: "right" },
          ],
          [
            `Labour cess (${construction.deductions.labour_cess_percent}%)`,
            { text: formatINR(construction.deductions.labour_cess_amount), alignment: "right" },
          ],
          [
            { text: "Total deductions", bold: true },
            {
              text: formatINR(construction.deductions.total_deductions),
              bold: true,
              alignment: "right",
            },
          ],
          [
            { text: "Net payable", bold: true, fontSize: fs + 1 },
            {
              text: formatINR(construction.deductions.net_payable),
              bold: true,
              fontSize: fs + 1,
              alignment: "right",
            },
          ],
          [
            { text: "TDS (information only)", fontSize: fs - 1, color: "#64748B" },
            {
              text: formatINR(construction.deductions.tds_info_amount),
              fontSize: fs - 1,
              alignment: "right",
            },
          ],
          [
            {
              text: richPdfText(construction.deductions.net_payable_in_words),
              italics: true,
              colSpan: 2,
              fontSize: fs - 1,
            },
            {},
          ],
        ],
      },
      layout: "lightHorizontalLines",
      margin: [0, 0, 0, 6],
    });
  }
  if (!isQuote && !meta.hide_bank_details) {
    leftFooter.push({
      table: {
        widths: !meta.hide_upi_details && upiQrSvg ? ["*", 82] : ["*"],
        body: [
          !meta.hide_upi_details && upiQrSvg
            ? [
                {
                  fillColor: softBg,
                  stack: [
                    { text: "Bank and UPI Details", bold: true, color: accentColor, margin: [0, 0, 0, 4] },
                    { text: `Bank Name: ${business.bank_name || "—"}` },
                    { text: `Account Holder: ${meta.bank_account_holder || doc.issuerName}` },
                    { text: `Account No: ${business.bank_account_no || "—"}` },
                    { text: `IFSC: ${business.bank_ifsc || "—"}` },
                    { text: `Account Type: ${meta.bank_account_type || "Current"}` },
                    { text: `UPI: ${business.bank_upi_id || "—"}` },
                    ...(isProforma && payNowAmount
                      ? [
                          {
                            text: `Pay now: ${formatINR(payNowAmount)}`,
                            bold: true,
                            margin: [0, 4, 0, 0] as [number, number, number, number],
                          },
                        ]
                      : []),
                  ],
                  margin: [6, 6, 6, 6],
                },
                {
                  fillColor: softBg,
                  stack: [
                    {
                      text:
                        isProforma && payNowAmount
                          ? `Scan to pay ${formatINR(payNowAmount)}`
                          : "Scan to pay",
                      fontSize: fs - 1,
                      alignment: "center",
                    },
                    { svg: upiQrSvg, fit: [64, 64], alignment: "center" } as Content,
                  ],
                  margin: [4, 6, 4, 6],
                },
              ]
            : [
                {
                  fillColor: softBg,
                  stack: [
                    { text: "Bank Account Details", bold: true, color: accentColor, margin: [0, 0, 0, 4] },
                    { text: `Account Name: ${meta.bank_account_holder || doc.issuerName}` },
                    { text: `Bank Name: ${business.bank_name || "—"}` },
                    { text: `Account No: ${business.bank_account_no || "—"}` },
                    { text: `IFSC: ${business.bank_ifsc || "—"}` },
                    { text: `Account Type: ${meta.bank_account_type || "Current"}` },
                    ...(isProforma && payNowAmount
                      ? [
                          {
                            text: `Pay now: ${formatINR(payNowAmount)}`,
                            bold: true,
                            margin: [0, 4, 0, 0] as [number, number, number, number],
                          },
                        ]
                      : []),
                  ],
                  margin: [6, 6, 6, 6],
                },
              ],
        ],
      },
      layout: "noBorders",
      margin: [0, 0, 0, 8],
    });
  }

  if (isQuote) {
    const quoteTermRows: Array<[string, string]> = [];
    const pushQuoteTerm = (label: string, value: string | null | undefined) => {
      const trimmed = value?.trim();
      if (trimmed) quoteTermRows.push([label, trimmed]);
    };
    pushQuoteTerm("Delivery time", commercial?.delivery_time);
    pushQuoteTerm(
      "Delivery basis",
      formatDeliveryBasis(commercial?.delivery_basis),
    );
    pushQuoteTerm("Payment terms", commercial?.payment_terms_text);
    pushQuoteTerm("GST basis", formatGstBasis(commercial?.gst_basis));
    pushQuoteTerm("Warranty", commercial?.warranty_text);
    pushQuoteTerm("Inclusions", commercial?.inclusions_text);
    pushQuoteTerm("Exclusions", commercial?.exclusions_text);
    if (quoteTermRows.length > 0) {
      leftFooter.push({
        table: {
          widths: ["34%", "66%"],
          body: [
            [
              {
                text: "Commercial terms",
                bold: true,
                color: accentColor,
                colSpan: 2,
                fillColor: softBg,
              },
              {},
            ],
            ...quoteTermRows.map(([label, value]) => [
              { text: label, color: "#475569" },
              { text: richPdfText(value) },
            ]),
          ],
        },
        layout: "lightHorizontalLines",
        margin: [0, 0, 0, 6],
      });
    }
  }

  if (isChallan) {
    const consignment = isPositiveDecimalString(commercial?.consignment_value)
      ? commercial!.consignment_value
      : doc.grandTotal;
    leftFooter.push({
      text: `Consignment value: ${formatINR(consignment)}`,
      bold: true,
      color: accentColor,
    });
    leftFooter.push({
      text: "An e-way bill may be required when the consignment value exceeds ₹50,000.",
      fontSize: fs - 1,
      color: "#475569",
      margin: [0, 1, 0, 6] as [number, number, number, number],
    });
  }

  if (terms) {
    leftFooter.push({
      text: "Terms and Conditions",
      bold: true,
      color: accentColor,
      margin: [0, 2, 0, 2],
    });
    leftFooter.push({ text: richPdfText(terms), color: "#334155", margin: [0, 0, 0, 6] });
  }
  if (extraNotes) {
    leftFooter.push({
      text: "Additional Notes",
      bold: true,
      color: accentColor,
      margin: [0, 2, 0, 2],
    });
    leftFooter.push({ text: richPdfText(extraNotes), color: "#334155" });
  }

  const rightFooter: Content[] = [
    {
      table: {
        widths: ["*", "auto"],
        body: [
          ["Sub Total", { text: formatINR(doc.totalGross), alignment: "right" }],
          ...(doc.totalDiscount !== "0.00"
            ? [[{ text: "Discount", color: "#047857" }, { text: `-${formatINR(doc.totalDiscount)}`, color: "#047857", alignment: "right" as const }]]
            : []),
          ["Taxable Amount", { text: formatINR(doc.totalTaxable), alignment: "right" }],
          ["GST Tax", { text: formatINR(doc.totalTax), alignment: "right" }],
          [
            { text: isChallan ? "Total(INR)" : "Total", bold: true, fontSize: fs + 2 },
            { text: formatINR(doc.grandTotal), bold: true, fontSize: fs + 2, alignment: "right" },
          ],
        ],
      },
      layout: "lightHorizontalLines",
      margin: [0, 0, 0, 6],
    },
    { text: "Total (in words)", fontSize: fs - 1, color: "#64748B" },
    { text: richPdfText(doc.amountInWords), bold: true, margin: [0, 1, 0, 8] },
    ...(earlyPay
      ? [
          {
            columns: [
              { text: `EarlyPay Discount (${earlyPayPct}%)`, color: accentColor },
              { text: `-${formatINR(earlyPay.discountAmount)}`, color: accentColor, alignment: "right" as const },
            ],
          },
          {
            columns: [
              { text: "EarlyPay Amount", bold: true },
              { text: formatINR(earlyPay.payableAmount), bold: true, alignment: "right" as const },
            ],
            margin: [0, 2, 0, 8] as [number, number, number, number],
          },
        ]
      : []),
    ...(isQuote
      ? [
          {
            text: "Customer acceptance",
            bold: true,
            color: accentColor,
            margin: [0, 2, 0, 3] as [number, number, number, number],
          },
          { text: `Name: ${richPdfText(doc.buyerName)}` },
          {
            text: "Signature: ______________________________",
            margin: [0, 6, 0, 0] as [number, number, number, number],
          },
          {
            text: "PO No.: ______________________________",
            margin: [0, 4, 0, 8] as [number, number, number, number],
          },
        ]
      : []),
    ...sigBlock(
      doc.issuerName,
      signatureDataUrl,
      isQuote ? "Authorized Signature" : "Authorised Signatory",
      fs,
      !isQuote,
    ),
  ];

  const content: Content[] = [
    ...(isProforma
      ? [
          {
            table: {
              widths: ["*"],
              body: [
                [
                  {
                    text: "PROFORMA INVOICE — NOT A TAX INVOICE",
                    bold: true,
                    alignment: "center" as const,
                    fontSize: isA5 ? 9 : 11,
                    color: "#B91C1C",
                    margin: [4, 5, 4, 5] as [number, number, number, number],
                  },
                ],
              ],
            },
            layout: {
              hLineWidth: () => 1,
              vLineWidth: () => 1,
              hLineColor: () => "#B91C1C",
              vLineColor: () => "#B91C1C",
            },
            margin: [0, 0, 0, 8] as [number, number, number, number],
          },
        ]
      : []),
    {
      columns: [
        { width: "*", stack: headerStack },
        safeLogo
          ? { image: safeLogo, fit: [120, 54], alignment: "right", width: 130 }
          : { text: "", width: 40 },
      ],
      margin: [0, 0, 0, 12],
    },
    {
      table: {
        widths: ["49%", 8, "49%"],
        body: [
          [
            {
              fillColor: softBg,
              stack: [
                { text: doc.issuerLabel, bold: true, color: accentColor },
                { text: richPdfText(doc.issuerName), bold: true, margin: [0, 2, 0, 1] },
                { text: richPdfText(doc.issuerAddress || "—"), color: "#475569" },
                { text: `GSTIN: ${doc.issuerGstin ?? "Unregistered"}`, margin: [0, 2, 0, 0] },
                ...(doc.issuerPan ? [{ text: `PAN: ${doc.issuerPan}` }] : []),
              ],
              margin: [6, 6, 6, 6],
            },
            { text: "", fillColor: "#FFFFFF" },
            {
              fillColor: softBg,
              stack: [
                { text: doc.buyerLabel, bold: true, color: accentColor },
                { text: richPdfText(doc.buyerName), bold: true, margin: [0, 2, 0, 1] },
                {
                  text: richPdfText(
                    (isChallan ? doc.buyerShippingAddress : null) ||
                      doc.buyerBillingAddress ||
                      "—",
                  ),
                  color: "#475569",
                },
                { text: `GSTIN: ${doc.buyerGstin ?? "Unregistered"}`, margin: [0, 2, 0, 0] },
                ...(doc.buyerPan ? [{ text: `PAN: ${doc.buyerPan}` }] : []),
              ],
              margin: [6, 6, 6, 6],
            },
          ],
        ],
      },
      layout: "noBorders",
      margin: [0, 0, 0, 8],
    },
    ...(isProforma || isQuote
      ? [
          {
            columns: [
              { text: `Place of Supply: ${posText}`, alignment: "center" as const },
              { text: `Country of Supply: ${meta.country_of_supply || "India"}`, alignment: "center" as const },
            ],
            bold: true,
            margin: [0, 0, 0, 8] as [number, number, number, number],
          },
        ]
      : []),
    ...detailTable,
    ...(isChallan &&
    (commercial?.ship_from_address?.trim() || commercial?.ship_to_address?.trim())
      ? [
          {
            columns: [
              {
                width: "50%",
                stack: [
                  { text: "Ship from", bold: true, color: accentColor },
                  {
                    text: richPdfText(
                      commercial?.ship_from_address?.trim() ||
                        doc.issuerAddress ||
                        "—",
                    ),
                    color: "#475569",
                  },
                ],
              },
              {
                width: "50%",
                stack: [
                  { text: "Ship to", bold: true, color: accentColor },
                  {
                    text: richPdfText(
                      commercial?.ship_to_address?.trim() ||
                        doc.buyerShippingAddress ||
                        doc.buyerBillingAddress ||
                        "—",
                    ),
                    color: "#475569",
                  },
                ],
              },
            ],
            margin: [0, 0, 0, 8] as [number, number, number, number],
          },
        ]
      : []),
    {
      table: {
        headerRows: 1,
        widths,
        body: [tableHeader, ...tableRows],
      },
      layout: "lightHorizontalLines",
      margin: [0, 0, 0, 12],
    },
    {
      columns: [
        { width: "54%", stack: leftFooter },
        { width: "4%", text: "" },
        { width: "42%", stack: rightFooter },
      ],
    },
    ...(isChallan &&
    (commercial?.receiver_name?.trim() || commercial?.receiver_ack_at)
      ? [
          {
            table: {
              widths: ["30%", "*"],
              body: [
                [
                  {
                    text: "Receiver acknowledgement",
                    bold: true,
                    color: accentColor,
                    colSpan: 2,
                    fillColor: softBg,
                  },
                  {},
                ],
                [
                  { text: "Received in good condition by", color: "#475569" },
                  {
                    text: richPdfText(
                      commercial?.receiver_name?.trim() || "—",
                    ),
                    bold: true,
                  },
                ],
                [
                  { text: "Date / time", color: "#475569" },
                  {
                    text: commercial?.receiver_ack_at
                      ? formatPrintDateTime(commercial.receiver_ack_at)
                      : "—",
                  },
                ],
                [
                  { text: "Remarks", color: "#475569" },
                  { text: "____________________________________________" },
                ],
                [
                  { text: "Signature", color: "#475569" },
                  {
                    text: "Received in good condition  ______________________",
                    margin: [0, 8, 0, 6] as [number, number, number, number],
                  },
                ],
              ],
            },
            layout: "lightHorizontalLines",
            margin: [0, 10, 0, 0] as [number, number, number, number],
          },
        ]
      : []),
  ];

  return {
    pageSize: isA5 ? "A5" : "A4",
    pageMargins: isA5 ? [18, 18, 18, 22] : [28, 28, 28, 30],
    defaultStyle: { font: "NotoSans", fontSize: fs, color: "#0F172A" },
    watermark: watermarkForDoc(doc.status),
    content,
  };
}

export function buildCustomTemplatePdfDefinition(
  params: BuildCustomTemplatePdfParams,
): TDocumentDefinitions {
  switch (params.design) {
    case "tax_gst_bill":
      return buildTaxGstBillPdf(params);
    case "tax_invoice_format":
      return buildTaxInvoiceFormatPdf(params);
    default:
      return buildModernStyledPdf(params);
  }
}
