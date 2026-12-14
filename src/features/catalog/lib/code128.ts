// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

/**
 * Minimal Code 128B encoder. Produces the alternating bar/space run widths and
 * a vector SVG, so barcode labels stay offline with no extra dependency.
 *
 * Code 128B covers printable ASCII (32–126). Each symbol is 11 modules wide,
 * the stop pattern is 13 modules. The checksum is the weighted sum of the start
 * value plus each data value scaled by its position, modulo 103.
 */

// Widths of the 107 Code128 patterns (values 0–106), 6 elements each.
const PATTERNS: readonly string[] = [
  "212222", "222122", "222221", "121223", "121322", "131222", "122213",
  "122312", "132212", "221213", "221312", "231212", "112232", "122132",
  "122231", "113222", "123122", "123221", "223211", "221132", "221231",
  "213212", "223112", "312131", "311222", "321122", "321221", "312212",
  "322112", "322211", "212123", "212321", "232121", "111323", "131123",
  "131321", "112313", "132113", "132311", "211313", "231113", "231311",
  "112133", "112331", "132131", "113123", "113321", "133121", "313121",
  "211331", "231131", "213113", "213311", "213131", "311123", "311321",
  "331121", "312113", "312311", "332111", "314111", "221411", "431111",
  "111224", "111422", "121124", "121421", "141122", "141221", "112214",
  "112412", "122114", "122411", "142112", "142211", "241211", "221114",
  "413111", "241112", "134111", "111242", "121142", "121241", "114212",
  "124112", "124211", "411212", "421112", "421211", "212141", "214121",
  "412121", "111143", "111341", "131141", "114113", "114311", "411113",
  "411311", "113141", "114131", "311141", "411131", "211412", "211214",
  "211232", "2331112",
];

const START_B = 104;

/** Encodes printable ASCII into Code128B symbol values (start, data, checksum, stop). */
export function code128Values(value: string): number[] {
  if (value.length === 0) {
    throw new Error("Barcode value is empty.");
  }
  const data: number[] = [];
  for (const ch of value) {
    const code = ch.charCodeAt(0);
    if (code < 32 || code > 126) {
      throw new Error("Barcode contains characters outside printable ASCII.");
    }
    data.push(code - 32);
  }
  let checksum = START_B;
  data.forEach((symbol, index) => {
    checksum += symbol * (index + 1);
  });
  checksum %= 103;
  return [START_B, ...data, checksum, 106];
}

/** Returns the module widths for the given value (bars/spaces alternate). */
export function code128Modules(value: string): number[] {
  const modules: number[] = [];
  for (const symbol of code128Values(value)) {
    const pattern = PATTERNS[symbol];
    for (const digit of pattern) {
      modules.push(digit.charCodeAt(0) - 48);
    }
  }
  return modules;
}

export interface BarcodeSvgOptions {
  /** Width of one module in pixels. */
  moduleWidth?: number;
  /** Bar height in pixels. */
  height?: number;
  /** Quiet-zone margin in pixels. */
  margin?: number;
}

/** Renders the barcode as an inline SVG string (no canvas, no network). */
export function renderCode128Svg(
  value: string,
  { moduleWidth = 2, height = 60, margin = 8 }: BarcodeSvgOptions = {},
): string {
  const modules = code128Modules(value);
  const bars: string[] = [];
  let x = margin;
  let isBar = true;
  for (const width of modules) {
    const w = width * moduleWidth;
    if (isBar) {
      bars.push(
        `<rect x="${x}" y="${margin}" width="${w}" height="${height}" />`,
      );
    }
    x += w;
    isBar = !isBar;
  }
  const totalWidth = x + margin;
  const totalHeight = height + margin * 2;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${totalWidth}" height="${totalHeight}" viewBox="0 0 ${totalWidth} ${totalHeight}"><g fill="#000">${bars.join("")}</g></svg>`;
}
