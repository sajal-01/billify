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
import { join, relative } from "node:path";
import { gunzipSync } from "node:zlib";
import type { Manifest } from "vite";
import { expect, it } from "vitest";

const projectRoot = process.cwd();
const viteBin = join(projectRoot, "node_modules", "vite", "bin", "vite.js");

function listFiles(directory: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(directory)) {
    const fullPath = join(directory, entry);
    if (statSync(fullPath).isDirectory()) {
      files.push(...listFiles(fullPath));
    } else {
      files.push(fullPath);
    }
  }
  return files;
}

function checkReleaseBudgets(outDir: string) {
  const manifest = JSON.parse(
    readFileSync(join(outDir, ".vite/manifest.json"), "utf8"),
  ) as Manifest;
  function staticImports(entry: string): Set<string> {
    const seen = new Set<string>();
    function visit(key: string) {
      if (seen.has(key)) return;
      seen.add(key);
      for (const dependency of manifest[key].imports ?? []) visit(dependency);
    }
    visit(entry);
    return seen;
  }
  const initial = staticImports("index.html");
  const initialBytes = [...initial].reduce(
    (sum, key) => sum + statSync(join(outDir, manifest[key].file)).size,
    0,
  );
  expect(
    initialBytes,
    "entry and all statically imported JavaScript",
  ).toBeLessThan(1_150_000);

  const pdfEngine = "src/features/sales/pdf/pdf-engine.ts";
  for (const key of [
    pdfEngine,
    "src/features/sales/pdf/fonts.ts",
    "src/features/wally/lib/chat-sdk.ts",
    "src/features/reports/pages/ReportsPage.tsx",
    "src/features/sales/pages/SalesPage.tsx",
    "src/features/settings/pages/SettingsPage.tsx",
  ]) {
    expect(manifest[key]?.isDynamicEntry, key).toBe(true);
    expect(initial.has(key), `${key} should not load at startup`).toBe(false);
  }

  const pdfDependencies = staticImports(pdfEngine);
  for (const name of ["pdf-fontkit", "pdf-kit"]) {
    const key = [...pdfDependencies].find((key) => manifest[key].name === name);
    expect(key, `separate ${name} chunk`).toBeDefined();
    if (key) {
      expect(initial.has(key), `${name} should not load at startup`).toBe(
        false,
      );
      expect(
        staticImports(key).has(pdfEngine),
        `${name} must initialize before the PDF engine`,
      ).toBe(false);
    }
  }
  for (const file of listFiles(outDir)) {
    expect(statSync(file).size, relative(outDir, file)).toBeLessThanOrEqual(
      500_000,
    );
  }
  const emitted = readdirSync(join(outDir, "assets"));
  for (const name of [
    "NotoSans-Regular",
    "NotoSans-Bold",
    "NotoSans-Italic",
    "NotoSansDevanagari-Regular",
    "NotoSansDevanagari-Bold",
  ]) {
    const matches = emitted.filter((file) => file.startsWith(`${name}-`));
    expect(matches, `one binary asset for ${name}`).toHaveLength(1);
    const file = matches[0];
    const stored = readFileSync(join(outDir, "assets", file));
    const asset = file.endsWith(".ttfgz") ? gunzipSync(stored) : stored;
    const source = readFileSync(
      join(projectRoot, "src/assets/fonts", `${name}.ttf`),
    );
    expect(file.endsWith(source.byteLength > 500_000 ? ".ttfgz" : ".ttf")).toBe(
      true,
    );
    expect(asset.equals(source), `${name} is byte-for-byte unchanged`).toBe(
      true,
    );
  }
}

it.each(["development", "production", "release"])(
  "includes only the expected features in the %s bundle on the dev update feed",
  (appEnv) => {
    const outDir = mkdtempSync(join(tmpdir(), `gintee-${appEnv}-bundle-`));
    try {
      const result = spawnSync(
        process.execPath,
        [
          viteBin,
          "build",
          "--outDir",
          outDir,
          "--emptyOutDir",
          ...(appEnv === "release" ? ["--manifest"] : []),
        ],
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
      const jsFiles = listFiles(assetsDir).filter((file) =>
        /\.(?:js|mjs)$/.test(file),
      );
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
        checkReleaseBudgets(outDir);
        expect(readdirSync(outDir).sort()).toEqual([
          ".vite",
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
        for (const logo of readdirSync(join(outDir, "logo")).filter((file) =>
          file.endsWith(".png"),
        )) {
          expect(statSync(join(outDir, "logo", logo)).size, logo).toBeLessThan(
            100_000,
          );
        }
      }
    } finally {
      rmSync(outDir, { recursive: true, force: true });
    }
  },
  180_000,
);
