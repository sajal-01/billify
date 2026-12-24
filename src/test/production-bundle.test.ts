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

it.each(["development", "production", "release"])(
  "includes only the expected features in the %s bundle on the dev update feed",
  (appEnv) => {
    const outDir = mkdtempSync(join(tmpdir(), `gintee-${appEnv}-bundle-`));
    try {
      const result = spawnSync(
        process.execPath,
        [viteBin, "build", "--outDir", outDir, "--emptyOutDir"],
        {
          cwd: projectRoot,
          env: {
            ...process.env,
            NODE_ENV: "production",
            APP_ENV: appEnv,
            BILLIFY_BUILD_CHANNEL: "dev",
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
      const bundle = jsFiles
        .map((file) => readFileSync(file, "utf8"))
        .join("\n");
      const devOnly = [
        "Edition: Free / Cloud",
        "edition_set",
        "wally_set_developer_mode",
        "update_set_endpoint_override",
        "update_get_endpoint_override",
        "DEMO-1042",
        "Send new notification",
        "Show test notification",
        "This notification was sent from the Notifications page.",
      ];
      for (const needle of devOnly) {
        expect(bundle.includes(needle), `${appEnv} bundle: ${needle}`).toBe(
          appEnv === "development",
        );
      }
      expect(bundle.includes("__BILLIFY_DEV__"), "unresolved build flag").toBe(
        false,
      );
      expect(existsSync(join(outDir, "logo/gintee-splash.svg"))).toBe(true);
      expect(existsSync(join(outDir, "font-licenses.txt"))).toBe(true);
      expect(bundle.includes("search_support_docs"), "support search IPC").toBe(
        appEnv !== "release",
      );
      expect(
        bundle.includes("open_support_doc"),
        "open support article IPC",
      ).toBe(appEnv !== "release");
      expect(bundle.includes("send_support_ticket"), "support ticket IPC").toBe(
        true,
      );
      if (appEnv === "release") {
        expect(
          bundle.includes("Search documentation"),
          "support search UI",
        ).toBe(false);
        expect(bundle.includes("vitest"), "test runner code").toBe(false);
        expect(readdirSync(outDir).sort()).toEqual([
          "assets",
          "font-licenses.txt",
          "gintee-icon.png",
          "index.html",
          "logo",
          "startup-splash.css",
          "startup-splash.js",
        ]);
        expect(readdirSync(join(outDir, "logo")).sort()).toEqual([
          "gintee-dark-bg.png",
          "gintee-dark-nobg.png",
          "gintee-light-bg.png",
          "gintee-light-nobg.png",
          "gintee-splash.svg",
        ]);
      }
    } finally {
      rmSync(outDir, { recursive: true, force: true });
    }
  },
  180_000,
);
