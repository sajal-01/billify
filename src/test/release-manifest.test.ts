// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// The manifest generator is plain ESM outside the TS project; this pulls in
// scripts/release-manifest.d.ts for the typed import below.
// eslint-disable-next-line @typescript-eslint/triple-slash-reference
/// <reference path="../../scripts/release-manifest.d.ts" />

import { describe, expect, it } from "vitest";
import {
  androidVersionCode,
  buildManifest,
  flagFor,
  validateSemver,
  type BuildManifestInput,
} from "../../scripts/release-manifest.mjs";

const SHA256_A = "a".repeat(64);
const SHA256_UPPER = "A".repeat(64);

function baseInput(
  overrides: Partial<BuildManifestInput> = {},
): BuildManifestInput {
  return {
    version: "1.2.3",
    channel: "production",
    flag: "feature",
    title: "Billify 1.2.3",
    description: "Bug fixes and a faster invoice screen.",
    notes: "First line\nSecond line",
    pubDate: "2026-12-18T10:00:00.000Z",
    windowsUrl:
      "https://github.com/OWNER/billify-releases/releases/download/v1.2.3/Billify_1.2.3_x64-setup.exe",
    windowsSignature: "minisign-signature-value",
    windowsSize: 31_457_280,
    ...overrides,
  };
}

describe("validateSemver", () => {
  it("accepts valid semver versions", () => {
    expect(validateSemver("0.1.0")).toBe(true);
    expect(validateSemver("1.2.3")).toBe(true);
    expect(validateSemver("10.20.30")).toBe(true);
    expect(validateSemver("1.2.3-beta.1")).toBe(true);
    expect(validateSemver("1.2.3+build.5")).toBe(true);
  });

  it("rejects malformed versions", () => {
    expect(validateSemver("1.2")).toBe(false);
    expect(validateSemver("v1.2.3")).toBe(false);
    expect(validateSemver("1.2.3.4")).toBe(false);
    expect(validateSemver("01.2.3")).toBe(false);
    expect(validateSemver("1.2.x")).toBe(false);
    expect(validateSemver("")).toBe(false);
    expect(validateSemver(null)).toBe(false);
    expect(validateSemver(123)).toBe(false);
  });
});

describe("androidVersionCode", () => {
  it("derives versionCode as major*10000 + minor*100 + patch", () => {
    expect(androidVersionCode("1.2.3")).toBe(10203);
    expect(androidVersionCode("0.1.0")).toBe(100);
    expect(androidVersionCode("2.0.0")).toBe(20000);
    expect(androidVersionCode("1.2.3-beta.1")).toBe(10203);
  });

  it("throws for invalid versions", () => {
    expect(() => androidVersionCode("not-a-version")).toThrow();
    expect(() => androidVersionCode("1.100.0")).toThrow();
    expect(() => androidVersionCode("1.2.100")).toThrow();
  });
});

describe("flagFor", () => {
  it("keeps known flags", () => {
    expect(flagFor("essential")).toBe("essential");
    expect(flagFor("auto")).toBe("auto");
    expect(flagFor("bugfix")).toBe("bugfix");
    expect(flagFor("feature")).toBe("feature");
  });

  it("falls back to feature for unknown or missing flags", () => {
    expect(flagFor("urgent")).toBe("feature");
    expect(flagFor("")).toBe("feature");
    expect(flagFor(undefined)).toBe("feature");
    expect(flagFor(null)).toBe("feature");
    expect(flagFor(42)).toBe("feature");
  });
});

describe("buildManifest", () => {
  it("builds the full static Tauri manifest shape", () => {
    const manifest = buildManifest(
      baseInput({
        flag: "auto",
        minSupportedVersion: "1.0.0",
        androidUrl:
          "https://github.com/OWNER/billify-releases/releases/download/v1.2.3/billify-1.2.3-android.apk",
        androidSignature: "android-minisign-signature",
        androidSha256: SHA256_UPPER,
        androidSize: 41_943_040,
        androidVersionCode: 10203,
        i18n: {
          hi: {
            title: "बिलिफ़ाय 1.2.3",
            description: "बग फिक्स और तेज़ इनवॉइस स्क्रीन।",
          },
        },
      }),
    );

    expect(manifest).toEqual({
      version: "1.2.3",
      notes: "First line\nSecond line",
      pub_date: "2026-12-18T10:00:00.000Z",
      platforms: {
        "windows-x86_64": {
          signature: "minisign-signature-value",
          url: "https://github.com/OWNER/billify-releases/releases/download/v1.2.3/Billify_1.2.3_x64-setup.exe",
        },
      },
      billify: {
        channel: "production",
        kind: "full",
        flag: "auto",
        title: "Billify 1.2.3",
        description: "Bug fixes and a faster invoice screen.",
        min_supported_version: "1.0.0",
        size_bytes: { "windows-x86_64": 31_457_280 },
        android: {
          version_code: 10203,
          url: "https://github.com/OWNER/billify-releases/releases/download/v1.2.3/billify-1.2.3-android.apk",
          sha256: SHA256_A,
          signature: "android-minisign-signature",
          size_bytes: 41_943_040,
        },
        i18n: {
          hi: {
            title: "बिलिफ़ाय 1.2.3",
            description: "बग फिक्स और तेज़ इनवॉइस स्क्रीन।",
          },
        },
      },
    });
    expect(manifest.billify.kind).toBe("full");
  });

  it("omits optional android and min_supported_version when absent", () => {
    const manifest = buildManifest(baseInput());
    expect(manifest.billify).toEqual({
      channel: "production",
      kind: "full",
      flag: "feature",
      title: "Billify 1.2.3",
      description: "Bug fixes and a faster invoice screen.",
      size_bytes: { "windows-x86_64": 31_457_280 },
      i18n: {},
    });
    expect("android" in manifest.billify).toBe(false);
    expect("min_supported_version" in manifest.billify).toBe(false);
  });

  it("defaults an unknown flag to feature", () => {
    const manifest = buildManifest(baseInput({ flag: "mystery" }));
    expect(manifest.billify.flag).toBe("feature");
  });

  it("accepts the dev channel and rejects unknown channels", () => {
    expect(buildManifest(baseInput({ channel: "dev" })).billify.channel).toBe(
      "dev",
    );
    expect(
      buildManifest(baseInput({ channel: "production" })).billify.channel,
    ).toBe("production");
    expect(() => buildManifest(baseInput({ channel: "staging" }))).toThrow(
      /channel/i,
    );
    expect(() => buildManifest(baseInput({ channel: "" }))).toThrow(/channel/i);
  });

  it("validates title and description lengths", () => {
    expect(
      buildManifest(baseInput({ title: "x".repeat(120) })).billify.title,
    ).toHaveLength(120);
    expect(() => buildManifest(baseInput({ title: "x".repeat(121) }))).toThrow(
      /title/i,
    );
    expect(() => buildManifest(baseInput({ title: "   " }))).toThrow(/title/i);

    expect(
      buildManifest(baseInput({ description: "d".repeat(600) })).billify
        .description,
    ).toHaveLength(600);
    expect(() =>
      buildManifest(baseInput({ description: "d".repeat(601) })),
    ).toThrow(/description/i);
    expect(() => buildManifest(baseInput({ description: "" }))).toThrow(
      /description/i,
    );
  });

  it("normalizes CRLF and CR in notes", () => {
    const manifest = buildManifest(
      baseInput({ notes: "line one\r\nline two\rline three\r\n" }),
    );
    expect(manifest.notes).toBe("line one\nline two\nline three");
    expect(manifest.notes).not.toContain("\r");
  });

  it("rejects non-https URLs", () => {
    expect(() =>
      buildManifest(baseInput({ windowsUrl: "http://example.com/setup.exe" })),
    ).toThrow(/https/i);
    expect(() =>
      buildManifest(
        baseInput({
          androidUrl: "http://example.com/app.apk",
          androidSignature: "sig",
          androidSha256: SHA256_A,
          androidSize: 100,
          androidVersionCode: 10203,
        }),
      ),
    ).toThrow(/https/i);
  });

  it("validates sha256 and positive sizes", () => {
    const android = {
      androidUrl: "https://example.com/app.apk",
      androidSignature: "sig",
      androidSha256: SHA256_A,
      androidSize: 100,
      androidVersionCode: 10203,
    };
    expect(() =>
      buildManifest(baseInput({ ...android, androidSha256: "abc" })),
    ).toThrow(/sha256/i);
    expect(() =>
      buildManifest(baseInput({ ...android, androidSha256: "g".repeat(64) })),
    ).toThrow(/sha256/i);
    expect(() => buildManifest(baseInput({ windowsSize: 0 }))).toThrow(
      /windowsSize/i,
    );
    expect(() => buildManifest(baseInput({ windowsSize: -5 }))).toThrow(
      /windowsSize/i,
    );
    expect(() => buildManifest(baseInput({ windowsSize: 1.5 }))).toThrow(
      /windowsSize/i,
    );
    expect(() =>
      buildManifest(baseInput({ ...android, androidSize: 0 })),
    ).toThrow(/androidSize/i);
    expect(() =>
      buildManifest(baseInput({ ...android, androidVersionCode: 0 })),
    ).toThrow(/androidVersionCode/i);
  });

  it("rejects partially provided android data", () => {
    expect(() =>
      buildManifest(
        baseInput({
          androidUrl: "https://example.com/app.apk",
          androidSignature: "sig",
        }),
      ),
    ).toThrow(/android/i);
  });

  it("rejects invalid versions, signatures and minSupportedVersion", () => {
    expect(() => buildManifest(baseInput({ version: "1.2" }))).toThrow(
      /version/i,
    );
    expect(() => buildManifest(baseInput({ windowsSignature: "" }))).toThrow(
      /windowsSignature/i,
    );
    expect(() =>
      buildManifest(baseInput({ minSupportedVersion: "1.0" })),
    ).toThrow(/minSupportedVersion/i);
  });

  it("validates i18n entries", () => {
    expect(() =>
      buildManifest(
        baseInput({ i18n: { hi: { title: "", description: "x" } } }),
      ),
    ).toThrow(/i18n\.hi\.title/i);
    expect(() =>
      buildManifest(
        baseInput({
          i18n: { hi: { title: "ok", description: "d".repeat(601) } },
        }),
      ),
    ).toThrow(/i18n\.hi\.description/i);
  });

  it("never copies stray secret fields into the manifest", () => {
    const input = {
      ...baseInput(),
      secret: "do-not-leak",
      TAURI_SIGNING_PRIVATE_KEY: "private-key-material",
    } as BuildManifestInput;
    const manifest = buildManifest(input);
    const serialized = JSON.stringify(manifest);
    expect(serialized).not.toContain("do-not-leak");
    expect(serialized).not.toContain("private-key-material");
    expect(Object.keys(manifest).sort()).toEqual(
      ["billify", "notes", "platforms", "pub_date", "version"].sort(),
    );
  });
});
