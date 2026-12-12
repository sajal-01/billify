// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  isValidSignatureText,
  type BusinessBranding,
} from "@/stores/business-branding-store";

let cached: { text: string; url: string } | undefined;

// Use the same image slot in previews and PDF exports for typed signatures.
function signatureImage(text: string): string | null {
  const value = text.trim().normalize("NFC");
  if (!value || !isValidSignatureText(value) || typeof document === "undefined")
    return null;
  if (cached?.text === value) return cached.url;
  const canvas = document.createElement("canvas");
  canvas.width = 640;
  canvas.height = 130;
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.font = "italic 600 52px Georgia, serif";
  context.fillStyle = "#111827";
  context.textAlign = "center";
  context.textBaseline = "middle";
  context.fillText(value, 320, 65, 608);
  const url = canvas.toDataURL("image/png");
  cached = { text: value, url };
  return url;
}

export function resolveBrandingMedia(
  preferences: BusinessBranding,
  logoUrl?: string | null,
  signatureUrl?: string | null,
): { logoUrl: string | null; signatureUrl: string | null } {
  return {
    logoUrl: preferences.showLogo ? logoUrl || null : null,
    signatureUrl: !preferences.showSignature
      ? null
      : preferences.signatureMode !== "text" && signatureUrl
        ? signatureUrl
        : signatureImage(preferences.signatureText),
  };
}
