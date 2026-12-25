// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { readFileSync } from "node:fs";
import { basename } from "node:path";
import { gzipSync } from "node:zlib";
import type { Plugin } from "vite";

/** Provide the shims supplied by pdfmake's upstream browser build. */
export function pdfMakeShims(target: "browser" | "node" = "browser"): Plugin {
  return {
    name: "gintee-pdfmake-shims",
    transform(code, id) {
      if (
        target === "browser" &&
        /node_modules[\\/]pdfmake[\\/]src[\\/](?:DocumentContext|ElementWriter)\.js$/.test(
          id,
        )
      ) {
        return code.replace("from 'events'", 'from "events/events.js"');
      }
      if (
        !/node_modules[\\/]pdfmake[\\/]src[\\/](?:DocPreprocessor|OutputDocument|PDFDocument|virtual-fs)\.js$/.test(
          id,
        )
      )
        return;
      const dirname = id.endsWith("virtual-fs.js")
        ? 'const __dirname = "/";\n'
        : "";
      // Vitest's Node PDFKit emits native stream chunks, but PDF images are
      // parsed in the jsdom realm and need the browser-compatible byte views.
      const bufferModule =
        target === "node" && id.endsWith("OutputDocument.js")
          ? "node:buffer"
          : "buffer/index.js";
      return `import { Buffer } from ${JSON.stringify(bufferModule)};\n${dirname}${code}`;
    },
  };
}

/** Package oversized TTFs losslessly without storing generated binaries in the repo. */
export function gzipPdfFonts(): Plugin {
  const suffix = "?gzip-pdf-font";
  let building = false;
  return {
    name: "gintee-gzip-pdf-fonts",
    enforce: "pre",
    configResolved(config) {
      building = config.command === "build";
    },
    load(id) {
      if (!id.endsWith(`.ttf${suffix}`)) return;
      const path = id.slice(0, -suffix.length);
      if (!building) {
        return `export { default as url } from ${JSON.stringify(`${path}?url`)}; export const gzip = false;`;
      }
      this.addWatchFile(path);
      const font = this.emitFile({
        type: "asset",
        // This is a payload, not an HTTP Content-Encoding sidecar.
        name: `${basename(path, ".ttf")}.ttfgz`,
        source: gzipSync(readFileSync(path)),
      });
      return `export const url = import.meta.ROLLUP_FILE_URL_${font}; export const gzip = true;`;
    },
  };
}
