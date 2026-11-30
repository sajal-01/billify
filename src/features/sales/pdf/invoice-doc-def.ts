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
import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate, richPdfText } from "./indic-text";

export type PdfTemplateKind = "a4" | "a5" | "thermal80";
export type PdfCopyLabel = "original" | "duplicate" | "triplicate";

export interface BuildInvoicePdfInput {
  invoice: SalesInvoiceDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  template: PdfTemplateKind;
  copyLabel: PdfCopyLabel;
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

function headerCell(text: string, alignment: "left" | "right" | "center" = "left"): TableCell {
  return {
    text,
    bold: true,
    fillColor: "#EEF2F5",
    color: "#0F172A",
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
    margin: [3, 3, 3, 3],
  };
}

function buildStandardDocDefinition(
  input: BuildInvoicePdfInput,
  isA5: boolean,
): TDocumentDefinitions {
  const { invoice, business, stateNames, copyLabel, upiQrSvg } = input;
  const safeLogo = resolveSafeLogoDataUrl(business.logo_data_url);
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
  const headingSize = isA5 ? 12 : 15;
  const qrSize = isA5 ? 62 : 76;

  const headerLeftStack: Content[] = [
    {
      text: richPdfText(supplierName),
      bold: true,
      fontSize: isA5 ? 11 : 13,
      color: "#0F5E7A",
    },
  ];
  if (business.trade_name && business.trade_name !== business.legal_name) {
    headerLeftStack.push({
      text: richPdfText(`Legal Name: ${business.legal_name}`),
      fontSize: smallFontSize,
      color: "#475569",
    });
  }
  if (supplierAddr) {
    headerLeftStack.push({
      text: richPdfText(supplierAddr),
      fontSize: smallFontSize,
    });
  }
  headerLeftStack.push({
    text: `GSTIN: ${invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}  |  State: ${formatStateWithCode(invoice.supplier_state_code, stateNames)}`,
    fontSize: smallFontSize,
    bold: true,
    margin: [0, 2, 0, 0],
  });
  const contactLine = [
    business.phone ? `Ph: ${business.phone}` : null,
    business.email ? `Email: ${business.email}` : null,
    business.pan ? `PAN: ${business.pan}` : null,
  ]
    .filter(Boolean)
    .join("  |  ");
  if (contactLine) {
    headerLeftStack.push({ text: contactLine, fontSize: smallFontSize });
  }

  const metaRows: Content[] = [
    {
      text: title,
      bold: true,
      fontSize: headingSize,
      color: "#0F5E7A",
      alignment: "right",
    },
    {
      text: copyBadge,
      bold: true,
      fontSize: smallFontSize,
      color: "#334155",
      alignment: "right",
      margin: [0, 1, 0, 4],
    },
    {
      text: `Invoice No.: ${invoice.doc_number ?? "DRAFT (Unissued)"}`,
      bold: true,
      alignment: "right",
    },
    {
      text: `Date: ${formatDate(invoice.doc_date)}${invoice.due_date ? `  |  Due: ${formatDate(invoice.due_date)}` : ""}`,
      alignment: "right",
    },
    {
      text: `Reverse Charge: ${invoice.is_reverse_charge ? "Yes" : "No"}`,
      alignment: "right",
    },
  ];

  if (invoice.linked_invoice_id) {
    const origRef = invoice.linked_invoice_number ?? invoice.linked_invoice_id;
    const origDate = invoice.linked_invoice_date
      ? ` (${formatDate(invoice.linked_invoice_date)})`
      : "";
    metaRows.push({
      text: richPdfText(`Original Inv: ${origRef}${origDate}`),
      alignment: "right",
    });
  }
  if (invoice.note_reason) {
    metaRows.push({
      text: richPdfText(`Reason: ${invoice.note_reason}`),
      alignment: "right",
    });
  }

  const headerColumns: Column[] = [];
  if (safeLogo) {
    headerColumns.push({
      image: safeLogo,
      fit: isA5 ? [38, 38] : [52, 52],
      width: isA5 ? 42 : 56,
    });
  }
  headerColumns.push({ stack: headerLeftStack, width: "*" });
  headerColumns.push({
    stack: metaRows,
    width: isA5 ? 165 : 210,
  });

  const itemRows: TableCell[][] = [
    [
      headerCell("#", "center"),
      headerCell("Item Description"),
      headerCell("HSN/SAC", "center"),
      headerCell("Qty", "right"),
      headerCell("Rate", "right"),
      headerCell("Disc.", "right"),
      headerCell("Taxable", "right"),
      headerCell("GST", "right"),
      headerCell("Total", "right"),
    ],
    ...invoice.lines.map((line) => {
      const ratePct = formatBpsRate(line.gst_rate_bps);
      const itemLabel = line.item_sku_snapshot
        ? `${line.item_name_snapshot} (${line.item_sku_snapshot})`
        : line.item_name_snapshot;
      return [
        dataCell(String(line.line_no), "center"),
        dataCell(richPdfText(itemLabel)),
        dataCell(line.hsn_sac_snapshot || "—", "center"),
        dataCell(
          `${formatQuantity(line.quantity)} ${line.unit_code_snapshot}`,
          "right",
        ),
        dataCell(formatINR(line.unit_price), "right"),
        dataCell(formatINR(line.discount_amount), "right"),
        dataCell(formatINR(line.taxable_value), "right"),
        dataCell(`${formatINR(line.total_tax)} (${ratePct})`, "right"),
        dataCell(formatINR(line.line_total), "right", true),
      ];
    }),
  ];

  const hsnRows: TableCell[][] = [
    [
      headerCell("HSN / SAC"),
      headerCell("Qty", "right"),
      headerCell("Taxable Value", "right"),
      headerCell("Rate", "right"),
      headerCell("CGST", "right"),
      headerCell("SGST/UTGST", "right"),
      headerCell("IGST", "right"),
      headerCell("Cess", "right"),
      headerCell("Total Tax", "right"),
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

  const bankLines: Content[] = [];
  if (
    business.bank_name ||
    business.bank_account_no ||
    business.bank_ifsc ||
    business.bank_upi_id
  ) {
    bankLines.push({
      text: "Bank & Payment Details",
      bold: true,
      fontSize: baseFontSize,
      margin: [0, 4, 0, 2],
    });
    if (business.bank_name) {
      bankLines.push({
        text: richPdfText(
          `Bank: ${business.bank_name}${business.bank_branch ? ` (${business.bank_branch})` : ""}`,
        ),
        fontSize: smallFontSize,
      });
    }
    if (business.bank_account_no || business.bank_ifsc) {
      bankLines.push({
        text: `A/c No.: ${business.bank_account_no ?? "—"}  |  IFSC: ${business.bank_ifsc ?? "—"}`,
        fontSize: smallFontSize,
      });
    }
    if (business.bank_upi_id) {
      bankLines.push({
        text: `UPI ID: ${business.bank_upi_id}`,
        fontSize: smallFontSize,
        bold: true,
      });
    }
  }

  const termsText = business.invoice_terms?.trim();
  const notesText = invoice.notes?.trim();

  const leftSummaryStack: Content[] = [
    {
      text: "Amount Chargeable (in words)",
      bold: true,
      fontSize: smallFontSize,
      color: "#475569",
    },
    {
      text: richPdfText(invoice.amount_in_words),
      bold: true,
      fontSize: baseFontSize,
      margin: [0, 1, 0, 6],
    },
    ...bankLines,
  ];
  if (notesText) {
    leftSummaryStack.push({
      text: richPdfText(`Notes: ${notesText}`),
      fontSize: smallFontSize,
      margin: [0, 4, 0, 0],
    });
  }
  if (termsText) {
    leftSummaryStack.push({
      text: "Terms & Conditions",
      bold: true,
      fontSize: smallFontSize,
      margin: [0, 6, 0, 1],
    });
    leftSummaryStack.push({
      text: richPdfText(termsText),
      fontSize: smallFontSize,
      color: "#334155",
    });
  }

  const totalsRows: TableCell[][] = [
    [
      { text: "Gross Total" },
      { text: formatINR(invoice.total_gross), alignment: "right" },
    ],
    [
      { text: "Discount" },
      { text: formatINR(invoice.total_discount), alignment: "right" },
    ],
    [
      { text: "Taxable Value" },
      { text: formatINR(invoice.total_taxable), alignment: "right" },
    ],
    [
      { text: "CGST" },
      { text: formatINR(invoice.total_cgst), alignment: "right" },
    ],
    [
      { text: "SGST / UTGST" },
      { text: formatINR(invoice.total_sgst), alignment: "right" },
    ],
    [
      { text: "IGST" },
      { text: formatINR(invoice.total_igst), alignment: "right" },
    ],
    [
      { text: "Cess" },
      { text: formatINR(invoice.total_cess), alignment: "right" },
    ],
    [
      { text: "Round-off" },
      { text: formatINR(invoice.round_off), alignment: "right" },
    ],
    [
      { text: "Grand Total", bold: true, fillColor: "#EEF2F5" },
      {
        text: formatINR(invoice.grand_total),
        bold: true,
        alignment: "right",
        fillColor: "#EEF2F5",
      },
    ],
  ];

  const rightSummaryStack: Content[] = [
    {
      table: {
        widths: ["*", "auto"],
        body: totalsRows,
      },
      layout: "lightHorizontalLines",
    },
    {
      columns: [
        ...(upiQrSvg
          ? [
              {
                stack: [
                  { svg: upiQrSvg, fit: [qrSize, qrSize] } as Content,
                  {
                    text: "Scan to Pay (UPI)",
                    fontSize: smallFontSize - 0.5,
                    alignment: "center" as const,
                    margin: [0, 2, 0, 0] as [number, number, number, number],
                  },
                ],
                width: qrSize + 8,
              },
            ]
          : []),
        {
          stack: [
            {
              text: richPdfText(`For ${supplierName}`),
              bold: true,
              fontSize: smallFontSize,
              alignment: "right",
              margin: [0, 8, 0, 24],
            },
            {
              text: "Authorized Signatory",
              fontSize: smallFontSize,
              alignment: "right",
              color: "#475569",
            },
          ],
          width: "*",
        },
      ],
      margin: [0, 8, 0, 0],
    },
  ];

  const content: Content[] = [
    {
      columns: headerColumns,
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

  content.push({
    table: {
      widths: ["*", "*"],
      body: [
        [
          {
            stack: [
              {
                text: "Bill To (Recipient)",
                bold: true,
                fontSize: smallFontSize,
                color: "#475569",
              },
              {
                text: richPdfText(invoice.party_name_snapshot),
                bold: true,
                fontSize: baseFontSize + 0.5,
              },
              ...(invoice.party_billing_address_snapshot
                ? [
                    {
                      text: richPdfText(invoice.party_billing_address_snapshot),
                      fontSize: smallFontSize,
                    },
                  ]
                : []),
              {
                text: `GSTIN/UIN: ${invoice.party_gstin_snapshot ?? "Unregistered"}`,
                fontSize: smallFontSize,
                bold: true,
              },
              {
                text: `State: ${billStateText}`,
                fontSize: smallFontSize,
              },
            ],
            margin: [4, 4, 4, 4],
          },
          {
            stack: [
              {
                text: "Ship To / Place of Supply",
                bold: true,
                fontSize: smallFontSize,
                color: "#475569",
              },
              ...(invoice.party_shipping_address_snapshot
                ? [
                    {
                      text: richPdfText(invoice.party_shipping_address_snapshot),
                      fontSize: smallFontSize,
                    },
                  ]
                : [
                    {
                      text: "Same as Billing Address",
                      fontSize: smallFontSize,
                      color: "#64748B",
                    },
                  ]),
              {
                text: `Place of Supply: ${posText}`,
                fontSize: smallFontSize,
                bold: true,
                margin: [0, 2, 0, 0],
              },
              {
                text: `Tax Regime: ${invoice.tax_regime.replace(/_/g, " ").toUpperCase()}`,
                fontSize: smallFontSize,
              },
            ],
            margin: [4, 4, 4, 4],
          },
        ],
      ],
    },
    layout: {
      hLineColor: () => "#D9E1E7",
      vLineColor: () => "#D9E1E7",
    },
    margin: [0, 0, 0, 8],
  });

  content.push({
    table: {
      headerRows: 1,
      widths: isA5
        ? [16, "*", 38, 36, 40, 34, 42, 48, 44]
        : [20, "*", 48, 44, 48, 40, 52, 62, 54],
      body: itemRows,
    },
    layout: {
      hLineColor: () => "#D9E1E7",
      vLineColor: () => "#E2E8F0",
    },
    margin: [0, 0, 0, 8],
  });

  if (invoice.hsn_summary.length > 0) {
    content.push({
      text: "Tax Summary by HSN / SAC",
      bold: true,
      fontSize: smallFontSize,
      margin: [0, 0, 0, 3],
    });
    content.push({
      table: {
        headerRows: 1,
        widths: isA5
          ? ["*", 30, 46, 28, 36, 36, 36, 28, 42]
          : ["*", 38, 56, 34, 48, 48, 48, 36, 54],
        body: hsnRows,
      },
      layout: {
        hLineColor: () => "#D9E1E7",
        vLineColor: () => "#E2E8F0",
      },
      margin: [0, 0, 0, 8],
    });
  }

  content.push({
    columns: [
      { stack: leftSummaryStack, width: "*" },
      { stack: rightSummaryStack, width: isA5 ? 165 : 215 },
    ],
    columnGap: 12,
  });

  if (business.invoice_footer?.trim()) {
    content.push({
      text: richPdfText(business.invoice_footer.trim()),
      fontSize: smallFontSize,
      color: "#64748B",
      alignment: "center",
      margin: [0, 10, 0, 0],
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

function buildThermal80DocDefinition(
  input: BuildInvoicePdfInput,
): TDocumentDefinitions {
  const { invoice, business, stateNames, copyLabel, upiQrSvg } = input;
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
  return buildStandardDocDefinition(input, input.template === "a5");
}
