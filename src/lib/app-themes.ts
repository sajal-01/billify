// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// Bundled snapshots of https://tweakcn.com/r/themes/<id>; no runtime requests.
import presets from "./app-theme-presets.json";

export const appThemes = presets;
export type AppTheme = (typeof appThemes)[number];
export const defaultAppTheme = appThemes[0]!;

export function findAppTheme(id: unknown) {
  return appThemes.find((theme) => theme.id === id);
}

const featuredColors = [
  "primary",
  "foreground",
  "accent",
  "secondary",
  "muted",
  "background",
] as const;

export function getThemeSwatches(tokens: AppTheme["light"] | AppTheme["dark"]) {
  const colors = Object.entries(tokens).filter(([, value]) =>
    /^(?:oklch\(|hsl\(|rgb\(|#)/i.test(value),
  );
  const featured = featuredColors.map((role) => [role, tokens[role]] as const);
  const seen = new Set(featured.map(([, value]) => value));
  const additional = colors.filter(([, value]) => {
    if (seen.has(value)) return false;
    seen.add(value);
    return true;
  });
  return { featured, additional };
}

const variableFamilies = new Set([
  "Inter",
  "Playfair Display",
  "JetBrains Mono",
  "Geist",
  "Geist Mono",
  "Noto Serif Georgian",
  "Open Sans",
  "Plus Jakarta Sans",
  "Lora",
  "Outfit",
  "Merriweather",
  "Space Grotesk",
]);

export function themeFontStack(value: string) {
  return value
    .split(",")
    .map((part) => {
      const family = part.trim().replace(/^"|"$/g, "");
      if (variableFamilies.has(family)) return `"${family} Variable"`;
      if (family === "sans-serif") return `"Noto Sans Devanagari", sans-serif`;
      return part.trim();
    })
    .join(", ");
}

export function applyAppTheme(
  root: HTMLElement,
  theme: AppTheme,
  dark: boolean,
) {
  const entries = Object.entries(dark ? theme.dark : theme.light).map(
    ([name, value]) =>
      [
        /^(font-|shadow|tracking-)/.test(name) ? `--app-${name}` : `--${name}`,
        name.startsWith("font-")
          ? themeFontStack(value)
          : value.replace(
              /var\(--tracking-normal\)/g,
              "var(--app-tracking-normal)",
            ),
      ] as const,
  );
  for (const [property, value] of entries)
    root.style.setProperty(property, value);
  return () => {
    for (const [property] of entries) root.style.removeProperty(property);
  };
}
