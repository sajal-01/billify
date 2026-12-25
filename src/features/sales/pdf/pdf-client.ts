// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { TDocumentDefinitions } from "pdfmake/interfaces";

async function loadPdfClient() {
  const [{ createPdfEngine }, { files, pdfFonts }] = await Promise.all([
    import("./pdf-engine"),
    import("./fonts").then(async ({ loadPdfFontFiles, pdfFonts }) => ({
      files: await loadPdfFontFiles(),
      pdfFonts,
    })),
  ]);
  return createPdfEngine(files, pdfFonts);
}

let client: ReturnType<typeof loadPdfClient> | undefined;

export async function renderDocDefinitionToBytes(
  docDefinition: TDocumentDefinitions,
): Promise<Uint8Array> {
  client ??= loadPdfClient().catch((error: unknown) => {
    // Let a later export retry if loading a local asset failed.
    client = undefined;
    throw error;
  });
  const pdfMake = await client;
  return new Uint8Array(await pdfMake.createPdf(docDefinition).getBuffer());
}
