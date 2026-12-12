// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { create } from "zustand";
import { persist } from "zustand/middleware";

export type Language = "en" | "hi";
export type AppColorPalette =
  "rose" | "ocean" | "ember" | "forest" | "lavender" | "sunset";
type Preferences = {
  sidebarOpen: boolean;
  theme: "system" | "light" | "dark";
  language: Language;
  colorPalette: AppColorPalette;
};
type Session = {
  paletteOpen: boolean;
  activeBusinessId: string | null;
  activeFinancialYearId: string | null;
};
type UIState = Preferences &
  Session & {
    setPreferences: (preferences: Partial<Preferences>) => void;
    setPaletteOpen: (open: boolean) => void;
    setActiveContext: (
      businessId: string | null,
      financialYearId: string | null,
    ) => void;
  };

export const useUIStore = create<UIState>()(
  persist(
    (set) => ({
      sidebarOpen: true,
      theme: "light",
      language: "en",
      colorPalette: "rose",
      paletteOpen: false,
      activeBusinessId: null,
      activeFinancialYearId: null,
      setPreferences: (preferences) => set(preferences),
      setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
      setActiveContext: (activeBusinessId, activeFinancialYearId) =>
        set({ activeBusinessId, activeFinancialYearId }),
    }),
    {
      name: "billing-ui-preferences",
      version: 1,
      partialize: ({ sidebarOpen, theme, language, colorPalette }) => ({
        sidebarOpen,
        theme,
        language,
        colorPalette,
      }),
      // Whitelist hydration as well as writes: never restore session IDs or records.
      merge: (persisted, current) => {
        const preferences = persisted as Partial<Preferences> | null;
        return {
          ...current,
          sidebarOpen:
            typeof preferences?.sidebarOpen === "boolean"
              ? preferences.sidebarOpen
              : current.sidebarOpen,
          theme:
            preferences?.theme === "light" ||
            preferences?.theme === "dark" ||
            preferences?.theme === "system"
              ? preferences.theme
              : current.theme,
          language:
            preferences?.language === "hi" || preferences?.language === "en"
              ? preferences.language
              : current.language,
          colorPalette:
            preferences?.colorPalette === "rose" ||
            preferences?.colorPalette === "ocean" ||
            preferences?.colorPalette === "ember" ||
            preferences?.colorPalette === "forest" ||
            preferences?.colorPalette === "lavender" ||
            preferences?.colorPalette === "sunset"
              ? preferences.colorPalette
              : current.colorPalette,
        };
      },
    },
  ),
);
