// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { TFontDictionary, TVirtualFileSystem } from "pdfmake/interfaces";
import notoSansRegular from "@/assets/fonts/NotoSans-Regular.ttf?url";
import notoSansBold from "@/assets/fonts/NotoSans-Bold.ttf?url";
import notoSansItalic from "@/assets/fonts/NotoSans-Italic.ttf?url";
import notoDevanagariRegular from "@/assets/fonts/NotoSansDevanagari-Regular.ttf?url";
import notoDevanagariBold from "@/assets/fonts/NotoSansDevanagari-Bold.ttf?url";

const fontUrls = {
  "NotoSans-Regular.ttf": notoSansRegular,
  "NotoSans-Bold.ttf": notoSansBold,
  "NotoSans-Italic.ttf": notoSansItalic,
  "NotoSansDevanagari-Regular.ttf": notoDevanagariRegular,
  "NotoSansDevanagari-Bold.ttf": notoDevanagariBold,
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

export async function loadPdfFontFiles(): Promise<TVirtualFileSystem> {
  // These URLs are bundled with the app; PDF generation needs no internet access.
  const files = await Promise.all(
    Object.entries(fontUrls).map(async ([name, url]) => {
      const response = await fetch(url);
      if (!response.ok) {
        throw new Error(
          `Unable to load bundled PDF font ${name} (${response.status}).`,
        );
      }
      return [
        name,
        { data: new Uint8Array(await response.arrayBuffer()) },
      ] as const;
    }),
  );
  return Object.fromEntries(files);
}
