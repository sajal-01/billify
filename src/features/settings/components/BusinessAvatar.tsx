// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import { Building2 } from "lucide-react";
import { cn } from "@/lib/utils";
import {
  avatarColors,
  useBusinessBranding,
  useBusinessBrandingStore,
} from "@/stores/business-branding-store";

export function businessInitials(name: string) {
  const words = name.trim().split(/\s+/u).filter(Boolean);
  return (
    words.length > 1
      ? words
          .slice(0, 2)
          .map((word) => Array.from(word)[0])
          .join("")
      : Array.from(words[0] ?? "")
          .slice(0, 2)
          .join("")
  ).toUpperCase();
}

const lighterColors = new Set<string>([
  "#F68048",
  "#628141",
  "#EA2264",
  "#B13BFF",
]);

export function BusinessAvatar({
  businessId,
  name,
  logo,
  className,
}: {
  businessId?: string | null;
  name: string;
  logo?: string | null;
  className?: string;
}) {
  const [failed, setFailed] = useState<string | null>(null);
  const { avatarColor } = useBusinessBranding(businessId);
  const showLogo = Boolean(logo && logo !== failed);
  useEffect(() => {
    if (!showLogo && businessId && name)
      useBusinessBrandingStore.getState().randomizeAvatar(businessId);
  }, [businessId, name, showLogo]);
  if (showLogo && logo) {
    return (
      <img
        className={cn(
          "size-10 shrink-0 rounded bg-white object-contain",
          className,
        )}
        src={logo}
        alt="Business logo"
        onError={() => setFailed(logo)}
      />
    );
  }
  const color = avatarColor ?? avatarColors[0];
  const initials = businessInitials(name);
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid size-8 shrink-0 place-items-center rounded  bg-muted text-xl font-semibold text-white",
        className,
      )}
      style={{
        backgroundColor: lighterColors.has(color)
          ? `color-mix(in srgb, ${color} 70%, black)`
          : color,
      }}
    >
      {initials || <Building2 size={14} />}
    </span>
  );
}
