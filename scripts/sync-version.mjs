// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// Single source of truth for the app version: syncs package.json,
// src-tauri/tauri.conf.json (version + bundle.android.versionCode) and
// src-tauri/Cargo.toml ([package] version). Formatting and line endings are
// preserved as far as practical.
/* global process */

import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { androidVersionCode, validateSemver } from "./release-manifest.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..");

const PACKAGE_JSON = path.join(repoRoot, "package.json");
const PACKAGE_LOCK = path.join(repoRoot, "package-lock.json");
const TAURI_CONF = path.join(repoRoot, "src-tauri", "tauri.conf.json");
const CARGO_TOML = path.join(repoRoot, "src-tauri", "Cargo.toml");

function parseArgs(argv) {
  const args = { version: null, androidCode: null, help: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      args.help = true;
    } else if (arg === "--version" || arg === "-v") {
      args.version = argv[i + 1];
      i += 1;
    } else if (arg === "--android-code") {
      args.androidCode = argv[++i];
      if (!/^\d+$/.test(args.androidCode ?? "")) {
        throw new Error("--android-code requires a positive integer");
      }
    } else if (arg.startsWith("--version=")) {
      args.version = arg.slice("--version=".length);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }
  return args;
}

function readUtf8(filePath) {
  return readFileSync(filePath, "utf8").replace(/^\uFEFF/, "");
}

function writeUtf8(filePath, text) {
  writeFileSync(filePath, text, "utf8");
}

function syncPackageJson(version) {
  const original = readUtf8(PACKAGE_JSON);
  const data = JSON.parse(original);
  const previous = data.version;
  // Replace only the top-level version field so the rest of the file keeps
  // its exact formatting.
  const versionRe = /^(\s*"version"\s*:\s*")([^"]*)(")/m;
  if (!versionRe.test(original)) {
    throw new Error('package.json: could not find a top-level "version" field');
  }
  const next = original.replace(versionRe, `$1${version}$3`);
  JSON.parse(next);
  if (next !== original) writeUtf8(PACKAGE_JSON, next);
  return previous;
}

function syncPackageLock(version) {
  const original = readUtf8(PACKAGE_LOCK);
  const next = original.replace(
    /^(\{\s*"name":\s*"[^"]+",\s*"version":\s*")[^"]+("[\s\S]*?"packages":\s*\{\s*"":\s*\{\s*"name":\s*"[^"]+",\s*"version":\s*")[^"]+/,
    (_, root, workspace) => `${root}${version}${workspace}${version}`,
  );
  const lock = JSON.parse(next);
  if (lock.version !== version || lock.packages?.[""]?.version !== version) {
    throw new Error("package-lock.json: could not sync the root versions");
  }
  if (next !== original) writeUtf8(PACKAGE_LOCK, next);
}

function detectIndent(text) {
  const match = text.match(/^([ \t]+)"/m);
  return match ? match[1] : "  ";
}

function syncTauriConf(version, versionCode) {
  const original = readUtf8(TAURI_CONF);
  const data = JSON.parse(original);
  const previousVersion = data.version;
  const hadAndroid = Boolean(
    data.bundle &&
    data.bundle.android &&
    typeof data.bundle.android === "object" &&
    !Array.isArray(data.bundle.android),
  );
  const previousVersionCode = hadAndroid
    ? data.bundle.android.versionCode
    : undefined;

  data.version = version;
  if (!data.bundle || typeof data.bundle !== "object") data.bundle = {};
  if (!hadAndroid) data.bundle.android = {};
  data.bundle.android.versionCode = versionCode;

  const trailingNewline = /\r?\n$/.test(original);
  const indent = detectIndent(original);
  const eol = original.includes("\r\n") ? "\r\n" : "\n";
  let next = JSON.stringify(data, null, indent);
  if (eol === "\r\n") next = next.replace(/\n/g, "\r\n");
  if (trailingNewline) next += eol;
  if (next !== original) writeUtf8(TAURI_CONF, next);
  return { previousVersion, previousVersionCode, hadAndroid };
}

function syncCargoToml(version) {
  const original = readUtf8(CARGO_TOML);
  const eol = original.includes("\r\n") ? "\r\n" : "\n";
  const lines = original.split(/\r?\n/);
  let inPackage = false;
  let replaced = false;
  let previous = null;
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const header = line.match(/^\s*\[([^\]]+)\]\s*(?:#.*)?$/);
    if (header) {
      inPackage = header[1].trim() === "package";
      continue;
    }
    if (!inPackage) continue;
    const versionLine = line.match(/^(\s*version\s*=\s*")([^"]*)(".*)$/);
    if (versionLine) {
      previous = versionLine[2];
      lines[i] = `${versionLine[1]}${version}${versionLine[3]}`;
      replaced = true;
      break;
    }
  }
  if (!replaced) {
    throw new Error(
      "src-tauri/Cargo.toml: could not find version under [package]",
    );
  }
  const next = lines.join(eol);
  if (next !== original) writeUtf8(CARGO_TOML, next);
  return previous;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.help) {
    process.stdout.write(
      "Usage: node scripts/sync-version.mjs [--version X.Y.Z] [--android-code N]\n" +
        "Without --version the version is read from package.json.\n",
    );
    return;
  }

  let version = args.version;
  if (version === null || version === undefined) {
    version = JSON.parse(readUtf8(PACKAGE_JSON)).version;
  }
  version = String(version).trim();
  if (!validateSemver(version)) {
    throw new Error(`Invalid version "${version}": expected semver X.Y.Z`);
  }
  const currentTauri = JSON.parse(readUtf8(TAURI_CONF));
  const currentCode = currentTauri.bundle?.android?.versionCode ?? 0;
  const versionCode =
    args.androidCode !== null
      ? Number(args.androidCode)
      : currentTauri.version === version && currentCode > 0
        ? currentCode
        : Math.max(androidVersionCode(version), currentCode + 1);
  if (
    !Number.isInteger(versionCode) ||
    versionCode < 1 ||
    versionCode > 2100000000
  ) {
    throw new Error("Android versionCode must be between 1 and 2100000000");
  }

  syncPackageLock(version);
  const packagePrevious = syncPackageJson(version);
  const tauri = syncTauriConf(version, versionCode);
  const cargoPrevious = syncCargoToml(version);

  process.stdout.write(
    `sync-version: ${version} (Android versionCode ${versionCode})\n`,
  );
  process.stdout.write(
    `  package.json: ${packagePrevious === version ? `${version} (unchanged)` : `${packagePrevious} -> ${version}`}\n`,
  );
  const versionNote =
    tauri.previousVersion === version
      ? `${version} (unchanged)`
      : `${tauri.previousVersion} -> ${version}`;
  const codeNote = tauri.hadAndroid
    ? tauri.previousVersionCode === versionCode
      ? `${versionCode} (unchanged)`
      : `${String(tauri.previousVersionCode)} -> ${versionCode}`
    : `added ${versionCode}`;
  process.stdout.write(
    `  src-tauri/tauri.conf.json: version ${versionNote}; bundle.android.versionCode ${codeNote}\n`,
  );
  process.stdout.write(
    `  src-tauri/Cargo.toml: ${cargoPrevious === version ? `${version} (unchanged)` : `${cargoPrevious} -> ${version}`}\n`,
  );
}

try {
  main();
} catch (error) {
  process.stderr.write(`sync-version: ${error.message}\n`);
  process.exitCode = 1;
}
