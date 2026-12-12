// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  useCallback,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
  type RefObject,
} from "react";
import { useQuery } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { Command } from "cmdk";
import {
  Activity as ActivityIcon,
  Boxes,
  ChartNoAxesColumn,
  CreditCard,
  Factory,
  Languages,
  LayoutDashboard,
  Monitor,
  Moon,
  Package,
  Pin,
  PinOff,
  ReceiptText,
  Search,
  Settings,
  ShoppingCart,
  Sun,
  UserRound,
  UsersRound,
} from "lucide-react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";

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
import { BusinessSwitcher } from "@/features/settings/components/BusinessSwitcher";
import { NotificationButton } from "@/features/notifications/NotificationButton";
import { formatDate } from "@/lib/format";
import { createFeatureQueryKeys } from "@/lib/ipc/query-keys";
import { unwrapCommand } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { useUIStore } from "@/stores/ui-store";
import { commands } from "@/types/generated/bindings";
import { AppChromeHeader } from "../AppChromeHeader";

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

type AppSection = (typeof sections)[number];
type SectionDestination = { label: string; to: string };

const sectionDestinations: Record<AppSection, SectionDestination[]> = {
  dashboard: [{ label: "Overview", to: "/" }],
  sales: [
    { label: "Sales invoices", to: "/sales" },
    { label: "New invoice", to: "/sales/new" },
    { label: "Proforma invoice", to: "/sales/new?docType=proforma_invoice" },
    { label: "Quotations", to: "/sales/new?docType=quotation" },
    { label: "Delivery challans", to: "/sales/new?docType=delivery_challan" },
  ],
  purchases: [
    { label: "Purchase register", to: "/purchases" },
    { label: "Record purchase", to: "/purchases/new" },
    {
      label: "Purchase orders",
      to: "/purchases/new?docType=purchase_order",
    },
  ],
  parties: [{ label: "Party register", to: "/parties" }],
  items: [{ label: "Item catalog", to: "/items" }],
  inventory: [{ label: "Stock summary", to: "/inventory" }],
  production: [
    { label: "Production orders", to: "/production" },
    { label: "New production order", to: "/production/orders/new" },
  ],
  payments: [{ label: "Payments", to: "/payments" }],
  reports: [{ label: "Reports", to: "/reports" }],
  settings: [
    { label: "Settings", to: "/settings" },
    { label: "Business profile", to: "/settings?section=business-profile" },
    { label: "Data backup", to: "/settings?section=data-backup" },
  ],
};

const sectionShortcuts: Record<AppSection, string> = {
  dashboard: "Alt+1",
  sales: "Alt+2",
  purchases: "Alt+3",
  parties: "Alt+4",
  items: "Alt+5",
  inventory: "Alt+6",
  production: "Alt+7",
  payments: "Alt+8",
  reports: "Alt+9",
  settings: "Alt+0",
};

const dashboardKeys = createFeatureQueryKeys("dashboard");

function sectionFromPath(pathname: string): AppSection {
  const pathSection = pathname.split("/").filter(Boolean)[0];
  return sections.find((section) => section === pathSection) ?? "dashboard";
}

const navigationIcons = {
  dashboard: LayoutDashboard,
  sales: ReceiptText,
  purchases: ShoppingCart,
  parties: UsersRound,
  items: Package,
  inventory: Boxes,
  production: Factory,
  payments: CreditCard,
  reports: ChartNoAxesColumn,
  settings: Settings,
} satisfies Record<(typeof sections)[number], typeof LayoutDashboard>;

const compactQuery = "(max-width: 768px)";
const headerButtonClass =
  "inline-flex items-center justify-center bg-transparent p-1 text-sm font-medium text-[var(--header-foreground)] hover:bg-[var(--header-hover)] focus-visible:outline-1 focus-visible:-outline-offset-1 focus-visible:outline-[var(--header-foreground)] aria-expanded:bg-[var(--header-hover)]";
const headerIconButtonClass = cn(
  headerButtonClass,
  "size-8 min-h-0 min-w-0 rounded-full border-0 p-0",
);
const themes = [
  { value: "system", label: "System", icon: Monitor },
  { value: "dark", label: "Dark", icon: Moon },
  { value: "light", label: "Light", icon: Sun },
] as const;
const languages = [
  { value: "en", label: "English", keyword: "English" },
  { value: "hi", label: "हिन्दी", keyword: "Hindi" },
] as const;

function HeaderActions() {
  const { theme, language, setPreferences } = useUIStore();
  const themeIndex = themes.findIndex(({ value }) => value === theme);
  const currentTheme = themes[themeIndex] ?? themes[0];
  const nextTheme = themes[(themeIndex + 1) % themes.length] ?? themes[0];
  const ThemeIcon = currentTheme.icon;

  return (
    <div className="topbar-actions">
      <NotificationButton />
      <DropdownMenu>
        <DropdownMenuTrigger
          className={headerIconButtonClass}
          aria-label="Change language"
          title="Change language"
        >
          <Languages aria-hidden="true" size={16} />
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
      <button
        type="button"
        className={headerIconButtonClass}
        aria-label={`Theme: ${currentTheme.label} (switch to ${nextTheme.label})`}
        title={`Theme: ${currentTheme.label} — switch to ${nextTheme.label}`}
        onClick={() => setPreferences({ theme: nextTheme.value })}
      >
        <ThemeIcon aria-hidden="true" size={16} />
      </button>
    </div>
  );
}

function RailAccountMenu() {
  const { data: session } = useAuthSession();
  const logout = useLogout();
  const navigate = useNavigate();
  const username = session?.user?.username ?? "You";
  const initials = Array.from(username.trim())
    .slice(0, 2)
    .join("")
    .toUpperCase();

  return (
    <div className="rail-account-menu">
      <DropdownMenu>
        <DropdownMenuTrigger
          className="rail-account-trigger"
          aria-label="You — account menu"
          title={`${username} · Account menu`}
        >
          <span aria-hidden="true">{initials || "U"}</span>
        </DropdownMenuTrigger>
        <DropdownMenuContent side="right" align="end" className="w-56">
          <DropdownMenuGroup>
            <DropdownMenuLabel className="truncate">
              {username}
            </DropdownMenuLabel>
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            onClick={() => navigate("/settings?section=business-profile")}
          >
            <UserRound aria-hidden="true" /> Profile
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => navigate("/settings")}>
            <Settings aria-hidden="true" /> Settings
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => navigate("/notifications")}>
            <ActivityIcon aria-hidden="true" /> Notifications
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            variant="destructive"
            disabled={logout.isPending}
            onClick={() => logout.mutate()}
          >
            {logout.isPending ? "Logging out…" : "Log out"}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {logout.isError && (
        <p className="rail-account-error" role="alert">
          {logout.error instanceof Error
            ? `Could not log out: ${logout.error.message}`
            : "Could not log out. Try again."}
        </p>
      )}
    </div>
  );
}

function SearchPalette({
  open,
  onOpenChange,
  search,
  setSearch,
  searchRef,
  onNavigate,
  setPreferences,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  search: string;
  setSearch: (value: string) => void;
  searchRef: RefObject<HTMLInputElement | null>;
  onNavigate: (to: string) => void;
  setPreferences: ReturnType<typeof useUIStore.getState>["setPreferences"];
}) {
  const { t } = useTranslation();
  useEffect(() => {
    if (!open) return;
    const frame = requestAnimationFrame(() => searchRef.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [open, searchRef]);

  return (
    <>
      <button
        type="button"
        className="sidebar-action-button"
        aria-label="Search · Ctrl+K"
        title="Search · Ctrl+K"
        aria-keyshortcuts="Control+K Meta+K"
        onClick={() => onOpenChange(true)}
      >
        <Search aria-hidden="true" size={18} />
      </button>
      <Dialog.Root open={open} onOpenChange={onOpenChange}>
        <Dialog.Portal>
          {open && <Dialog.Backdrop className="search-dialog-backdrop" />}
          {open && (
            <Dialog.Popup className="search-dialog-popup">
              <Dialog.Title className="sr-only">Search Billify</Dialog.Title>
              <Command label="Search Billify" className="search-dialog-command">
                <div className="search-dialog-field">
                  <Search aria-hidden="true" size={20} />
                  <Command.Input
                    ref={searchRef}
                    value={search}
                    onValueChange={setSearch}
                    placeholder="Search pages, actions, and records…"
                    className="search-dialog-input"
                    aria-keyshortcuts="Control+K Meta+K"
                  />
                  <kbd>Ctrl K</kbd>
                </div>
                <Command.List
                  label="Search results"
                  className="search-dialog-list"
                >
                  <Command.Empty>No matching pages or actions.</Command.Empty>
                  <Command.Group heading="Pages">
                    {sections.map((section) => (
                      <Command.Item
                        key={section}
                        value={`${section} ${sectionDestinations[section].map(({ label }) => label).join(" ")}`}
                        onSelect={() =>
                          onNavigate(
                            section === "dashboard" ? "/" : `/${section}`,
                          )
                        }
                      >
                        {t(`navigation.${section}`)}
                        <kbd>{sectionShortcuts[section]}</kbd>
                      </Command.Item>
                    ))}
                  </Command.Group>
                  <Command.Group heading="Quick actions">
                    {[
                      { label: "New sales invoice", to: "/sales/new" },
                      { label: "Record a purchase", to: "/purchases/new" },
                      { label: "Open notifications", to: "/notifications" },
                    ].map((item) => (
                      <Command.Item
                        key={item.to}
                        value={item.label}
                        onSelect={() => onNavigate(item.to)}
                      >
                        {item.label}
                        <kbd>Enter</kbd>
                      </Command.Item>
                    ))}
                  </Command.Group>
                  <Command.Group heading="Appearance">
                    {themes.map(({ value }) => (
                      <Command.Item
                        key={value}
                        onSelect={() => {
                          setPreferences({ theme: value });
                          onOpenChange(false);
                          setSearch("");
                        }}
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
                        onSelect={() => {
                          setPreferences({ language: value });
                          onOpenChange(false);
                          setSearch("");
                        }}
                      >
                        {label}
                      </Command.Item>
                    ))}
                  </Command.Group>
                </Command.List>
              </Command>
            </Dialog.Popup>
          )}
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}

function SidebarActivity({
  scope,
}: {
  scope: { businessId: string; financialYearId: string } | null;
}) {
  const [pinnedIds, setPinnedIds] = useState<string[]>([]);
  const query = useQuery({
    queryKey: scope
      ? dashboardKeys.scope(scope)
      : ["dashboard", "sidebar-activity", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.getDashboard(scope!.financialYearId)),
  });
  const invoices = query.data?.recent_invoices ?? [];
  const pinned = invoices.filter((invoice) => pinnedIds.includes(invoice.id));

  if (!scope) {
    return (
      <p className="sidebar-empty-state">
        Choose a business and financial year to view recent activity.
      </p>
    );
  }
  if (query.isPending)
    return <p className="sidebar-empty-state">Loading recent invoices…</p>;
  if (query.isError)
    return (
      <p className="sidebar-empty-state" role="alert">
        Could not load recent activity.
      </p>
    );
  if (invoices.length === 0)
    return (
      <p className="sidebar-empty-state">
        No recent invoices in this financial year.
      </p>
    );

  return (
    <div className="sidebar-activity-list">
      {pinned.length > 0 && (
        <section aria-label="Pinned invoices">
          <h3>Pinned</h3>
          {pinned.map((invoice) => (
            <ActivityInvoice
              key={invoice.id}
              invoice={invoice}
              pinned
              onTogglePin={() =>
                setPinnedIds((ids) => ids.filter((id) => id !== invoice.id))
              }
            />
          ))}
        </section>
      )}
      <section aria-label="Recent invoices">
        <h3>Recent invoices</h3>
        {invoices.map((invoice) => (
          <ActivityInvoice
            key={invoice.id}
            invoice={invoice}
            pinned={pinnedIds.includes(invoice.id)}
            onTogglePin={() =>
              setPinnedIds((ids) =>
                ids.includes(invoice.id)
                  ? ids.filter((id) => id !== invoice.id)
                  : [...ids, invoice.id],
              )
            }
          />
        ))}
      </section>
    </div>
  );
}

function ActivityInvoice({
  invoice,
  pinned,
  onTogglePin,
}: {
  invoice: {
    id: string;
    number: string;
    party: string;
    date: string;
    total: string;
  };
  pinned: boolean;
  onTogglePin: () => void;
}) {
  return (
    <div className="activity-invoice-row">
      <NavLink
        to={`/sales/${encodeURIComponent(invoice.id)}`}
        className="activity-invoice-link"
      >
        <strong>{invoice.number || "Sales invoice"}</strong>
        <span>
          {invoice.party} · {formatDate(invoice.date)}
        </span>
      </NavLink>
      <button
        type="button"
        className="activity-pin-button"
        aria-label={`${pinned ? "Unpin" : "Pin"} invoice ${invoice.number}`}
        title={pinned ? "Unpin invoice" : "Pin invoice"}
        aria-pressed={pinned}
        onClick={onTogglePin}
      >
        {pinned ? (
          <PinOff aria-hidden="true" size={15} />
        ) : (
          <Pin aria-hidden="true" size={15} />
        )}
      </button>
    </div>
  );
}

function SecondarySidebar({
  section,
  view,
  setView,
  scope,
  searchPalette,
  open,
  onDestination,
}: {
  section: AppSection;
  view: "menu" | "activity";
  setView: (view: "menu" | "activity") => void;
  scope: { businessId: string; financialYearId: string } | null;
  searchPalette: ReactNode;
  open: boolean;
  onDestination: () => void;
}) {
  const { t } = useTranslation();
  return (
    <aside
      id="workspace-secondary-sidebar"
      inert={!open}
      aria-hidden={!open}
      onClick={(event) => {
        if (event.target instanceof Element && event.target.closest("a[href]"))
          onDestination();
      }}
      className="secondary-sidebar"
      aria-label="Workspace navigation"
    >
      <div className="secondary-sidebar-header">
        <BusinessSwitcher />
        <div className="secondary-sidebar-actions">
          {searchPalette}
          <button
            type="button"
            className="sidebar-action-button"
            aria-label="Activity view · Ctrl+Alt+U"
            title="Activity view · Ctrl+Alt+U"
            aria-keyshortcuts="Control+Alt+U"
            aria-pressed={view === "activity"}
            onClick={() => setView(view === "activity" ? "menu" : "activity")}
          >
            <ActivityIcon aria-hidden="true" size={18} />
          </button>
        </div>
      </div>
      {view === "activity" ? (
        <section
          className="secondary-sidebar-content"
          aria-label="Activity history"
        >
          <h2>Activity</h2>
          <p className="sidebar-section-description">
            Recent posted sales invoices
          </p>
          <SidebarActivity scope={scope} />
        </section>
      ) : (
        <nav
          className="secondary-sidebar-content"
          aria-label={`${t(`navigation.${section}`)} menu`}
        >
          <h2>{t(`navigation.${section}`)}</h2>
          <div className="secondary-sidebar-links">
            {sectionDestinations[section].map(({ label, to }) => (
              <NavLink
                key={to}
                to={to}
                className={({ isActive }) =>
                  `secondary-sidebar-link${isActive ? "active" : ""}`
                }
              >
                <span>{label}</span>
              </NavLink>
            ))}
          </div>
        </nav>
      )}
    </aside>
  );
}

function subscribeToCompactLayout(callback: () => void) {
  const media = window.matchMedia(compactQuery);
  media.addEventListener("change", callback);
  return () => media.removeEventListener("change", callback);
}

export function AppShell() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const pageRef = useRef<HTMLElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [search, setSearch] = useState("");
  const [sectionOverride, setSectionOverride] = useState<{
    section: AppSection;
    pathname: string;
  } | null>(null);
  const activeSection =
    sectionOverride?.pathname === pathname
      ? sectionOverride.section
      : sectionFromPath(pathname);
  const [secondaryView, setSecondaryView] = useState<"menu" | "activity">(
    "menu",
  );
  const compact = useSyncExternalStore(
    subscribeToCompactLayout,
    () => window.matchMedia(compactQuery).matches,
    () => false,
  );
  const {
    sidebarOpen: desktopOpen,
    paletteOpen,
    activeBusinessId,
    activeFinancialYearId,
    setPreferences,
    setPaletteOpen,
  } = useUIStore();
  const [phoneOpen, setPhoneOpen] = useState(false);
  const open = compact ? phoneOpen : desktopOpen;
  const setOpen = useCallback(
    (next: boolean) => {
      if (compact) setPhoneOpen(next);
      else setPreferences({ sidebarOpen: next });
    },
    [compact, setPreferences],
  );
  const scope =
    activeBusinessId && activeFinancialYearId
      ? { businessId: activeBusinessId, financialYearId: activeFinancialYearId }
      : null;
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
      const key = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && key === "k") {
        event.preventDefault();
        if (isOpen) closePalette(true);
        else {
          setOpen(true);
          setPaletteOpen(true);
        }
        return;
      }
      if (event.ctrlKey && event.altKey && key === "u") {
        event.preventDefault();
        setSecondaryView((view) => (view === "activity" ? "menu" : "activity"));
        setOpen(true);
        return;
      }
      if (event.altKey && /^([0-9])$/.test(event.key)) {
        const index = event.key === "0" ? 9 : Number(event.key) - 1;
        const section = sections[index];
        if (!section) return;
        event.preventDefault();
        setSectionOverride({ section, pathname });
        setSecondaryView("menu");
        setOpen(true);
        return;
      }
      if (event.key === "Escape" && isOpen && !event.isComposing) {
        event.preventDefault();
        closePalette(true);
      } else if (event.key === "Escape" && compact && !event.isComposing) {
        setPhoneOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [closePalette, pathname, setPaletteOpen, setOpen, compact]);

  function navigateFromPalette(to: string) {
    setPaletteOpen(false);
    setSearch("");
    setSecondaryView("menu");
    setSectionOverride(null);
    if (compact) setPhoneOpen(false);
    void navigate(to);
  }
  return (
    <div className="app-shell" data-sidebar-open={open}>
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
      <AppChromeHeader sidebarOpen={open} onToggle={() => setOpen(!open)}>
        <HeaderActions />
      </AppChromeHeader>
      <div className="shell-body">
        <aside className="primary-rail" aria-label="Primary navigation">
          <nav className="primary-rail-nav" aria-label="App sections">
            {sections.map((section) => {
              const Icon = navigationIcons[section];
              const label = t(`navigation.${section}`);
              return (
                <button
                  key={section}
                  type="button"
                  className={`primary-rail-button${activeSection === section ? "active" : ""}`}
                  aria-label={label}
                  aria-pressed={activeSection === section}
                  aria-keyshortcuts={sectionShortcuts[section]}
                  title={`${label} · ${sectionShortcuts[section]}`}
                  onClick={() => {
                    setSectionOverride({ section, pathname });
                    setSecondaryView("menu");
                    setOpen(true);
                  }}
                >
                  <Icon aria-hidden="true" size={20} />
                </button>
              );
            })}
          </nav>
          <RailAccountMenu />
        </aside>
        {compact && open && (
          <button
            type="button"
            className="sidebar-scrim"
            aria-label="Close submenu sidebar"
            onClick={() => setPhoneOpen(false)}
          />
        )}
        <div className="secondary-clip">
          <SecondarySidebar
            open={open}
            onDestination={() => {
              if (compact) setPhoneOpen(false);
            }}
            section={activeSection}
            view={secondaryView}
            setView={setSecondaryView}
            scope={scope}
            searchPalette={
              <SearchPalette
                open={paletteOpen}
                onOpenChange={(open) => {
                  setPaletteOpen(open);
                  if (!open) setSearch("");
                }}
                search={search}
                setSearch={setSearch}
                searchRef={searchRef}
                onNavigate={navigateFromPalette}
                setPreferences={setPreferences}
              />
            }
          />
        </div>
        <div className="workspace">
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
    </div>
  );
}
