// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { TFontDictionary } from "pdfmake/interfaces";
import * as notoSansRegular from "@/assets/fonts/NotoSans-Regular.ttf?gzip-pdf-font";
import * as notoSansBold from "@/assets/fonts/NotoSans-Bold.ttf?gzip-pdf-font";
import * as notoSansItalic from "@/assets/fonts/NotoSans-Italic.ttf?gzip-pdf-font";
import notoDevanagariRegular from "@/assets/fonts/NotoSansDevanagari-Regular.ttf?url";
import notoDevanagariBold from "@/assets/fonts/NotoSansDevanagari-Bold.ttf?url";

const fontUrls = {
  "NotoSans-Regular.ttf": notoSansRegular,
  "NotoSans-Bold.ttf": notoSansBold,
  "NotoSans-Italic.ttf": notoSansItalic,
  "NotoSansDevanagari-Regular.ttf": { url: notoDevanagariRegular, gzip: false },
  "NotoSansDevanagari-Bold.ttf": { url: notoDevanagariBold, gzip: false },
};

export const pdfFonts = {
  NotoSans: {
    normal: "NotoSans-Regular.ttf",
    bold: "NotoSans-Bold.ttf",
    italics: "NotoSans-Italic.ttf",
    bolditalics: "NotoSans-Bold.ttf",
  },
  NotoSansDevanagari: {
    normal: "NotoSansDevanagari-Regular.ttf",
    bold: "NotoSansDevanagari-Bold.ttf",
    italics: "NotoSansDevanagari-Regular.ttf",
    bolditalics: "NotoSansDevanagari-Bold.ttf",
  },
} satisfies TFontDictionary;

export async function loadPdfFontFiles(): Promise<Record<string, Uint8Array>> {
  // These URLs are bundled with the app; PDF generation needs no internet access.
  const files = await Promise.all(
    Object.entries(fontUrls).map(async ([name, { url, gzip }]) => {
      const response = await fetch(url);
      if (!response.ok) {
        throw new Error(
          `Unable to load bundled PDF font ${name} (${response.status}).`,
        );
      }
      if (!response.body)
        throw new Error(`Bundled PDF font ${name} has no body.`);
      const data = gzip
        ? new Response(
            response.body.pipeThrough(new DecompressionStream("gzip")),
          )
        : response;
      return [name, new Uint8Array(await data.arrayBuffer())] as const;
    }),
  );
  return Object.fromEntries(files);
}
