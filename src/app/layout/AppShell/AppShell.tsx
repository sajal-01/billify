// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  useCallback,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { Dialog } from "@base-ui/react/dialog";
import { Command } from "cmdk";
import {
  Building2,
  Globe,
  Menu,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Search,
  Sun,
  UserRound,
  X,
} from "lucide-react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useAuthSession, useLogout } from "@/features/auth/auth-api";
import { useBusinessSettings } from "@/features/setup/api/setup-api";
import { useUIStore } from "@/stores/ui-store";
import appMark from "../../../../src-tauri/icons/128x128@2x.png";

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

const compactQuery = "(width < 64rem)";
const themes = [
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
  { value: "system", label: "System", icon: Monitor },
] as const;
const languages = [
  { value: "en", label: "English", keyword: "English" },
  { value: "hi", label: "हिन्दी", keyword: "Hindi" },
] as const;

function BrandMark() {
  return (
    <>
      <img className="brand-mark" src={appMark} alt="" width={32} height={32} />
      Billify
    </>
  );
}

function BusinessContext() {
  const businessId = useUIStore((state) => state.activeBusinessId);
  const financialYearId = useUIStore((state) => state.activeFinancialYearId);
  const { data } = useBusinessSettings(
    businessId && financialYearId ? { businessId, financialYearId } : null,
  );
  const profile = data?.profile;
  const name = profile?.trade_name?.trim() || profile?.legal_name?.trim();
  const year = data?.active_financial_year?.label;
  const logo = profile?.logo_data_url;
  const [failedLogo, setFailedLogo] = useState<string>();

  return (
    <div className="topbar-context">
      {logo && logo !== failedLogo ? (
        <img
          className="business-logo"
          src={logo}
          alt="Business logo"
          onError={() => setFailedLogo(logo)}
        />
      ) : (
        <span
          className="business-logo business-logo-fallback"
          aria-hidden="true"
        >
          <Building2 size={17} />
        </span>
      )}
      <div className="topbar-context-text">
        <strong title={name}>{name || "Business: Not configured"}</strong>
        <span title={year ? `FY: ${year}` : undefined}>
          FY: {year || "Not selected"}
        </span>
      </div>
    </div>
  );
}

function HeaderActions() {
  const { theme, language, setPreferences } = useUIStore();
  const { data: session } = useAuthSession();
  const logout = useLogout();
  const ThemeIcon =
    themes.find(({ value }) => value === theme)?.icon ?? Monitor;

  return (
    <>
      <div className="topbar-actions">
        <DropdownMenu>
          <DropdownMenuTrigger
            className="topbar-button"
            aria-label="Change language"
            title="Change language"
          >
            <Globe aria-hidden="true" size={18} />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuRadioGroup
              value={language}
              onValueChange={(value) => {
                if (value === "en" || value === "hi")
                  setPreferences({ language: value });
              }}
            >
              {languages.map(({ value, label }) => (
                <DropdownMenuRadioItem key={value} value={value} lang={value}>
                  {label}
                </DropdownMenuRadioItem>
              ))}
              <DropdownMenuRadioItem value="ta" lang="ta" disabled>
                தமிழ்
              </DropdownMenuRadioItem>
              <DropdownMenuRadioItem value="kn" lang="kn" disabled>
                ಕನ್ನಡ
              </DropdownMenuRadioItem>
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
        <DropdownMenu>
          <DropdownMenuTrigger
            className="topbar-button"
            aria-label={`Theme: ${theme} (change theme)`}
            title={`Theme: ${theme}`}
          >
            <ThemeIcon aria-hidden="true" size={18} />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuRadioGroup
              value={theme}
              onValueChange={(value) => {
                const choice = themes.find((option) => option.value === value);
                if (choice) setPreferences({ theme: choice.value });
              }}
            >
              {themes.map(({ value, label, icon: Icon }) => (
                <DropdownMenuRadioItem key={value} value={value}>
                  <Icon aria-hidden="true" />
                  {label}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
        <DropdownMenu>
          <DropdownMenuTrigger
            className="topbar-button account-button"
            aria-label="Account menu"
            title="Account menu"
          >
            <UserRound aria-hidden="true" size={18} />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-44">
            <DropdownMenuGroup>
              {session?.user?.username && (
                <DropdownMenuLabel
                  className="truncate"
                  title={session.user.username}
                >
                  {session.user.username}
                </DropdownMenuLabel>
              )}
              <DropdownMenuItem disabled>Profile</DropdownMenuItem>
              <DropdownMenuItem disabled>Help &amp; Support</DropdownMenuItem>
              <DropdownMenuItem disabled>Request Feature</DropdownMenuItem>
            </DropdownMenuGroup>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              variant="destructive"
              disabled={logout.isPending}
              onClick={() => logout.mutate()}
            >
              {logout.isPending ? "Logging out…" : "Logout"}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {logout.isError && (
        <p className="topbar-error" role="alert">
          {logout.error instanceof Error
            ? `Could not log out: ${logout.error.message}`
            : "Could not log out. Try again."}
        </p>
      )}
    </>
  );
}

function subscribeToCompactLayout(callback: () => void) {
  const media = window.matchMedia(compactQuery);
  media.addEventListener("change", callback);
  return () => media.removeEventListener("change", callback);
}

function Navigation({
  id,
  onNavigate,
}: {
  id?: string;
  onNavigate?: () => void;
}) {
  const { t } = useTranslation();
  return (
    <nav id={id} aria-label="Main navigation">
      {sections.map((section) => (
        <NavLink
          key={section}
          to={section === "dashboard" ? "/" : `/${section}`}
          onClick={onNavigate}
        >
          {t(`navigation.${section}`)}
        </NavLink>
      ))}
    </nav>
  );
}

function MobileNavigation() {
  const [open, setOpen] = useState(false);
  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger className="topbar-button" aria-label="Open navigation">
        <Menu aria-hidden="true" size={18} />
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="navigation-backdrop no-print" />
        <Dialog.Popup className="sidebar navigation-drawer no-print">
          <div className="drawer-heading">
            <Dialog.Title className="brand">
              <BrandMark />
            </Dialog.Title>
            <Dialog.Close
              className="topbar-button"
              aria-label="Close navigation"
            >
              <X aria-hidden="true" size={18} />
            </Dialog.Close>
          </div>
          <Navigation onNavigate={() => setOpen(false)} />
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function AppShell() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const pageRef = useRef<HTMLElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [search, setSearch] = useState("");
  const compact = useSyncExternalStore(
    subscribeToCompactLayout,
    () => window.matchMedia(compactQuery).matches,
    () => false,
  );
  const { sidebarOpen, paletteOpen, setPreferences, setPaletteOpen } =
    useUIStore();
  const closePalette = useCallback(
    (restoreFocus = false) => {
      if (restoreFocus) searchRef.current?.focus();
      setPaletteOpen(false);
      setSearch("");
    },
    [setPaletteOpen],
  );
  useEffect(() => {
    if (pageRef.current) pageRef.current.scrollTop = 0;
  }, [pathname]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        (event.target instanceof Element &&
          event.target.closest('[role="dialog"], [role="menu"]'))
      )
        return;
      const isOpen = useUIStore.getState().paletteOpen;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (isOpen) closePalette(true);
        else {
          setPaletteOpen(true);
          searchRef.current?.focus();
        }
      } else if (event.key === "Escape" && isOpen && !event.isComposing) {
        event.preventDefault();
        closePalette(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [closePalette, setPaletteOpen]);

  function choose(action: () => void) {
    action();
    closePalette(true);
  }
  return (
    <div className="app-shell">
      <a
        className="skip-link no-print"
        href="#main-content"
        onClick={(event) => {
          // A raw hash would change the route in the desktop hash router.
          event.preventDefault();
          pageRef.current?.focus();
        }}
      >
        Skip to content
      </a>
      {!compact && (
        <aside
          className="sidebar desktop-sidebar"
          data-collapsed={!sidebarOpen}
        >
          <div className="sidebar-heading">
            {sidebarOpen && (
              <strong className="brand">
                <BrandMark />
              </strong>
            )}
            <Button
              type="button"
              variant="ghost"
              size="icon"
              className="sidebar-toggle"
              onClick={() => setPreferences({ sidebarOpen: !sidebarOpen })}
              aria-label={sidebarOpen ? "Collapse sidebar" : "Expand sidebar"}
              aria-controls={sidebarOpen ? "desktop-navigation" : undefined}
              aria-expanded={sidebarOpen}
            >
              {sidebarOpen ? (
                <PanelLeftClose aria-hidden="true" className="size-5" />
              ) : (
                <PanelLeftOpen aria-hidden="true" className="size-5" />
              )}
            </Button>
          </div>
          {sidebarOpen && <Navigation id="desktop-navigation" />}
        </aside>
      )}
      <div className="workspace">
        <header className="topbar">
          <div className="topbar-start">
            {compact && <MobileNavigation />}
            <BusinessContext />
          </div>
          <Command
            className="topbar-search"
            label="Command palette"
            vimBindings={false}
            onBlur={(event) => {
              if (!event.currentTarget.contains(event.relatedTarget))
                closePalette();
            }}
          >
            <div className="topbar-search-field">
              <Search aria-hidden="true" size={17} />
              <Command.Input
                asChild
                ref={searchRef}
                value={search}
                onValueChange={(value) => {
                  setSearch(value);
                  setPaletteOpen(true);
                }}
                onFocus={() => setPaletteOpen(true)}
                onClick={() => setPaletteOpen(true)}
                onKeyDown={(event) => {
                  if (paletteOpen) return;
                  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                    event.preventDefault();
                    setPaletteOpen(true);
                  }
                  // When closed, keep native text-field behavior instead of cmdk's key handling.
                  if (["Enter", "Home", "End"].includes(event.key))
                    event.stopPropagation();
                }}
              >
                <input
                  placeholder="Search pages, themes, and languages…"
                  aria-keyshortcuts="Control+K Meta+K"
                  aria-expanded={paletteOpen}
                  {...(!paletteOpen && { "aria-activedescendant": undefined })}
                />
              </Command.Input>
              <kbd aria-hidden="true">Ctrl / ⌘ K</kbd>
            </div>
            {/* cmdk needs the list mounted to track filtered and selected items. */}
            <div
              className="palette-panel no-print"
              id="command-palette"
              hidden={!paletteOpen}
              onMouseDown={(event) => {
                if (
                  event.target instanceof Element &&
                  event.target.closest("[cmdk-item]")
                ) {
                  event.preventDefault();
                }
              }}
            >
              <Command.List label="Matching commands">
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
                  {themes.map(({ value }) => (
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
                  {languages.map(({ value, label, keyword }) => (
                    <Command.Item
                      key={value}
                      keywords={["language", keyword]}
                      onSelect={() =>
                        choose(() => setPreferences({ language: value }))
                      }
                    >
                      {label}
                    </Command.Item>
                  ))}
                </Command.Group>
              </Command.List>
              <button
                type="button"
                onClick={() => closePalette(true)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") event.stopPropagation();
                }}
              >
                Close commands
              </button>
            </div>
          </Command>
          <HeaderActions />
        </header>
        <main
          className="page-scroll"
          id="main-content"
          ref={pageRef}
          tabIndex={-1}
        >
          <div className="page-content">
            <Outlet />
          </div>
        </main>
      </div>
    </div>
  );
}
