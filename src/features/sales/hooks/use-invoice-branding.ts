// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo } from "react";
import { resolveBrandingMedia } from "@/features/settings/lib/branding-media";
import { useBusinessBranding } from "@/stores/business-branding-store";

export function useInvoiceBranding(
  businessId: string | null,
  logoUrl?: string | null,
  signatureUrl?: string | null,
) {
  const preferences = useBusinessBranding(businessId);
  return useMemo(
    () =>
      resolveBrandingMedia(
        preferences.signatureMode === "image" && !signatureUrl?.trim()
          ? { ...preferences, signatureMode: "text" }
          : preferences,
        logoUrl,
        signatureUrl,
      ),
    [preferences, logoUrl, signatureUrl],
  );
}

export function resolveDocumentMedia(
  mode: "default" | "custom" | "hidden",
  customUrl: string | null,
  defaultUrl: string | null,
): string | null {
  if (mode === "hidden") return null;
  return mode === "custom" ? customUrl : defaultUrl;
}
