// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import notoSansRegularDataUrl from "@/assets/fonts/NotoSans-Regular.ttf?inline";
import notoSansBoldDataUrl from "@/assets/fonts/NotoSans-Bold.ttf?inline";
import notoSansItalicDataUrl from "@/assets/fonts/NotoSans-Italic.ttf?inline";
import notoDevanagariRegularDataUrl from "@/assets/fonts/NotoSansDevanagari-Regular.ttf?inline";
import notoDevanagariBoldDataUrl from "@/assets/fonts/NotoSansDevanagari-Bold.ttf?inline";

export interface BundledFontVfs {
  vfs: Record<string, string>;
  fonts: Record<
    string,
    {
      normal: string;
      bold: string;
      italics: string;
      bolditalics: string;
    }
  >;
}

function stripDataUrlPrefix(dataUrl: string): string {
  const commaIdx = dataUrl.indexOf(",");
  return commaIdx >= 0 ? dataUrl.slice(commaIdx + 1) : dataUrl;
}

export function getBundledPdfFonts(): BundledFontVfs {
  return {
    vfs: {
      "NotoSans-Regular.ttf": stripDataUrlPrefix(notoSansRegularDataUrl),
      "NotoSans-Bold.ttf": stripDataUrlPrefix(notoSansBoldDataUrl),
      "NotoSans-Italic.ttf": stripDataUrlPrefix(notoSansItalicDataUrl),
      "NotoSansDevanagari-Regular.ttf": stripDataUrlPrefix(
        notoDevanagariRegularDataUrl,
      ),
      "NotoSansDevanagari-Bold.ttf": stripDataUrlPrefix(
        notoDevanagariBoldDataUrl,
      ),
    },
    fonts: {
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
    },
  };
}
