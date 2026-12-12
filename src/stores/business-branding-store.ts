// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { create } from "zustand";
import { persist } from "zustand/middleware";

export interface BusinessBranding {
  avatarColor: string | null;
  showLogo: boolean;
  signatureMode: "text" | "image" | null;
  signatureText: string;
  showSignature: boolean;
}

const defaults: BusinessBranding = {
  avatarColor: null,
  showLogo: true,
  signatureMode: null,
  signatureText: "",
  showSignature: true,
};

export const avatarColors = [
  "#500071",
  "#8A2A78",
  "#830000",
  "#1B2CC1",
  "#F68048",
  "#628141",
  "#EA2264",
  "#B13BFF",
  "#640D5F",
  "#306D29",
] as const;

interface BrandingState {
  businesses: Record<string, BusinessBranding>;
  update: (id: string, patch: Partial<BusinessBranding>) => void;
  randomizeAvatar: (id: string, replace?: boolean) => void;
}

export const useBusinessBrandingStore = create<BrandingState>()(
  persist(
    (set, get) => ({
      businesses: {},
      update: (id, patch) =>
        set((state) => ({
          businesses: {
            ...state.businesses,
            [id]: { ...(state.businesses[id] ?? defaults), ...patch },
          },
        })),
      randomizeAvatar: (id, replace = false) => {
        const current = get().businesses[id]?.avatarColor;
        if (current && !replace) return;
        const choices = avatarColors.filter((color) => color !== current);
        const color =
          choices[Math.floor(Math.random() * choices.length)] ??
          avatarColors[0];
        get().update(id, { avatarColor: color });
      },
    }),
    {
      name: "billify-business-branding",
      partialize: ({ businesses }) => ({ businesses }),
    },
  ),
);

export function useBusinessBranding(id?: string | null) {
  return useBusinessBrandingStore(
    (state) => (id ? state.businesses[id] : undefined) ?? defaults,
  );
}

export function isValidSignatureText(text: string): boolean {
  const normalized = text.normalize("NFC");
  return (
    Array.from(normalized).length <= 20 && /^[\p{L}\p{M} ]*$/u.test(normalized)
  );
}
