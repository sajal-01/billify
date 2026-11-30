// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type {
  Content,
  TableCell,
  TDocumentDefinitions,
} from "pdfmake/interfaces";
import type {
  BusinessProfileDto,
  PartyLedgerDto,
} from "@/types/generated/bindings";
import { formatDate, formatINR } from "@/lib/format";
import { richPdfText } from "./indic-text";
import {
  formatBusinessAddress,
  formatStateWithCode,
  resolveSafeLogoDataUrl,
} from "./invoice-doc-def";

export interface BuildLedgerPdfInput {
  ledger: PartyLedgerDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
}

function ledgerHeaderCell(
  text: string,
  alignment: "left" | "right" | "center" = "left",
): TableCell {
  return {
    text,
    bold: true,
    fillColor: "#EEF2F5",
    color: "#0F172A",
    alignment,
    margin: [4, 4, 4, 4],
  };
}

export function buildLedgerPdfDefinition({
  ledger,
  business,
  stateNames,
}: BuildLedgerPdfInput): TDocumentDefinitions {
  const supplierName = business.trade_name?.trim() || business.legal_name;
  const supplierAddr = formatBusinessAddress(business);
  const safeLogo = resolveSafeLogoDataUrl(business.logo_data_url);
  const periodLabel = `${ledger.from_date ? formatDate(ledger.from_date) : "Start"} to ${ledger.to_date ? formatDate(ledger.to_date) : "Present"}`;

  const body: TableCell[][] = [
    [
      ledgerHeaderCell("Date"),
      ledgerHeaderCell("Doc No."),
      ledgerHeaderCell("Particulars"),
      ledgerHeaderCell("Debit", "right"),
      ledgerHeaderCell("Credit", "right"),
      ledgerHeaderCell("Balance", "right"),
    ],
    [
      { text: ledger.from_date ? formatDate(ledger.from_date) : "Opening" },
      { text: "—" },
      { text: "Opening Balance", bold: true },
      { text: "—", alignment: "right" },
      { text: "—", alignment: "right" },
      {
        text: `${formatINR(ledger.period_opening_balance)} ${ledger.period_opening_balance_type.toUpperCase()}`,
        alignment: "right",
        bold: true,
      },
    ],
    ...ledger.lines.map((line): TableCell[] => [
      { text: formatDate(line.date) },
      { text: line.doc_number },
      { text: richPdfText(line.description) },
      {
        text: line.debit === "0.00" ? "—" : formatINR(line.debit),
        alignment: "right",
      },
      {
        text: line.credit === "0.00" ? "—" : formatINR(line.credit),
        alignment: "right",
      },
      {
        text: `${formatINR(line.running_balance)} ${line.running_balance_type.toUpperCase()}`,
        alignment: "right",
        bold: true,
      },
    ]),
    [
      { text: "", fillColor: "#EEF2F5" },
      { text: "", fillColor: "#EEF2F5" },
      { text: "Period Totals & Closing Balance", bold: true, fillColor: "#EEF2F5" },
      { text: formatINR(ledger.total_debits), bold: true, alignment: "right", fillColor: "#EEF2F5" },
      { text: formatINR(ledger.total_credits), bold: true, alignment: "right", fillColor: "#EEF2F5" },
      {
        text: `${formatINR(ledger.closing_balance)} ${ledger.closing_balance_type.toUpperCase()}`,
        bold: true,
        alignment: "right",
        fillColor: "#EEF2F5",
      },
    ],
  ];

  const content: Content[] = [
    {
      columns: [
        ...(safeLogo
          ? [{ image: safeLogo, fit: [44, 44] as [number, number], width: 48 }]
          : []),
        {
          stack: [
            {
              text: richPdfText(supplierName),
              bold: true,
              fontSize: 13,
              color: "#0F5E7A",
            },
            ...(supplierAddr
              ? [{ text: richPdfText(supplierAddr), fontSize: 8 }]
              : []),
            {
              text: `GSTIN: ${business.gstin ?? "Unregistered"} | ${formatStateWithCode(business.state_code, stateNames)}`,
              fontSize: 8,
            },
          ],
          width: "*",
        },
        {
          stack: [
            {
              text: "PARTY LEDGER STATEMENT",
              bold: true,
              fontSize: 12,
              color: "#0F5E7A",
              alignment: "right",
            },
            {
              text: `Period: ${periodLabel}`,
              fontSize: 8,
              alignment: "right",
            },
          ],
          width: 190,
        },
      ],
      columnGap: 10,
      margin: [0, 0, 0, 10],
    },
    {
      table: {
        widths: ["*", "auto"],
        body: [
          [
            {
              stack: [
                { text: "Account / Party", fontSize: 7.5, color: "#475569", bold: true },
                { text: richPdfText(ledger.party_name), fontSize: 10, bold: true },
                { text: `GSTIN: ${ledger.party_gstin ?? "Unregistered"}`, fontSize: 8 },
              ],
              margin: [4, 4, 4, 4],
            },
            {
              stack: [
                {
                  text: `Open Invoices Due: ${formatINR(ledger.open_invoices_due)}`,
                  fontSize: 8,
                  alignment: "right",
                },
                {
                  text: `Unallocated Advance: ${formatINR(ledger.unallocated_advance)}`,
                  fontSize: 8,
                  alignment: "right",
                },
                {
                  text: `Closing Balance: ${formatINR(ledger.closing_balance)} ${ledger.closing_balance_type.toUpperCase()}`,
                  fontSize: 9,
                  bold: true,
                  alignment: "right",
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
      margin: [0, 0, 0, 10],
    },
    {
      table: {
        headerRows: 1,
        widths: [58, 72, "*", 60, 60, 74],
        body,
      },
      layout: {
        hLineColor: () => "#D9E1E7",
        vLineColor: () => "#E2E8F0",
      },
    },
  ];

  return {
    pageSize: "A4",
    pageMargins: [28, 28, 28, 30],
    defaultStyle: {
      font: "NotoSans",
      fontSize: 8.5,
      color: "#0F172A",
    },
    content,
  };
}
