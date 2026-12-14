// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { Content, TDocumentDefinitions } from "pdfmake/interfaces";
import { renderCode128Svg } from "./code128";

export interface BarcodeLabelItem {
  name: string;
  sku?: string | null;
  barcode: string;
  price?: string | null;
}

const MAX_LABELS = 300;
const COLUMNS = 3;

interface PdfMakeClient {
  createPdf: (docDefinition: TDocumentDefinitions) => {
    getBuffer: () => Promise<Uint8Array>;
  };
  addFonts: (fonts: Record<string, unknown>) => void;
  addVirtualFileSystem?: (vfs: Record<string, string>) => void;
}

let fontsRegistered = false;

async function getPdfMakeClient(): Promise<PdfMakeClient> {
  const mod = (await import("pdfmake/build/pdfmake")) as unknown as {
    default?: PdfMakeClient;
  } & PdfMakeClient;
  const pdfMake =
    mod.default && typeof mod.default.createPdf === "function"
      ? mod.default
      : mod;
  if (!fontsRegistered) {
    const { getBundledPdfFonts } = await import("@/features/sales/pdf/fonts");
    const bundled = getBundledPdfFonts();
    if (typeof pdfMake.addVirtualFileSystem === "function") {
      pdfMake.addVirtualFileSystem(bundled.vfs);
    }
    pdfMake.addFonts(bundled.fonts);
    fontsRegistered = true;
  }
  return pdfMake;
}

function labelCell(item: BarcodeLabelItem): Content {
  const svg = renderCode128Svg(item.barcode, {
    moduleWidth: 1.4,
    height: 44,
    margin: 4,
  });
  const stack: Content[] = [
    {
      text: item.name.length > 40 ? `${item.name.slice(0, 38)}…` : item.name,
      bold: true,
      fontSize: 7.5,
    },
  ];
  if (item.sku) {
    stack.push({ text: `SKU ${item.sku}`, fontSize: 6.5, color: "#475569" });
  }
  stack.push({ svg, fit: [150, 46], alignment: "center", margin: [0, 3, 0, 1] });
  stack.push({
    text: item.barcode,
    fontSize: 7,
    alignment: "center",
    font: "NotoSans",
  });
  if (item.price) {
    stack.push({
      text: `₹ ${item.price}`,
      fontSize: 7.5,
      bold: true,
      alignment: "center",
    });
  }
  return { stack, margin: [2, 2, 2, 2] };
}

/**
 * Builds a 3-column A4 sheet of Code128 barcode labels. Each item is repeated
 * `copiesPerItem` times, capped at 300 labels to keep the job intentional.
 */
export async function generateBarcodeLabelsPdfBytes(
  items: readonly BarcodeLabelItem[],
  copiesPerItem: number,
): Promise<Uint8Array> {
  const copies = Math.max(1, Math.floor(copiesPerItem));
  const labels: BarcodeLabelItem[] = [];
  for (const item of items) {
    for (let i = 0; i < copies; i += 1) {
      labels.push(item);
      if (labels.length >= MAX_LABELS) break;
    }
    if (labels.length >= MAX_LABELS) break;
  }
  if (labels.length === 0) {
    throw new Error("Add at least one item with a barcode to print labels.");
  }

  const rows: Content[][] = [];
  for (let i = 0; i < labels.length; i += COLUMNS) {
    const row: Content[] = labels
      .slice(i, i + COLUMNS)
      .map((item) => labelCell(item));
    while (row.length < COLUMNS) row.push({ text: "" });
    rows.push(row);
  }

  const docDefinition: TDocumentDefinitions = {
    pageSize: "A4",
    pageMargins: [18, 18, 18, 18],
    defaultStyle: { font: "NotoSans", fontSize: 8, color: "#0F172A" },
    content: [
      {
        text: "Barcode labels",
        fontSize: 12,
        bold: true,
        margin: [0, 0, 0, 8],
      },
      {
        table: {
          widths: ["*", "*", "*"],
          body: rows,
        },
        layout: {
          hLineColor: () => "#CBD5E1",
          vLineColor: () => "#CBD5E1",
          hLineWidth: () => 0.5,
          vLineWidth: () => 0.5,
        },
      },
    ],
  };

  const pdfMake = await getPdfMakeClient();
  const buffer = await pdfMake.createPdf(docDefinition).getBuffer();
  return new Uint8Array(buffer);
}
