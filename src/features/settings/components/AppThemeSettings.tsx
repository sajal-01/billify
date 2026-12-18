// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Check, ChevronDown, ChevronUp } from "lucide-react";
import { useId, useState, type CSSProperties } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import {
  appThemes,
  defaultAppTheme,
  getThemeSwatches,
  themeFontStack,
  type AppTheme,
} from "@/lib/app-themes";
import { cn } from "@/lib/utils";
import { useUIStore } from "@/stores/ui-store";

const initialCount = 3;
const themeGrid = "grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3";

function getFeaturedThemes(activeId: string) {
  const first = appThemes.slice(0, initialCount);
  const active = appThemes.find(({ id }) => id === activeId);
  return active && !first.includes(active)
    ? [...first.slice(0, -1), active]
    : first;
}

function PaletteBars({
  tokens,
  className,
}: {
  tokens: AppTheme["light"] | AppTheme["dark"];
  className: string;
}) {
  const { featured, additional } = getThemeSwatches(tokens);
  return (
    <span aria-hidden="true" className={cn("flex-col gap-2", className)}>
      <span className="flex items-end gap-1.5">
        {featured.map(([role, color], index) => (
          <span
            key={role}
            title={role}
            className="min-w-0 flex-1 rounded-full border border-current/10"
            style={{
              backgroundColor: color,
              height: [36, 32, 36, 28, 32, 36][index],
            }}
          />
        ))}
      </span>
      <span className="flex flex-wrap gap-1">
        {additional.map(([role, color]) => (
          <span
            key={role}
            title={role}
            className="h-2.5 w-2.5 rounded-full border border-current/10"
            style={{ backgroundColor: color }}
          />
        ))}
      </span>
    </span>
  );
}

function ThemeOption({
  theme,
  name,
  active,
  onSelect,
}: {
  theme: AppTheme;
  name: string;
  active: boolean;
  onSelect: () => void;
}) {
  const activeId = useId();
  const preview = {
    "--preview-light-card": theme.light.card,
    "--preview-dark-card": theme.dark.card,
    "--preview-light-fg": theme.light["card-foreground"],
    "--preview-dark-fg": theme.dark["card-foreground"],
    "--preview-light-border": theme.light.border,
    "--preview-dark-border": theme.dark.border,
    "--preview-light-radius": theme.light.radius,
    "--preview-dark-radius": theme.dark.radius,
    "--preview-light-font": themeFontStack(theme.light["font-sans"]),
    "--preview-dark-font": themeFontStack(theme.dark["font-sans"]),
  } as CSSProperties;
  return (
    <div className="min-w-0">
      <label className="block cursor-pointer">
        <input
          type="radio"
          name={name}
          value={theme.id}
          checked={active}
          onChange={onSelect}
          aria-label={theme.name}
          aria-describedby={active ? activeId : undefined}
          className="peer sr-only"
        />
        <span
          style={preview}
          className="theme-option-preview block border p-3 transition-shadow peer-checked:ring-2 peer-checked:ring-primary peer-focus-visible:outline-2 peer-focus-visible:outline-offset-4 peer-focus-visible:outline-ring hover:shadow-sm"
        >
          <span className="flex flex-wrap items-center gap-1">
            {theme.tags.map((tag) => (
              <Badge key={tag} variant="outline">
                {tag}
              </Badge>
            ))}
          </span>
          <span className="mt-3 mb-2 block text-base font-semibold">
            {theme.name}
          </span>
          <PaletteBars tokens={theme.light} className="flex dark:hidden" />
          <PaletteBars tokens={theme.dark} className="hidden dark:flex" />
        </span>
      </label>
      <div className="mt-1.5 min-h-5 text-xs text-muted-foreground">
        {active && (
          <span
            id={activeId}
            className="inline-flex items-center gap-1.5"
            role="status"
          >
            <Check className="size-3.5 text-primary" aria-hidden="true" />
            Currently active theme
          </span>
        )}
      </div>
    </div>
  );
}

export function AppThemeSettings() {
  const activeId =
    useUIStore((state) => state.colorPalette) ?? defaultAppTheme.id;
  const setPreferences = useUIStore((state) => state.setPreferences);
  const [open, setOpen] = useState(false);
  const [featured, setFeatured] = useState(() => getFeaturedThemes(activeId));
  const groupName = useId();
  const renderTheme = (theme: AppTheme) => (
    <ThemeOption
      key={theme.id}
      theme={theme}
      name={groupName}
      active={theme.id === activeId}
      onSelect={() => setPreferences({ colorPalette: theme.id })}
    />
  );

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          App theme
        </CardTitle>
        <CardDescription>
          Choose how Billify looks in light and dark mode.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <fieldset className="min-w-0">
          <legend className="sr-only">App theme</legend>
          <Collapsible
            open={open}
            onOpenChange={(next) => {
              if (!next) setFeatured(getFeaturedThemes(activeId));
              setOpen(next);
            }}
          >
            <div className={themeGrid}>{featured.map(renderTheme)}</div>
            <CollapsibleContent className="h-(--collapsible-panel-height) overflow-hidden data-ending-style:h-0 data-starting-style:h-0 motion-safe:transition-[height] motion-safe:duration-200">
              <div className={cn(themeGrid, "px-1 pt-3 pb-1")}>
                {appThemes
                  .filter((theme) => !featured.includes(theme))
                  .map(renderTheme)}
              </div>
            </CollapsibleContent>
            <div
              className={cn(
                "relative flex justify-center pt-2",
                !open &&
                  "before:pointer-events-none before:absolute before:inset-x-0 before:-top-4 before:bottom-0 before:bg-linear-to-t before:from-card before:to-transparent",
              )}
            >
              <CollapsibleTrigger
                render={
                  <Button variant="outline" size="sm" className="relative" />
                }
              >
                {open ? "View fewer themes" : "View more themes"}
                {open ? (
                  <ChevronUp data-icon="inline-end" />
                ) : (
                  <ChevronDown data-icon="inline-end" />
                )}
              </CollapsibleTrigger>
            </div>
          </Collapsible>
        </fieldset>
      </CardContent>
    </Card>
  );
}
