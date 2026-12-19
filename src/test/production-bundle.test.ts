// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, it } from "vitest";

const projectRoot = process.cwd();
const viteBin = join(projectRoot, "node_modules", "vite", "bin", "vite.js");

function listJsFiles(directory: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(directory)) {
    const fullPath = join(directory, entry);
    if (statSync(fullPath).isDirectory()) {
      files.push(...listJsFiles(fullPath));
    } else if (/\.(?:js|mjs)$/.test(entry)) {
      files.push(fullPath);
    }
  }
  return files;
}

it(
  "drops every developer-only string and command from the production bundle",
  () => {
    const outDir = mkdtempSync(join(tmpdir(), "billify-prod-bundle-"));
    try {
      const result = spawnSync(
        process.execPath,
        [viteBin, "build", "--outDir", outDir, "--emptyOutDir"],
        {
          cwd: projectRoot,
          env: {
            ...process.env,
            BILLIFY_BUILD_CHANNEL: "production",
          },
          encoding: "utf8",
          timeout: 150_000,
        },
      );
      expect(result.status, `${result.stdout}\n${result.stderr}`).toBe(0);
      const assetsDir = join(outDir, "assets");
      expect(existsSync(assetsDir)).toBe(true);
      const jsFiles = listJsFiles(assetsDir);
      expect(jsFiles.length).toBeGreaterThan(0);
      const bundle = jsFiles.map((file) => readFileSync(file, "utf8")).join("\n");
      const forbidden = [
        "Edition: Free / Cloud",
        "edition_set",
        "wally_set_developer_mode",
        "update_set_endpoint_override",
        "update_get_endpoint_override",
        "Build: dev",
        "BILLIFY_DEV",
        "__BILLIFY_DEV__",
      ];
      for (const needle of forbidden) {
        expect(bundle.includes(needle), `production bundle contains ${needle}`).toBe(
          false,
        );
      }
    } finally {
      rmSync(outDir, { recursive: true, force: true });
    }
  },
  180_000,
);
