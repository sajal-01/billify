// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  useEffect,
  useLayoutEffect,
  useState,
  type PropsWithChildren,
} from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { I18nextProvider } from "react-i18next";
import { i18n } from "@/lib/i18n";
import { applyAppTheme, defaultAppTheme, findAppTheme } from "@/lib/app-themes";
import { useUIStore } from "@/stores/ui-store";

export function createQueryClient() {
  return new QueryClient({
    defaultOptions: {
      queries: { refetchOnWindowFocus: false, retry: false },
      mutations: { retry: false },
    },
  });
}

export function AppProviders({ children }: PropsWithChildren) {
  const [client] = useState(createQueryClient);
  const language = useUIStore((state) => state.language);
  const theme = useUIStore((state) => state.theme);
  const colorPalette = useUIStore((state) => state.colorPalette);
  useLayoutEffect(() => {
    const root = document.documentElement;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const preset = findAppTheme(colorPalette) ?? defaultAppTheme;
    let clearTokens: (() => void) | undefined;
    const apply = () => {
      const dark = theme === "dark" || (theme === "system" && media.matches);
      root.classList.toggle("dark", dark);
      root.style.colorScheme = dark ? "dark" : "light";
      root.dataset.appPalette = preset.id;
      clearTokens?.();
      clearTokens = applyAppTheme(root, preset, dark);
    };
    apply();
    if (theme === "system") media.addEventListener("change", apply);
    return () => {
      media.removeEventListener("change", apply);
      clearTokens?.();
    };
  }, [theme, colorPalette]);
  useEffect(() => {
    void i18n.changeLanguage(language);
    document.documentElement.lang = language;
  }, [language]);
  return (
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>{children}</I18nextProvider>
    </QueryClientProvider>
  );
}
