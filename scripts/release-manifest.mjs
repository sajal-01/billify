// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// Pure generator and validator for the Tauri static updater manifest plus the
// Billify metadata block. No secrets are accepted or emitted here: only the
// explicit fields below are copied into the output object.
/* global process, URL */

import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

export const CHANNELS = Object.freeze(["dev", "production"]);
export const UPDATE_FLAGS = Object.freeze([
  "essential",
  "auto",
  "bugfix",
  "feature",
]);
export const MANIFEST_KIND = "full";

const TITLE_MAX = 120;
const DESCRIPTION_MAX = 600;
const ANDROID_VERSION_CODE_MAX = 2100000000;

// Strict semver 2.0.0: MAJOR.MINOR.PATCH with optional prerelease/build.
const SEMVER_RE =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
const SHA256_RE = /^[0-9a-fA-F]{64}$/;

/**
 * Returns true when the value is a valid semver 2.0.0 version string.
 * @param {unknown} version
 * @returns {boolean}
 */
export function validateSemver(version) {
  return typeof version === "string" && SEMVER_RE.test(version);
}

/**
 * Derives the Android versionCode from a semver version:
 * major * 10000 + minor * 100 + patch (for example 1.2.3 => 10203).
 * @param {string} version
 * @returns {number}
 */
export function androidVersionCode(version) {
  if (!validateSemver(version)) {
    throw new Error(
      `Invalid version "${String(version)}": expected semver X.Y.Z`,
    );
  }
  const core = version.split(/[-+]/, 1)[0];
  const parts = core.split(".").map((part) => Number(part));
  const [major, minor, patch] = parts;
  if (minor > 99 || patch > 99) {
    throw new Error(
      `Invalid version "${version}": minor and patch must be 0..99 so the Android versionCode stays unique`,
    );
  }
  const code = major * 10000 + minor * 100 + patch;
  if (!Number.isSafeInteger(code) || code > ANDROID_VERSION_CODE_MAX) {
    throw new Error(
      `Invalid version "${version}": Android versionCode ${code} exceeds ${ANDROID_VERSION_CODE_MAX}`,
    );
  }
  return code;
}

/**
 * Normalizes an update flag. Unknown or missing values fall back to "feature"
 * (notify only), matching the Rust policy.
 * @param {unknown} value
 * @returns {"essential" | "auto" | "bugfix" | "feature"}
 */
export function flagFor(value) {
  const normalized =
    typeof value === "string" ? value.trim().toLowerCase() : "";
  return UPDATE_FLAGS.includes(normalized) ? normalized : "feature";
}

function normalizeText(
  value,
  fieldName,
  { max, min = 1, allowEmpty = false } = {},
) {
  if (value === undefined || value === null) {
    if (allowEmpty) return "";
    throw new Error(`${fieldName} is required`);
  }
  if (typeof value !== "string") {
    throw new Error(`${fieldName} must be a string`);
  }
  // Strip/normalize CRLF (and lone CR) so notes and descriptions render the
  // same on every platform.
  const normalized = value.replace(/\r\n?/g, "\n").trim();
  if (!allowEmpty && normalized.length < min) {
    throw new Error(`${fieldName} must be at least ${min} character(s)`);
  }
  if (max !== undefined && normalized.length > max) {
    throw new Error(
      `${fieldName} must be at most ${max} characters (got ${normalized.length})`,
    );
  }
  return normalized;
}

function assertHttpsUrl(value, fieldName) {
  if (typeof value !== "string" || value.trim() === "") {
    throw new Error(`${fieldName} is required`);
  }
  const raw = value.trim();
  let parsed;
  try {
    parsed = new URL(raw);
  } catch {
    throw new Error(`${fieldName} must be a valid URL`);
  }
  if (parsed.protocol !== "https:") {
    throw new Error(`${fieldName} must use https`);
  }
  if (parsed.username || parsed.password) {
    throw new Error(`${fieldName} must not contain credentials`);
  }
  return raw;
}

function assertNonEmptyString(value, fieldName) {
  if (typeof value !== "string" || value.trim() === "") {
    throw new Error(`${fieldName} is required`);
  }
  return value.trim();
}

function assertPositiveSize(value, fieldName) {
  if (typeof value !== "number" || !Number.isInteger(value) || value <= 0) {
    throw new Error(`${fieldName} must be a positive integer number of bytes`);
  }
  return value;
}

function assertSha256(value, fieldName) {
  if (typeof value !== "string" || !SHA256_RE.test(value.trim())) {
    throw new Error(`${fieldName} must be a 64-character hex SHA-256 digest`);
  }
  return value.trim().toLowerCase();
}

function normalizeI18n(value) {
  if (value === undefined || value === null) return {};
  if (typeof value !== "object" || Array.isArray(value)) {
    throw new Error("i18n must be an object keyed by language code");
  }
  const out = {};
  for (const [lang, entry] of Object.entries(value)) {
    if (!/^[A-Za-z][A-Za-z0-9-]*$/.test(lang)) {
      throw new Error(`i18n language code "${lang}" is invalid`);
    }
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) {
      throw new Error(
        `i18n.${lang} must be an object with title and description`,
      );
    }
    out[lang] = {
      title: normalizeText(entry.title, `i18n.${lang}.title`, {
        max: TITLE_MAX,
      }),
      description: normalizeText(
        entry.description,
        `i18n.${lang}.description`,
        { max: DESCRIPTION_MAX },
      ),
    };
  }
  return out;
}

/**
 * Builds the static Tauri updater manifest with the Billify metadata block.
 * Throws on invalid input. Optional fields (min_supported_version, android)
 * are omitted when not provided. Unknown input keys are ignored so secrets
 * or stray data never reach the manifest.
 *
 * @param {object} input
 * @returns {object}
 */
export function buildManifest(input) {
  if (!input || typeof input !== "object" || Array.isArray(input)) {
    throw new Error("Manifest input must be an object");
  }
  const {
    version,
    channel,
    flag,
    title,
    description,
    notes,
    pubDate,
    windowsUrl,
    windowsSignature,
    windowsSize,
    androidUrl,
    androidSignature,
    androidSha256,
    androidSize,
    androidVersionCode: inputAndroidVersionCode,
    minSupportedVersion,
    i18n,
  } = input;

  if (!validateSemver(version)) {
    throw new Error(
      `Invalid version "${String(version)}": expected semver X.Y.Z`,
    );
  }
  if (!CHANNELS.includes(channel)) {
    throw new Error(
      `Invalid channel "${String(channel)}": expected "dev" or "production"`,
    );
  }

  const normalizedFlag = flagFor(flag);
  const normalizedTitle = normalizeText(title, "title", { max: TITLE_MAX });
  const normalizedDescription = normalizeText(description, "description", {
    max: DESCRIPTION_MAX,
  });
  const normalizedNotes = normalizeText(notes, "notes", { allowEmpty: true });

  let normalizedPubDate;
  if (pubDate === undefined || pubDate === null || pubDate === "") {
    normalizedPubDate = new Date().toISOString();
  } else {
    if (typeof pubDate !== "string" || Number.isNaN(Date.parse(pubDate))) {
      throw new Error("pubDate must be a valid date string");
    }
    normalizedPubDate = pubDate.trim();
  }

  const url = assertHttpsUrl(windowsUrl, "windowsUrl");
  const signature = assertNonEmptyString(windowsSignature, "windowsSignature");
  const size = assertPositiveSize(windowsSize, "windowsSize");

  const billify = {
    channel,
    kind: MANIFEST_KIND,
    flag: normalizedFlag,
    title: normalizedTitle,
    description: normalizedDescription,
  };

  if (
    minSupportedVersion !== undefined &&
    minSupportedVersion !== null &&
    minSupportedVersion !== ""
  ) {
    if (!validateSemver(minSupportedVersion)) {
      throw new Error(
        `Invalid minSupportedVersion "${String(minSupportedVersion)}": expected semver X.Y.Z`,
      );
    }
    billify.min_supported_version = minSupportedVersion;
  }

  billify.size_bytes = { "windows-x86_64": size };

  const androidValues = [
    androidUrl,
    androidSignature,
    androidSha256,
    androidSize,
    inputAndroidVersionCode,
  ];
  const hasAndroid = androidValues.some(
    (value) => value !== undefined && value !== null && value !== "",
  );
  if (hasAndroid) {
    if (
      typeof inputAndroidVersionCode !== "number" ||
      !Number.isInteger(inputAndroidVersionCode) ||
      inputAndroidVersionCode <= 0
    ) {
      throw new Error("androidVersionCode must be a positive integer");
    }
    billify.android = {
      version_code: inputAndroidVersionCode,
      url: assertHttpsUrl(androidUrl, "androidUrl"),
      sha256: assertSha256(androidSha256, "androidSha256"),
      signature: assertNonEmptyString(androidSignature, "androidSignature"),
      size_bytes: assertPositiveSize(androidSize, "androidSize"),
    };
  }

  billify.i18n = normalizeI18n(i18n);

  return {
    version,
    notes: normalizedNotes,
    pub_date: normalizedPubDate,
    platforms: {
      "windows-x86_64": { signature, url },
    },
    billify,
  };
}

function parseCliArgs(argv) {
  const args = { input: null, output: null, help: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      args.help = true;
    } else if (arg === "--input" || arg === "-i") {
      args.input = argv[i + 1];
      i += 1;
    } else if (arg.startsWith("--input=")) {
      args.input = arg.slice("--input=".length);
    } else if (arg === "--output" || arg === "-o") {
      args.output = argv[i + 1];
      i += 1;
    } else if (arg.startsWith("--output=")) {
      args.output = arg.slice("--output=".length);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }
  return args;
}

function runCli(argv) {
  const args = parseCliArgs(argv);
  if (args.help) {
    process.stdout.write(
      "Usage: node scripts/release-manifest.mjs --input <input.json> [--output <latest.json>]\n",
    );
    return 0;
  }
  if (!args.input) {
    throw new Error("--input <path> is required");
  }
  const rawText = readFileSync(path.resolve(args.input), "utf8").replace(
    /^\uFEFF/,
    "",
  );
  let input;
  try {
    input = JSON.parse(rawText);
  } catch (error) {
    throw new Error(`Could not parse ${args.input}: ${error.message}`, {
      cause: error,
    });
  }
  const manifest = buildManifest(input);
  const outputText = `${JSON.stringify(manifest, null, 2)}\n`;
  if (args.output) {
    writeFileSync(path.resolve(args.output), outputText, "utf8");
    process.stdout.write(`Wrote ${args.output}\n`);
  } else {
    process.stdout.write(outputText);
  }
  return 0;
}

const isMain =
  typeof process.argv[1] === "string" &&
  pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url;

if (isMain) {
  try {
    process.exitCode = runCli(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`release-manifest: ${error.message}\n`);
    process.exitCode = 1;
  }
}
