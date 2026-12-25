// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { TFontDictionary } from "pdfmake/interfaces";
import PdfMakeBase from "pdfmake/src/base.js";
import OutputDocument from "pdfmake/src/OutputDocument.js";

// Gintee only consumes PDF bytes. Skip pdfmake's prebundled browser wrapper,
// which also includes download/print helpers and prevents dependency splitting.
class PdfEngine extends PdfMakeBase {
  // The base engine reads this policy after checking embedded data and virtual files.
  protected override localAccessPolicy = () => false;

  protected override _transformToDocument(pdf: Promise<unknown>) {
    return new OutputDocument(pdf);
  }
}

export function createPdfEngine(
  files: Record<string, Uint8Array>,
  fonts: TFontDictionary,
) {
  const engine = new PdfEngine();
  engine.setUrlAccessPolicy(() => false);
  for (const [name, bytes] of Object.entries(files)) {
    engine.sharedVirtualfs.writeFileSync(name, bytes);
  }
  engine.addFonts(fonts);
  return engine;
}
