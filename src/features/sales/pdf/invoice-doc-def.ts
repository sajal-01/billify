// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type {
  Column,
  Content,
  TableCell,
  TDocumentDefinitions,
} from "pdfmake/interfaces";
import type {
  BusinessProfileDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";
import {
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
  resolveDefaultTitleForDoc,
  type InvoiceDesignTemplate,
  type PrintableDocumentModel,
  type PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";
import { buildCustomTemplatePdfDefinition } from "@/features/sales/pdf/templates-pdf";
import { pickReadableTextColor } from "@/components/common/ColorWheelPicker";
import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate, richPdfText } from "./indic-text";

export type PdfTemplateKind = "a4" | "a5" | "thermal80";
export type PdfCopyLabel = "original" | "duplicate" | "triplicate";
export type { InvoiceDesignTemplate };

export interface BuildInvoicePdfInput {
  invoice: SalesInvoiceDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  template: PdfTemplateKind;
  copyLabel: PdfCopyLabel;
  design?: InvoiceDesignTemplate;
  accentColor?: string;
  documentTitle?: string;
  logoDataUrl?: string | null;
  signatureDataUrl?: string | null;
  meta?: PrintableTemplateMeta;
  upiQrSvg?: string | null;
}

const VALID_IMAGE_PREFIXES = [
  "data:image/png;base64,",
  "data:image/jpeg;base64,",
  "data:image/jpg;base64,",
];

export function resolveSafeLogoDataUrl(
  raw: string | null | undefined,
): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  return VALID_IMAGE_PREFIXES.some((p) => trimmed.startsWith(p))
    ? trimmed
    : null;
}

function resolveInvoiceLogo(input: BuildInvoicePdfInput): string | null {
  // Only an omitted override inherits the business logo; null means no logo.
  return resolveSafeLogoDataUrl(
    input.logoDataUrl === undefined
      ? input.business.logo_data_url
      : input.logoDataUrl,
  );
}

export function resolveDocumentTitle(invoice: SalesInvoiceDto): string {
  if (invoice.doc_type === "credit_note") return "CREDIT NOTE";
  if (invoice.doc_type === "debit_note") return "DEBIT NOTE";
  if (invoice.document_kind === "bill_of_supply") return "BILL OF SUPPLY";
  if (invoice.document_kind === "non_gst_invoice") return "INVOICE";
  return "TAX INVOICE";
}

export function resolveCopyBadge(
  copyLabel: PdfCopyLabel,
  invoice: SalesInvoiceDto,
): string {
  if (copyLabel === "original") return "ORIGINAL FOR RECIPIENT";
  if (copyLabel === "duplicate") {
    const servicesOnly =
      invoice.lines.length > 0 &&
      invoice.lines.every((l) => l.is_service_snapshot);
    return servicesOnly
      ? "DUPLICATE FOR SUPPLIER"
      : "DUPLICATE FOR TRANSPORTER";
  }
  return "TRIPLICATE FOR SUPPLIER";
}

export const INVOICE_COPY_LABELS = [
  "original",
  "duplicate",
  "triplicate",
] as const satisfies readonly PdfCopyLabel[];

/**
 * Goods invoices default to the statutory three copies; service-only invoices
 * default to the two-copy service set.
 */
export function defaultInvoiceCopies(
  invoice: SalesInvoiceDto,
): PdfCopyLabel[] {
  const servicesOnly =
    invoice.lines.length > 0 &&
    invoice.lines.every((l) => l.is_service_snapshot);
  return servicesOnly ? ["original", "duplicate"] : [...INVOICE_COPY_LABELS];
}

export function copyLabelText(
  copyLabel: PdfCopyLabel,
  invoice?: SalesInvoiceDto | null,
): string {
  if (invoice) return resolveCopyBadge(copyLabel, invoice);
  if (copyLabel === "original") return "ORIGINAL FOR RECIPIENT";
  if (copyLabel === "duplicate") return "DUPLICATE";
  return "TRIPLICATE FOR SUPPLIER";
}

export function formatStateWithCode(
  code: string | null | undefined,
  stateNames: Record<string, string>,
): string {
  if (!code) return "—";
  const name = stateNames[code];
  return name ? `${name} (${code})` : `State (${code})`;
}

export function formatBusinessAddress(business: BusinessProfileDto): string {
  const parts = [
    business.address_line1,
    business.address_line2,
    [business.city, business.pincode].filter(Boolean).join(" - "),
  ].filter((p): p is string => Boolean(p && p.trim()));
  return parts.join(", ");
}

/**
 * Exact integer-milliunit sum of decimal quantity strings (up to 3 decimals).
 */
export function sumQuantitiesExact(quantities: readonly string[]): string {
  let totalMilli = 0;
  for (const raw of quantities) {
    const t = raw.trim();
    if (!/^\d+(\.\d{1,3})?$/.test(t)) continue;
    const [w = "0", f = ""] = t.split(".");
    totalMilli +=
      Number.parseInt(w, 10) * 1000 + Number.parseInt(f.padEnd(3, "0"), 10);
  }
  const whole = Math.floor(totalMilli / 1000);
  const rem = totalMilli % 1000;
  return `${whole}.${String(rem).padStart(3, "0")}`;
}

function buildWatermark(
  invoice: SalesInvoiceDto,
): TDocumentDefinitions["watermark"] | undefined {
  if (invoice.status === "cancelled") {
    return {
      text: "CANCELLED",
      color: "#DC2626",
      opacity: 0.16,
      bold: true,
    };
  }
  if (invoice.status === "draft") {
    return {
      text: "DRAFT",
      color: "#64748B",
      opacity: 0.14,
      bold: true,
    };
  }
  return undefined;
}

function headerCell(
  text: string,
  alignment: "left" | "right" | "center" = "left",
  fillColor = "#EEF2F5",
  color = "#0F172A",
): TableCell {
  return {
    text,
    bold: true,
    fillColor,
    color,
    alignment,
    margin: [3, 4, 3, 4],
  };
}

function dataCell(
  content: string | Content[],
  alignment: "left" | "right" | "center" = "left",
  bold = false,
): TableCell {
  return {
    text: content,
    alignment,
    bold,
    margin: [3, 4, 3, 4],
  };
}

function buildHsnSummarySection(
  invoice: SalesInvoiceDto,
  isA5: boolean,
  headerFill: string,
): Content[] {
  if (invoice.hsn_summary.length === 0) return [];
  const smallFontSize = isA5 ? 6.5 : 7.5;
  const hsnRows: TableCell[][] = [
    [
      headerCell("HSN / SAC", "left", headerFill),
      headerCell("Qty", "right", headerFill),
      headerCell("Taxable Value", "right", headerFill),
      headerCell("Rate", "right", headerFill),
      headerCell("CGST", "right", headerFill),
      headerCell("SGST/UTGST", "right", headerFill),
      headerCell("IGST", "right", headerFill),
      headerCell("Cess", "right", headerFill),
      headerCell("Total Tax", "right", headerFill),
    ],
    ...invoice.hsn_summary.map((row) => [
      dataCell(row.hsn_sac || "—"),
      dataCell(formatQuantity(row.total_quantity), "right"),
      dataCell(formatINR(row.taxable_value), "right"),
      dataCell(formatBpsRate(row.gst_rate_bps), "right"),
      dataCell(formatINR(row.cgst), "right"),
      dataCell(formatINR(row.sgst), "right"),
      dataCell(formatINR(row.igst), "right"),
      dataCell(formatINR(row.cess), "right"),
      dataCell(formatINR(row.total_tax), "right", true),
    ]),
  ];

  return [
    {
      text: "Tax Summary by HSN / SAC",
      bold: true,
      fontSize: smallFontSize,
      color: "#475569",
      margin: [0, 6, 0, 3],
    },
    {
      table: {
        headerRows: 1,
        widths: isA5
          ? ["*", 30, 46, 28, 36, 36, 36, 28, 42]
          : ["*", 38, 56, 34, 48, 48, 48, 36, 54],
        body: hsnRows,
      },
      layout: "lightHorizontalLines",
      margin: [0, 0, 0, 6],
    },
  ];
}

function buildClassicStandardDocDefinition(
  input: BuildInvoicePdfInput,
  isA5: boolean,
): TDocumentDefinitions {
  const { invoice, business, stateNames, copyLabel, upiQrSvg } = input;
  const safeLogo = resolveInvoiceLogo(input);
  const safeSignature = resolveSafeLogoDataUrl(input.signatureDataUrl);
  const title = resolveDocumentTitle(invoice);
  const copyBadge = resolveCopyBadge(copyLabel, invoice);
  const supplierName = business.trade_name?.trim() || business.legal_name;
  const supplierAddr = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );
  const billStateText = formatStateWithCode(
    invoice.party_billing_state_code_snapshot,
    stateNames,
  );

  const baseFontSize = isA5 ? 7.5 : 8.5;
  const smallFontSize = isA5 ? 6.5 : 7.5;
  const headingSize = isA5 ? 10.5 : 12;
  const brandSize = isA5 ? 13 : 16;
  const qrSize = isA5 ? 62 : 76;
  const totalQtyStr = sumQuantitiesExact(invoice.lines.map((l) => l.quantity));

  const headerLeftStack: Content[] = [
    {
      text: title,
      bold: true,
      fontSize: headingSize,
      color: "#1D4ED8",
      margin: [0, 0, 0, 2],
    },
    {
      text: richPdfText(supplierName),
      bold: true,
      fontSize: brandSize,
      color: "#0F172A",
    },
    {
      text: `GSTIN ${invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}${business.pan ? `   PAN ${business.pan}` : ""}   ${formatStateWithCode(invoice.supplier_state_code, stateNames)}`,
      bold: true,
      fontSize: smallFontSize,
      margin: [0, 2, 0, 0],
    },
  ];
  if (supplierAddr) {
    headerLeftStack.push({
      text: richPdfText(supplierAddr),
      fontSize: smallFontSize,
      color: "#334155",
      margin: [0, 2, 0, 0],
    });
  }
  const contactLine = [
    business.phone ? `Mobile ${business.phone}` : null,
    business.email ? `Email ${business.email}` : null,
  ]
    .filter(Boolean)
    .join("   ");
  if (contactLine) {
    headerLeftStack.push({
      text: contactLine,
      fontSize: smallFontSize,
      color: "#1E293B",
      margin: [0, 2, 0, 0],
    });
  }

  const topHeaderCols: Column[] = [];
  if (safeLogo) {
    topHeaderCols.push({
      image: safeLogo,
      fit: isA5 ? [36, 36] : [46, 46],
      width: isA5 ? 40 : 52,
    });
  }
  topHeaderCols.push({ stack: headerLeftStack, width: "*" });
  topHeaderCols.push({
    text: copyBadge,
    bold: true,
    fontSize: smallFontSize,
    color: "#334155",
    alignment: "right",
    width: isA5 ? 115 : 145,
  });

  const content: Content[] = [
    {
      columns: topHeaderCols,
      columnGap: 10,
      margin: [0, 0, 0, 8],
    },
  ];

  if (invoice.status === "cancelled" && invoice.cancel_reason) {
    content.push({
      text: richPdfText(`CANCELLED DOCUMENT — Reason: ${invoice.cancel_reason}`),
      bold: true,
      color: "#DC2626",
      margin: [0, 0, 0, 6],
    });
  }

  const metaCols: Column[] = [
    {
      text: `Invoice #: ${invoice.doc_number ?? "DRAFT (Unissued)"}`,
      bold: true,
      fontSize: baseFontSize,
      width: "*",
    },
    {
      text: `Invoice Date: ${formatDate(invoice.doc_date)}`,
      bold: true,
      fontSize: baseFontSize,
      width: "*",
    },
    {
      text: `Due Date: ${invoice.due_date ? formatDate(invoice.due_date) : "—"}`,
      bold: true,
      fontSize: baseFontSize,
      width: "*",
    },
  ];
  content.push({
    columns: metaCols,
    columnGap: 12,
    margin: [0, 0, 0, 6],
  });

  if (invoice.linked_invoice_id || invoice.note_reason || invoice.is_reverse_charge) {
    const extraBits: string[] = [];
    extraBits.push(`Reverse Charge: ${invoice.is_reverse_charge ? "Yes" : "No"}`);
    if (invoice.linked_invoice_id) {
      const origRef = invoice.linked_invoice_number ?? invoice.linked_invoice_id;
      const origDate = invoice.linked_invoice_date
        ? ` (${formatDate(invoice.linked_invoice_date)})`
        : "";
      extraBits.push(`Original Invoice: ${origRef}${origDate}`);
    }
    if (invoice.note_reason) {
      extraBits.push(`Reason: ${invoice.note_reason}`);
    }
    content.push({
      text: richPdfText(extraBits.join("   |   ")),
      fontSize: smallFontSize,
      color: "#334155",
      margin: [0, 0, 0, 6],
    });
  }

  content.push({
    columns: [
      {
        width: "*",
        stack: [
          {
            text: "Customer Details:",
            fontSize: smallFontSize,
            color: "#334155",
            margin: [0, 0, 0, 2],
          },
          {
            text: richPdfText(invoice.party_name_snapshot),
            bold: true,
            fontSize: baseFontSize,
          },
          {
            text: `GSTIN: ${invoice.party_gstin_snapshot ?? "Unregistered"}`,
            bold: true,
            fontSize: smallFontSize,
            margin: [0, 1, 0, 0],
          },
          {
            text: `State: ${billStateText}`,
            fontSize: smallFontSize,
          },
        ],
      },
      {
        width: "*",
        stack: [
          {
            text: "Billing address:",
            fontSize: smallFontSize,
            color: "#334155",
            margin: [0, 0, 0, 2],
          },
          {
            text: richPdfText(
              invoice.party_billing_address_snapshot?.trim() || "—",
            ),
            fontSize: smallFontSize,
          },
        ],
      },
      {
        width: "*",
        stack: [
          {
            text: "Shipping address:",
            fontSize: smallFontSize,
            color: "#334155",
            margin: [0, 0, 0, 2],
          },
          {
            text: richPdfText(
              invoice.party_shipping_address_snapshot?.trim() ||
                invoice.party_billing_address_snapshot?.trim() ||
                "Same as Billing Address",
            ),
            fontSize: smallFontSize,
          },
        ],
      },
    ],
    columnGap: 12,
    margin: [0, 0, 0, 6],
  });

  content.push({
    text: `Place of Supply: ${posText}`,
    fontSize: smallFontSize,
    bold: true,
    margin: [0, 0, 0, 6],
  });

  const itemRows: TableCell[][] = [
    [
      headerCell("#", "left", "#FFFFFF"),
      headerCell("Item", "left", "#FFFFFF"),
      headerCell("Rate / Item", "right", "#FFFFFF"),
      headerCell("Qty", "right", "#FFFFFF"),
      headerCell("Taxable Value", "right", "#FFFFFF"),
      headerCell("Tax Amount", "right", "#FFFFFF"),
      headerCell("Amount", "right", "#FFFFFF"),
    ],
    ...invoice.lines.map((line) => {
      const ratePct = formatBpsRate(line.gst_rate_bps);
      const itemLabel = line.item_sku_snapshot
        ? `${line.item_name_snapshot} (${line.item_sku_snapshot})`
        : line.item_name_snapshot;
      const itemStack: Content[] = [
        {
          text: richPdfText(itemLabel),
          bold: true,
          fontSize: smallFontSize,
        },
        {
          text: `HSN: ${line.hsn_sac_snapshot || "—"}${
            line.discount_amount !== "0.00"
              ? ` | Disc: ${formatINR(line.discount_amount)}`
              : ""
          }`,
          fontSize: smallFontSize - 0.5,
          color: "#475569",
          margin: [0, 1, 0, 0] as [number, number, number, number],
        },
      ];
      return [
        dataCell(String(line.line_no), "left"),
        { stack: itemStack, margin: [3, 4, 3, 4] as [number, number, number, number] },
        dataCell(formatINR(line.unit_price), "right"),
        dataCell(
          `${formatQuantity(line.quantity)} ${line.unit_code_snapshot}`,
          "right",
        ),
        dataCell(formatINR(line.taxable_value), "right"),
        dataCell(`${formatINR(line.total_tax)} (${ratePct})`, "right"),
        dataCell(formatINR(line.line_total), "right", true),
      ];
    }),
  ];

  content.push({
    table: {
      headerRows: 1,
      widths: isA5
        ? [16, "*", 42, 34, 46, 52, 46]
        : [20, "*", 54, 44, 58, 66, 58],
      body: itemRows,
    },
    layout: {
      hLineColor: () => "#CBD5E1",
      vLineWidth: () => 0,
      hLineWidth: (i, node) =>
        i === 0 || i === 1 || i === node.table.body.length ? 0.8 : 0.4,
    },
    margin: [0, 0, 0, 6],
  });

  const totalsRows: TableCell[][] = [
    [
      { text: "Taxable Amount", bold: true, alignment: "right" },
      { text: formatINR(invoice.total_taxable), alignment: "right" },
    ],
    [
      { text: "CGST", alignment: "right" },
      { text: formatINR(invoice.total_cgst), alignment: "right" },
    ],
    [
      { text: "SGST / UTGST", alignment: "right" },
      { text: formatINR(invoice.total_sgst), alignment: "right" },
    ],
    [
      { text: "IGST", alignment: "right" },
      { text: formatINR(invoice.total_igst), alignment: "right" },
    ],
    ...(invoice.total_cess !== "0.00"
      ? [
          [
            { text: "Cess", alignment: "right" as const },
            { text: formatINR(invoice.total_cess), alignment: "right" as const },
          ],
        ]
      : []),
    [
      { text: "Round-off", alignment: "right" },
      { text: formatINR(invoice.round_off), alignment: "right" },
    ],
    [
      {
        text: "Total",
        bold: true,
        fontSize: isA5 ? 10 : 12,
        alignment: "right",
      },
      {
        text: formatINR(invoice.grand_total),
        bold: true,
        fontSize: isA5 ? 10 : 12,
        alignment: "right",
      },
    ],
  ];

  content.push({
    columns: [
      { text: "", width: "*" },
      {
        width: isA5 ? 170 : 220,
        table: {
          widths: ["*", "auto"],
          body: totalsRows,
        },
        layout: "noBorders",
      },
    ],
    margin: [0, 0, 0, 4],
  });

  content.push({
    table: {
      widths: ["*", "*"],
      body: [
        [
          {
            text: `Total Items / Qty : ${invoice.lines.length} / ${totalQtyStr}`,
            fontSize: smallFontSize,
            color: "#334155",
            margin: [0, 3, 0, 3],
          },
          {
            stack: [
              {
                text: richPdfText(
                  `Total amount (in words): ${invoice.amount_in_words}`,
                ),
                fontSize: smallFontSize,
                alignment: "right",
              },
              {
                text: `Amount Payable: ${formatINR(invoice.grand_total)}`,
                bold: true,
                fontSize: baseFontSize,
                alignment: "right",
                margin: [0, 2, 0, 0],
              },
            ],
            margin: [0, 3, 0, 3],
          },
        ],
      ],
    },
    layout: {
      hLineColor: () => "#CBD5E1",
      vLineWidth: () => 0,
      hLineWidth: () => 0.7,
    },
    margin: [0, 0, 0, 10],
  });

  const bankStack: Content[] = [];
  if (
    business.bank_name ||
    business.bank_account_no ||
    business.bank_ifsc ||
    business.bank_branch ||
    business.bank_upi_id
  ) {
    bankStack.push({
      text: "Bank Details:",
      bold: true,
      fontSize: baseFontSize,
      margin: [0, 0, 0, 3],
    });
    if (business.bank_name) {
      bankStack.push({
        text: richPdfText(`Bank: ${business.bank_name}`),
        fontSize: smallFontSize,
      });
    }
    if (business.bank_account_no) {
      bankStack.push({
        text: `Account #: ${business.bank_account_no}`,
        fontSize: smallFontSize,
      });
    }
    if (business.bank_ifsc) {
      bankStack.push({
        text: `IFSC: ${business.bank_ifsc}`,
        fontSize: smallFontSize,
      });
    }
    if (business.bank_branch) {
      bankStack.push({
        text: richPdfText(`Branch: ${business.bank_branch}`),
        fontSize: smallFontSize,
      });
    }
    if (business.bank_upi_id) {
      bankStack.push({
        text: `UPI: ${business.bank_upi_id}`,
        fontSize: smallFontSize,
      });
    }
  }
  if (business.invoice_terms?.trim()) {
    bankStack.push({
      text: "Terms & Conditions:",
      bold: true,
      fontSize: smallFontSize,
      margin: [0, 6, 0, 1],
    });
    bankStack.push({
      text: richPdfText(business.invoice_terms.trim()),
      fontSize: smallFontSize,
      color: "#475569",
    });
  }
  if (invoice.notes?.trim()) {
    bankStack.push({
      text: richPdfText(`Notes: ${invoice.notes.trim()}`),
      fontSize: smallFontSize,
      color: "#475569",
      margin: [0, 4, 0, 0],
    });
  }

  const footerColumns: Column[] = [];
  if (upiQrSvg) {
    footerColumns.push({
      width: qrSize + 14,
      stack: [
        {
          text: "Pay using UPI:",
          bold: true,
          fontSize: smallFontSize,
          margin: [0, 0, 0, 4],
        },
        { svg: upiQrSvg, fit: [qrSize, qrSize] } as Content,
      ],
    });
  }
  footerColumns.push({
    width: "*",
    stack: bankStack,
  });
  footerColumns.push({
    width: isA5 ? 110 : 140,
    stack: [
      {
        text: richPdfText(`For ${supplierName}`),
        bold: true,
        fontSize: smallFontSize,
        alignment: "right",
        margin: [0, 0, 0, safeSignature ? 4 : 32],
      },
      ...(safeSignature
        ? [
            {
              image: safeSignature,
              fit: [100, 38],
              alignment: "right",
            } satisfies Content,
          ]
        : []),
      {
        text: "Authorized Signatory",
        fontSize: smallFontSize,
        alignment: "right",
        color: "#475569",
      },
    ],
  });

  content.push({
    columns: footerColumns,
    columnGap: 12,
  });

  content.push(...buildHsnSummarySection(invoice, isA5, "#F8FAFC"));

  if (business.invoice_footer?.trim()) {
    content.push({
      text: richPdfText(business.invoice_footer.trim()),
      fontSize: smallFontSize,
      color: "#64748B",
      alignment: "center",
      margin: [0, 8, 0, 0],
    });
  }

  return {
    pageSize: isA5 ? "A5" : "A4",
    pageMargins: isA5 ? [18, 18, 18, 22] : [28, 26, 28, 30],
    defaultStyle: {
      font: "NotoSans",
      fontSize: baseFontSize,
      color: "#0F172A",
    },
    watermark: buildWatermark(invoice),
    content,
  };
}

function buildModernBlueStandardDocDefinition(
  input: BuildInvoicePdfInput,
  isA5: boolean,
): TDocumentDefinitions {
  const { invoice, business, stateNames, copyLabel, upiQrSvg } = input;
  const safeLogo = resolveInvoiceLogo(input);
  const safeSignature = resolveSafeLogoDataUrl(input.signatureDataUrl);
  const accentColor = input.accentColor ?? "#0B74E5";
  const textOnAccent = pickReadableTextColor(accentColor);
  const title = resolveDocumentTitle(invoice);
  const copyBadge = resolveCopyBadge(copyLabel, invoice);
  const supplierName = business.trade_name?.trim() || business.legal_name;
  const supplierAddr = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );

  const baseFontSize = isA5 ? 7.5 : 8.5;
  const smallFontSize = isA5 ? 6.5 : 7.5;
  const qrSize = isA5 ? 60 : 74;

  const bannerLeft: Column[] = [];
  if (safeLogo) {
    bannerLeft.push({
      image: safeLogo,
      fit: isA5 ? [34, 34] : [44, 44],
      width: isA5 ? 38 : 48,
    });
  }
  bannerLeft.push({
    width: "*",
    stack: [
      {
        text: `${title} · ${copyBadge}`,
        fontSize: smallFontSize,
        bold: true,
        color: textOnAccent,
        margin: [0, 0, 0, 2],
      },
      {
        text: richPdfText(supplierName),
        bold: true,
        fontSize: isA5 ? 12 : 14,
        color: textOnAccent,
      },
      ...(supplierAddr
        ? [
            {
              text: richPdfText(supplierAddr),
              fontSize: smallFontSize,
              color: textOnAccent,
              margin: [0, 2, 0, 0] as [number, number, number, number],
            },
          ]
        : []),
      {
        text: `GSTIN  ${invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}${business.pan ? `   PAN  ${business.pan}` : ""}`,
        fontSize: smallFontSize,
        color: textOnAccent,
        bold: true,
        margin: [0, 2, 0, 0],
      },
      ...(business.phone || business.email
        ? [
            {
              text: [
                business.phone ? `Ph: ${business.phone}` : null,
                business.email ? `Email: ${business.email}` : null,
              ]
                .filter(Boolean)
                .join("  |  "),
              fontSize: smallFontSize,
              color: textOnAccent,
            },
          ]
        : []),
    ],
  });

  const bannerRightStack: Content[] = [
    {
      text: "BILLED TO",
      fontSize: smallFontSize,
      bold: true,
      color: textOnAccent,
      margin: [0, 0, 0, 2],
    },
    {
      text: richPdfText(invoice.party_name_snapshot),
      bold: true,
      fontSize: isA5 ? 9 : 10.5,
      color: textOnAccent,
    },
    ...(invoice.party_billing_address_snapshot
      ? [
          {
            text: richPdfText(invoice.party_billing_address_snapshot),
            fontSize: smallFontSize,
            color: textOnAccent,
            margin: [0, 1, 0, 0] as [number, number, number, number],
          },
        ]
      : []),
    {
      text: `GSTIN  ${invoice.party_gstin_snapshot ?? "Unregistered"}`,
      fontSize: smallFontSize,
      color: textOnAccent,
      margin: [0, 2, 0, 0],
    },
    {
      text: `Place of Supply: ${posText}`,
      fontSize: smallFontSize,
      color: textOnAccent,
    },
  ];

  const bannerTable: Content = {
    table: {
      widths: ["*"],
      body: [
        [
          {
            fillColor: accentColor,
            margin: isA5 ? [10, 10, 10, 10] : [14, 14, 14, 12],
            stack: [
              {
                columns: [
                  {
                    width: "*",
                    columns: bannerLeft,
                    columnGap: 8,
                  },
                  {
                    width: isA5 ? 140 : 185,
                    stack: bannerRightStack,
                  },
                ],
                columnGap: 12,
                margin: [0, 0, 0, 10],
              },
              {
                columns: [
                  {
                    width: "*",
                    stack: [
                      {
                        text: "Invoice #",
                        fontSize: smallFontSize,
                        color: textOnAccent,
                      },
                      {
                        text: invoice.doc_number ?? "DRAFT",
                        bold: true,
                        color: textOnAccent,
                      },
                    ],
                  },
                  {
                    width: "*",
                    stack: [
                      {
                        text: "Invoice Date",
                        fontSize: smallFontSize,
                        color: textOnAccent,
                      },
                      {
                        text: formatDate(invoice.doc_date),
                        bold: true,
                        color: textOnAccent,
                      },
                    ],
                  },
                  {
                    width: "*",
                    stack: [
                      {
                        text: "Due Date",
                        fontSize: smallFontSize,
                        color: textOnAccent,
                      },
                      {
                        text: invoice.due_date
                          ? formatDate(invoice.due_date)
                          : "—",
                        bold: true,
                        color: textOnAccent,
                      },
                    ],
                  },
                  {
                    width: "*",
                    stack: [
                      {
                        text: "Place of Supply",
                        fontSize: smallFontSize,
                        color: textOnAccent,
                      },
                      {
                        text: posText,
                        bold: true,
                        color: textOnAccent,
                      },
                    ],
                  },
                ],
                columnGap: 8,
              },
            ],
          },
        ],
      ],
    },
    layout: "noBorders",
    margin: [0, 0, 0, 10],
  };

  const content: Content[] = [bannerTable];

  if (invoice.status === "cancelled" && invoice.cancel_reason) {
    content.push({
      text: richPdfText(`CANCELLED DOCUMENT — Reason: ${invoice.cancel_reason}`),
      bold: true,
      color: "#DC2626",
      margin: [0, 0, 0, 6],
    });
  }

  if (invoice.linked_invoice_id || invoice.note_reason) {
    const origRef = invoice.linked_invoice_number ?? invoice.linked_invoice_id;
    content.push({
      text: richPdfText(
        [
          invoice.linked_invoice_id ? `Orig. Invoice: ${origRef}` : null,
          invoice.note_reason ? `Reason: ${invoice.note_reason}` : null,
        ]
          .filter(Boolean)
          .join("  |  "),
      ),
      fontSize: smallFontSize,
      color: "#334155",
      margin: [0, 0, 0, 6],
    });
  }

  const itemRows: TableCell[][] = [
    [
      headerCell("#", "center", "#DBEAFE", "#0F172A"),
      headerCell("ITEM NAME / DESCRIPTION", "left", "#DBEAFE", "#0F172A"),
      headerCell("HSN", "center", "#DBEAFE", "#0F172A"),
      headerCell("QTY.", "right", "#DBEAFE", "#0F172A"),
      headerCell("GST RATE", "right", "#DBEAFE", "#0F172A"),
      headerCell("TAX", "right", "#DBEAFE", "#0F172A"),
      headerCell("AMOUNT", "right", "#DBEAFE", "#0F172A"),
    ],
    ...invoice.lines.map((line) => {
      const ratePct = formatBpsRate(line.gst_rate_bps);
      const paddedNo = String(line.line_no).padStart(2, "0");
      const descLine = [
        `Rate ${formatINR(line.unit_price)}/${line.unit_code_snapshot}`,
        line.discount_amount !== "0.00"
          ? `Disc ${formatINR(line.discount_amount)}`
          : null,
        line.item_sku_snapshot ? `SKU: ${line.item_sku_snapshot}` : null,
      ]
        .filter(Boolean)
        .join(" · ");
      return [
        dataCell(paddedNo, "center"),
        {
          stack: [
            {
              text: richPdfText(line.item_name_snapshot),
              bold: true,
              fontSize: baseFontSize,
            },
            {
              text: richPdfText(descLine),
              fontSize: smallFontSize - 0.5,
              color: "#64748B",
              margin: [0, 1, 0, 0] as [number, number, number, number],
            },
          ],
          margin: [3, 4, 3, 4] as [number, number, number, number],
        },
        dataCell(line.hsn_sac_snapshot || "—", "center"),
        dataCell(
          `${formatQuantity(line.quantity)} ${line.unit_code_snapshot}`,
          "right",
        ),
        dataCell(ratePct, "right"),
        dataCell(formatINR(line.total_tax), "right"),
        dataCell(formatINR(line.line_total), "right", true),
      ];
    }),
  ];

  content.push({
    table: {
      headerRows: 1,
      widths: isA5
        ? [18, "*", 36, 36, 36, 40, 46]
        : [24, "*", 44, 46, 46, 52, 58],
      body: itemRows,
    },
    layout: {
      hLineColor: () => "#E2E8F0",
      vLineWidth: () => 0,
      hLineWidth: (i) => (i === 0 ? 0 : 0.6),
    },
    margin: [0, 0, 0, 10],
  });

  const bankAndTermsLeft: Content[] = [];
  const bankDetailsRows: Content[] = [
    {
      text: "BANK AND UPI DETAILS",
      bold: true,
      fontSize: smallFontSize,
      color: accentColor,
      margin: [0, 0, 0, 3],
    },
  ];
  if (business.bank_name) {
    bankDetailsRows.push({
      text: richPdfText(`Bank Name: ${business.bank_name}`),
      fontSize: smallFontSize,
    });
  }
  bankDetailsRows.push({
    text: richPdfText(`Account Holder: ${supplierName}`),
    fontSize: smallFontSize,
  });
  if (business.bank_account_no) {
    bankDetailsRows.push({
      text: `Account Number: ${business.bank_account_no}`,
      fontSize: smallFontSize,
    });
  }
  if (business.bank_ifsc) {
    bankDetailsRows.push({
      text: `IFSC: ${business.bank_ifsc}`,
      fontSize: smallFontSize,
    });
  }
  if (business.bank_branch) {
    bankDetailsRows.push({
      text: richPdfText(`Branch: ${business.bank_branch}`),
      fontSize: smallFontSize,
    });
  }
  if (business.bank_upi_id) {
    bankDetailsRows.push({
      text: `UPI: ${business.bank_upi_id}`,
      bold: true,
      fontSize: smallFontSize,
    });
  }

  bankAndTermsLeft.push({
    columns: [
      { width: "*", stack: bankDetailsRows },
      ...(upiQrSvg
        ? [
            {
              width: qrSize + 10,
              stack: [
                {
                  text: "Scan to pay via UPI",
                  fontSize: smallFontSize - 0.5,
                  alignment: "center" as const,
                  margin: [0, 0, 0, 2] as [number, number, number, number],
                },
                { svg: upiQrSvg, fit: [qrSize, qrSize] } as Content,
              ],
            },
          ]
        : []),
    ],
    columnGap: 8,
    margin: [0, 0, 0, 8],
  });

  if (business.invoice_terms?.trim()) {
    bankAndTermsLeft.push({
      text: "TERMS AND CONDITIONS",
      bold: true,
      fontSize: smallFontSize,
      color: accentColor,
      margin: [0, 2, 0, 2],
    });
    bankAndTermsLeft.push({
      text: richPdfText(business.invoice_terms.trim()),
      fontSize: smallFontSize,
      color: "#334155",
      margin: [0, 0, 0, 6],
    });
  }
  if (invoice.notes?.trim()) {
    bankAndTermsLeft.push({
      text: "ADDITIONAL NOTES",
      bold: true,
      fontSize: smallFontSize,
      color: accentColor,
      margin: [0, 2, 0, 2],
    });
    bankAndTermsLeft.push({
      text: richPdfText(invoice.notes.trim()),
      fontSize: smallFontSize,
      color: "#334155",
    });
  }

  const rightSummaryRows: TableCell[][] = [
    [
      { text: "Sub Total", color: "#475569" },
      { text: formatINR(invoice.total_gross), alignment: "right", bold: true },
    ],
    [
      { text: "Discount", color: "#475569" },
      { text: formatINR(invoice.total_discount), alignment: "right" },
    ],
    [
      { text: "Taxable Amount", color: "#475569" },
      { text: formatINR(invoice.total_taxable), alignment: "right", bold: true },
    ],
    [
      { text: "CGST", color: "#475569" },
      { text: formatINR(invoice.total_cgst), alignment: "right" },
    ],
    [
      { text: "SGST", color: "#475569" },
      { text: formatINR(invoice.total_sgst), alignment: "right" },
    ],
    ...(invoice.total_igst !== "0.00"
      ? [
          [
            { text: "IGST", color: "#475569" },
            { text: formatINR(invoice.total_igst), alignment: "right" as const },
          ],
        ]
      : []),
    ...(invoice.total_cess !== "0.00"
      ? [
          [
            { text: "Cess", color: "#475569" },
            { text: formatINR(invoice.total_cess), alignment: "right" as const },
          ],
        ]
      : []),
    [
      { text: "Round-off", color: "#475569" },
      { text: formatINR(invoice.round_off), alignment: "right" },
    ],
    [
      { text: "Grand Total", color: "#475569", bold: true },
      { text: formatINR(invoice.grand_total), alignment: "right", bold: true },
    ],
    ...(invoice.settled_amount !== "0.00"
      ? [
          [
            { text: "Received / Adjusted", color: "#475569" },
            { text: formatINR(invoice.settled_amount), alignment: "right" as const },
          ],
        ]
      : []),
  ];

  const rightSummaryStack: Content[] = [
    {
      table: {
        widths: ["*", "auto"],
        body: rightSummaryRows,
      },
      layout: "noBorders",
      margin: [0, 0, 0, 4],
    },
    {
      table: {
        widths: ["*", "auto"],
        body: [
          [
            {
              text: "Balance Due",
              bold: true,
              color: textOnAccent,
              fillColor: accentColor,
              margin: [6, 6, 4, 6],
            },
            {
              text: formatINR(invoice.balance_due),
              bold: true,
              fontSize: isA5 ? 10 : 12,
              color: textOnAccent,
              fillColor: accentColor,
              alignment: "right",
              margin: [4, 6, 6, 6],
            },
          ],
        ],
      },
      layout: "noBorders",
      margin: [0, 0, 0, 6],
    },
    {
      text: "INVOICE TOTAL IN WORDS",
      bold: true,
      fontSize: smallFontSize - 0.5,
      color: "#475569",
    },
    {
      text: richPdfText(invoice.amount_in_words),
      fontSize: smallFontSize,
      bold: true,
      margin: [0, 1, 0, 8],
    },
    ...(safeSignature
      ? [
          {
            image: safeSignature,
            fit: [100, 38],
            alignment: "right",
          } satisfies Content,
        ]
      : []),
    {
      text: richPdfText(`For ${supplierName} — Authorized Signatory`),
      fontSize: smallFontSize,
      alignment: "right",
      color: "#475569",
      margin: [0, 10, 0, 0],
    },
  ];

  content.push({
    columns: [
      { width: "*", stack: bankAndTermsLeft },
      { width: isA5 ? 165 : 210, stack: rightSummaryStack },
    ],
    columnGap: 14,
  });

  content.push(...buildHsnSummarySection(invoice, isA5, "#DBEAFE"));

  if (business.invoice_footer?.trim()) {
    content.push({
      text: richPdfText(business.invoice_footer.trim()),
      fontSize: smallFontSize,
      color: "#64748B",
      alignment: "center",
      margin: [0, 8, 0, 0],
    });
  }

  return {
    pageSize: isA5 ? "A5" : "A4",
    pageMargins: isA5 ? [16, 16, 16, 20] : [24, 22, 24, 26],
    defaultStyle: {
      font: "NotoSans",
      fontSize: baseFontSize,
      color: "#0F172A",
    },
    watermark: buildWatermark(invoice),
    content,
  };
}

function buildThermal80DocDefinition(
  input: BuildInvoicePdfInput,
): TDocumentDefinitions {
  const { invoice, business, stateNames, copyLabel, upiQrSvg } = input;
  const safeLogo = resolveInvoiceLogo(input);
  const safeSignature = resolveSafeLogoDataUrl(input.signatureDataUrl);
  const title = resolveDocumentTitle(invoice);
  const copyBadge = resolveCopyBadge(copyLabel, invoice);
  const supplierName = business.trade_name?.trim() || business.legal_name;
  const supplierAddr = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );

  const lineBlocks: TableCell[][] = [
    [
      headerCell("Item"),
      headerCell("Qty", "right"),
      headerCell("Total", "right"),
    ],
    ...invoice.lines.map((line) => [
      {
        stack: [
          {
            text: richPdfText(line.item_name_snapshot),
            bold: true,
            fontSize: 7.5,
          },
          {
            text: `HSN ${line.hsn_sac_snapshot || "—"} | Rate ${formatINR(line.unit_price)} | GST ${formatBpsRate(line.gst_rate_bps)}`,
            fontSize: 6.5,
            color: "#475569",
          },
        ],
        margin: [2, 2, 2, 2] as [number, number, number, number],
      },
      dataCell(`${formatQuantity(line.quantity)} ${line.unit_code_snapshot}`, "right"),
      dataCell(formatINR(line.line_total), "right", true),
    ]),
  ];

  const content: Content[] = [
    ...(safeLogo
      ? [
          {
            image: safeLogo,
            fit: [32, 32],
            alignment: "center",
            margin: [0, 0, 0, 3],
          } satisfies Content,
        ]
      : []),
    {
      text: richPdfText(supplierName),
      bold: true,
      fontSize: 10,
      alignment: "center",
    },
  ];
  if (supplierAddr) {
    content.push({
      text: richPdfText(supplierAddr),
      fontSize: 7,
      alignment: "center",
    });
  }
  content.push({
    text: `GSTIN: ${invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}`,
    bold: true,
    fontSize: 7.5,
    alignment: "center",
    margin: [0, 1, 0, 4],
  });
  content.push({
    text: `${title} (${copyBadge})`,
    bold: true,
    fontSize: 8,
    alignment: "center",
  });
  content.push({
    text: `No: ${invoice.doc_number ?? "DRAFT"}  |  Dt: ${formatDate(invoice.doc_date)}`,
    fontSize: 7.5,
    alignment: "center",
    margin: [0, 1, 0, 4],
  });

  if (invoice.status === "cancelled" && invoice.cancel_reason) {
    content.push({
      text: richPdfText(`CANCELLED: ${invoice.cancel_reason}`),
      bold: true,
      color: "#DC2626",
      alignment: "center",
      margin: [0, 0, 0, 4],
    });
  }

  content.push({
    stack: [
      {
        text: richPdfText(`To: ${invoice.party_name_snapshot}`),
        bold: true,
        fontSize: 7.5,
      },
      {
        text: `GSTIN: ${invoice.party_gstin_snapshot ?? "Unregistered"} | POS: ${posText}`,
        fontSize: 7,
      },
      {
        text: `Reverse Charge: ${invoice.is_reverse_charge ? "Yes" : "No"}`,
        fontSize: 7,
      },
    ],
    margin: [0, 2, 0, 5],
  });

  content.push({
    table: {
      headerRows: 1,
      widths: ["*", 36, 48],
      body: lineBlocks,
    },
    layout: "lightHorizontalLines",
    margin: [0, 0, 0, 6],
  });

  content.push({
    table: {
      widths: ["*", "auto"],
      body: [
        [
          { text: "Taxable" },
          { text: formatINR(invoice.total_taxable), alignment: "right" },
        ],
        [
          { text: "CGST + SGST" },
          {
            text: `${formatINR(invoice.total_cgst)} + ${formatINR(invoice.total_sgst)}`,
            alignment: "right",
          },
        ],
        [
          { text: "IGST / Cess" },
          {
            text: `${formatINR(invoice.total_igst)} / ${formatINR(invoice.total_cess)}`,
            alignment: "right",
          },
        ],
        [
          { text: "Round-off" },
          { text: formatINR(invoice.round_off), alignment: "right" },
        ],
        [
          { text: "Grand Total", bold: true },
          { text: formatINR(invoice.grand_total), bold: true, alignment: "right" },
        ],
      ],
    },
    layout: "lightHorizontalLines",
    margin: [0, 0, 0, 5],
  });

  content.push({
    text: richPdfText(invoice.amount_in_words),
    bold: true,
    fontSize: 7,
    margin: [0, 0, 0, 5],
  });

  if (invoice.hsn_summary.length > 0) {
    content.push({
      text: "HSN Summary:",
      bold: true,
      fontSize: 7,
      margin: [0, 0, 0, 2],
    });
    for (const row of invoice.hsn_summary) {
      content.push({
        text: `${row.hsn_sac || "—"} (${formatBpsRate(row.gst_rate_bps)}): Taxable ${formatINR(row.taxable_value)}, Tax ${formatINR(row.total_tax)}`,
        fontSize: 6.5,
      });
    }
  }

  if (upiQrSvg) {
    content.push({
      svg: upiQrSvg,
      fit: [76, 76],
      alignment: "center",
      margin: [0, 6, 0, 2],
    } as Content);
    if (business.bank_upi_id) {
      content.push({
        text: `UPI: ${business.bank_upi_id}`,
        fontSize: 7,
        alignment: "center",
      });
    }
  }

  if (business.invoice_terms?.trim()) {
    content.push({
      text: richPdfText(business.invoice_terms.trim()),
      fontSize: 6.5,
      color: "#475569",
      margin: [0, 4, 0, 0],
    });
  }

  if (safeSignature) {
    content.push({
      image: safeSignature,
      fit: [75, 25],
      alignment: "center",
      margin: [0, 6, 0, 0],
    });
  }
  content.push({
    text: richPdfText(`For ${supplierName} — Authorized Signatory`),
    fontSize: 7,
    alignment: "center",
    margin: [0, 6, 0, 0],
  });

  return {
    pageSize: { width: 226.77, height: "auto" },
    pageMargins: [10, 10, 10, 14],
    defaultStyle: {
      font: "NotoSans",
      fontSize: 7.5,
      color: "#0F172A",
    },
    watermark: buildWatermark(invoice),
    content,
  };
}

export function buildInvoicePdfDefinition(
  input: BuildInvoicePdfInput,
): TDocumentDefinitions {
  if (input.template === "thermal80") {
    return buildThermal80DocDefinition(input);
  }
  const isA5 = input.template === "a5";
  if (!input.design || input.design === "classic") {
    return buildClassicStandardDocDefinition(input, isA5);
  }
  if (input.design === "modern_blue") {
    return buildModernBlueStandardDocDefinition(input, isA5);
  }
  const meta = input.meta ?? emptyTemplateMeta();
  const printable = mapSalesDtoToPrintable(input.invoice, input.business, meta);
  return buildCustomTemplatePdfDefinition({
    doc: printable,
    business: input.business,
    stateNames: input.stateNames,
    design: input.design,
    isA5,
    copyLabel: input.copyLabel,
    accentColor: input.accentColor ?? "#1D4ED8",
    docTitle:
      input.documentTitle?.trim() ||
      resolveDefaultTitleForDoc(
        printable.docType,
        printable.documentKind,
        input.design,
      ),
    logoDataUrl: resolveInvoiceLogo(input),
    signatureDataUrl: input.signatureDataUrl ?? null,
    upiQrSvg: input.upiQrSvg ?? null,
    meta,
  });
}

function asContentArray(content: Content | Content[]): Content[] {
  return Array.isArray(content) ? content : [content];
}

/**
 * Combines one full document definition per requested copy into a single PDF
 * with a page break before every copy after the first.
 */
export function buildInvoicePdfCopiesDefinition(
  input: BuildInvoicePdfInput & { copyLabels: readonly PdfCopyLabel[] },
): TDocumentDefinitions {
  const labels: readonly PdfCopyLabel[] =
    input.copyLabels.length > 0 ? input.copyLabels : ["original"];
  const [first, ...rest] = labels.map((copyLabel) =>
    buildInvoicePdfDefinition({ ...input, copyLabel }),
  );
  if (!first) return buildInvoicePdfDefinition(input);
  if (rest.length === 0) return first;
  const content: Content[] = asContentArray(first.content);
  for (const definition of rest) {
    content.push(
      { text: "", pageBreak: "before" } as Content,
      ...asContentArray(definition.content),
    );
  }
  return { ...first, content };
}

export function buildPrintablePdfDefinition(params: {
  doc: PrintableDocumentModel;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  design: InvoiceDesignTemplate;
  template: "a4" | "a5";
  copyLabel: PdfCopyLabel;
  accentColor: string;
  docTitle: string;
  logoDataUrl: string | null;
  signatureDataUrl: string | null;
  upiQrSvg: string | null;
  meta: PrintableTemplateMeta;
}): TDocumentDefinitions {
  return buildCustomTemplatePdfDefinition({
    ...params,
    isA5: params.template === "a5",
  });
}

export function buildPrintablePdfCopiesDefinition(
  params: {
    doc: PrintableDocumentModel;
    business: BusinessProfileDto;
    stateNames: Record<string, string>;
    design: InvoiceDesignTemplate;
    template: "a4" | "a5";
    copyLabel: PdfCopyLabel;
    accentColor: string;
    docTitle: string;
    logoDataUrl: string | null;
    signatureDataUrl: string | null;
    upiQrSvg: string | null;
    meta: PrintableTemplateMeta;
  } & { copyLabels: readonly PdfCopyLabel[] },
): TDocumentDefinitions {
  const labels: readonly PdfCopyLabel[] =
    params.copyLabels.length > 0 ? params.copyLabels : ["original"];
  const [first, ...rest] = labels.map((copyLabel) =>
    buildPrintablePdfDefinition({ ...params, copyLabel }),
  );
  if (!first) return buildPrintablePdfDefinition(params);
  if (rest.length === 0) return first;
  const content: Content[] = asContentArray(first.content);
  for (const definition of rest) {
    content.push(
      { text: "", pageBreak: "before" } as Content,
      ...asContentArray(definition.content),
    );
  }
  return { ...first, content };
}
