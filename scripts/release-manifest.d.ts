// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// Ambient declarations for scripts/release-manifest.mjs. The script is plain
// ESM outside the TypeScript project (tsconfig includes only src/), so the
// test file references this file and imports the .mjs path directly.

declare module "*release-manifest.mjs" {
  export type ReleaseChannel = "dev" | "production";
  export type UpdateFlag = "essential" | "auto" | "bugfix" | "feature";

  export interface ManifestI18nEntry {
    title: string;
    description: string;
  }

  export interface ManifestPlatform {
    signature: string;
    url: string;
  }

  export interface ManifestAndroid {
    version_code: number;
    url: string;
    sha256: string;
    signature: string;
    size_bytes: number;
  }

  export interface BillifyManifestBlock {
    channel: ReleaseChannel;
    kind: "full";
    flag: UpdateFlag;
    title: string;
    description: string;
    min_supported_version?: string;
    size_bytes: { "windows-x86_64": number };
    android?: ManifestAndroid;
    i18n: Record<string, ManifestI18nEntry>;
  }

  export interface ReleaseManifest {
    version: string;
    notes: string;
    pub_date: string;
    platforms: { "windows-x86_64": ManifestPlatform };
    billify: BillifyManifestBlock;
  }

  export interface BuildManifestInput {
    version: string;
    channel: ReleaseChannel | string;
    flag?: UpdateFlag | string | null;
    title: string;
    description: string;
    notes?: string | null;
    pubDate?: string | null;
    windowsUrl: string;
    windowsSignature: string;
    windowsSize: number;
    androidUrl?: string | null;
    androidSignature?: string | null;
    androidSha256?: string | null;
    androidSize?: number | null;
    androidVersionCode?: number | null;
    minSupportedVersion?: string | null;
    i18n?: Record<string, ManifestI18nEntry> | null;
  }

  export const CHANNELS: readonly ReleaseChannel[];
  export const UPDATE_FLAGS: readonly UpdateFlag[];
  export const MANIFEST_KIND: "full";

  export function validateSemver(version: unknown): boolean;
  export function androidVersionCode(version: string): number;
  export function flagFor(value: unknown): UpdateFlag;
  export function buildManifest(input: BuildManifestInput): ReleaseManifest;
}
