// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect } from "react";
import { Command } from "cmdk";
import { NavLink, Outlet, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import { useUIStore } from "@/stores/ui-store";

export const sections = [
  "dashboard",
  "sales",
  "purchases",
  "parties",
  "items",
  "inventory",
  "production",
  "payments",
  "reports",
  "settings",
] as const;

export function AppShell() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const {
    theme,
    language,
    sidebarOpen,
    paletteOpen,
    setPreferences,
    setPaletteOpen,
  } = useUIStore();
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPaletteOpen(!useUIStore.getState().paletteOpen);
      }
      if (event.key === "Escape") setPaletteOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [setPaletteOpen]);
  function choose(action: () => void) {
    action();
    setPaletteOpen(false);
  }
  return (
    <div className={`app-shell ${sidebarOpen ? "" : "sidebar-collapsed"}`}>
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <aside className="sidebar">
        <strong className="brand">Billify</strong>
        <nav aria-label="Main navigation">
          {sections.map((section) => (
            <NavLink
              key={section}
              to={section === "dashboard" ? "/" : `/${section}`}
              end={section !== "settings"}
            >
              {t(`navigation.${section}`)}
            </NavLink>
          ))}
        </nav>
      </aside>
      <div className="workspace">
        <header className="topbar">
          <button
            className="sidebar-toggle"
            onClick={() => setPreferences({ sidebarOpen: !sidebarOpen })}
            aria-label="Toggle sidebar"
            aria-expanded={sidebarOpen}
          >
            ☰
          </button>
          <div className="context">
            Business: Not configured <span>FY: Not selected</span>
          </div>
          <button
            onClick={() => setPaletteOpen(!paletteOpen)}
            aria-expanded={paletteOpen}
          >
            Search / Ctrl+K
          </button>
          <button
            onClick={() =>
              setPreferences({ language: language === "en" ? "hi" : "en" })
            }
            aria-label="Change language"
          >
            {language === "en" ? "हिन्दी" : "English"}
          </button>
          <button
            onClick={() =>
              setPreferences({
                theme:
                  theme === "system"
                    ? "light"
                    : theme === "light"
                      ? "dark"
                      : "system",
              })
            }
          >
            Theme: {theme}
          </button>
        </header>
        {paletteOpen && (
          <div className="palette-panel">
            <Command
              label="Command palette"
              onKeyDown={(event) => {
                if (event.key === "Escape") setPaletteOpen(false);
              }}
            >
              <Command.Input
                autoFocus
                placeholder="Search commands…"
                aria-label="Search commands"
              />
              <Command.List>
                <Command.Empty>No matching commands</Command.Empty>
                <Command.Group heading="Navigate">
                  {sections.map((section) => (
                    <Command.Item
                      key={section}
                      value={`${section} ${t(`navigation.${section}`)}`}
                      onSelect={() =>
                        choose(() => {
                          void navigate(
                            section === "dashboard" ? "/" : `/${section}`,
                          );
                        })
                      }
                    >
                      {t(`navigation.${section}`)}
                    </Command.Item>
                  ))}
                </Command.Group>
                <Command.Group heading="Appearance">
                  {(["system", "light", "dark"] as const).map((value) => (
                    <Command.Item
                      key={value}
                      onSelect={() =>
                        choose(() => setPreferences({ theme: value }))
                      }
                    >
                      Theme: {value}
                    </Command.Item>
                  ))}
                </Command.Group>
                <Command.Group heading="Language">
                  {(["en", "hi"] as const).map((value) => (
                    <Command.Item
                      key={value}
                      onSelect={() =>
                        choose(() => setPreferences({ language: value }))
                      }
                    >
                      {value === "en" ? "English" : "हिन्दी"}
                    </Command.Item>
                  ))}
                </Command.Group>
              </Command.List>
              <button onClick={() => setPaletteOpen(false)}>
                Close commands
              </button>
            </Command>
          </div>
        )}
        <main id="main-content" tabIndex={-1}>
          <Outlet />
        </main>
      </div>
    </div>
  );
}
