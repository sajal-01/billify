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
  Archive,
  HeartPulse,
  Bell,
  Boxes,
  ChartNoAxesColumn,
  ChevronRight,
  CreditCard,
  Factory,
  Languages,
  LayoutDashboard,
  Monitor,
  Moon,
  MessagesSquare,
  Package,
  PenLine,
  Pin,
  PinOff,
  ReceiptText,
  Search,
  Settings,
  ShoppingCart,
  Sun,
  SunMoon,
  Trash2,
  UserRound,
  UsersRound,
} from "lucide-react";
import { Link, NavLink, Outlet, useLocation, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";

import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useAuthSession, useLogout } from "@/features/auth/auth-api";
import { DevBadge } from "@/features/edition/DeveloperSection";
import { useEdition } from "@/features/edition/api/edition-api";
import { BusinessSwitcher } from "@/features/settings/components/BusinessSwitcher";
import {
  useArchiveWallyConversation,
  useCreateWallyConversation,
  useDeleteWallyConversation,
  useWallyConversationPages,
} from "@/features/wally/api/wally-api";
import { WallyLauncher } from "@/features/wally/WallyLauncher";
import { NotificationButton } from "@/features/notifications/NotificationButton";
import {
  BannerArea,
  EssentialUpdateBanner,
} from "@/features/notifications/BannerArea";
import { ToastViewport } from "@/features/notifications/ToastViewport";
import { useNotificationSettingsSync } from "@/features/notifications/api/notifications-api";
import { loadPersistedNotifications } from "@/features/notifications/notification-state";
import { useDueBillNotificationsOnOpen } from "@/features/notifications/useDueBillNotificationsOnOpen";
import { useRecurringInvoicesOnOpen } from "@/features/operations/useRecurringInvoicesOnOpen";
import { UpdateHeaderButton } from "@/features/updates/components/UpdateHeaderButton";
import { UpdateRequiredScreen } from "@/features/updates/components/UpdateRequiredScreen";
import {
  useUpdateStatus,
  useUpdateStatusBridge,
} from "@/features/updates/api/updates-api";
import { Button } from "@/components/ui/button";
import { hint } from "@/lib/common/hint";
import { formatDate } from "@/lib/format";
import { i18n as appI18n } from "@/lib/i18n";
import { createFeatureQueryKeys } from "@/lib/ipc/query-keys";
import { unwrapCommand, useAppInfo } from "@/lib/ipc";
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
    { label: "POS counter", to: "/pos" },
    { label: "IRN pending", to: "/sales/irn-pending" },
    { label: "New invoice", to: "/sales/new" },
    { label: "Proforma invoice", to: "/sales/new?docType=proforma_invoice" },
    { label: "Quotations", to: "/sales/new?docType=quotation" },
    { label: "Delivery challans", to: "/sales/new?docType=delivery_challan" },
    { label: "Sales orders", to: "/sales/new?docType=sales_order" },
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
  items: [
    { label: "Item catalog", to: "/items" },
    { label: "Price lists & schemes", to: "/pricing" },
  ],
  inventory: [
    { label: "Stock summary", to: "/inventory" },
    { label: "Stock transfers", to: "/inventory/transfers" },
    { label: "Batches & expiry", to: "/inventory/batches" },
    { label: "Stock analytics", to: "/inventory/analytics" },
  ],
  production: [
    { label: "Production orders", to: "/production" },
    { label: "New production order", to: "/production/orders/new" },
  ],
  payments: [
    { label: "Payments", to: "/payments" },
    { label: "Payment reminders", to: "/reminders" },
    { label: "Bank & reconciliation", to: "/banking" },
    { label: "Expenses", to: "/expenses" },
  ],
  reports: [{ label: "Reports", to: "/reports" }],
  settings: [
    { label: "Settings", to: "/settings" },
    { label: "Business profile", to: "/settings?section=business-profile" },
    { label: "Data backup", to: "/settings?section=data-backup" },
    { label: "Users & roles", to: "/settings?section=users" },
    { label: "Approvals", to: "/settings?section=approvals" },
    { label: "Audit log", to: "/settings?section=audit-log" },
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

/**
 * Every top-level route that belongs to a rail section. Sidebar destinations
 * such as `/pos`, `/pricing`, `/reminders` and `/banking` do not share their
 * section's name, so the pathname alone cannot be matched against `sections`.
 */
const sectionPathPrefixes: Record<AppSection, readonly string[]> = {
  dashboard: ["/"],
  sales: ["/sales", "/pos"],
  purchases: ["/purchases"],
  parties: ["/parties"],
  items: ["/items", "/pricing"],
  inventory: ["/inventory"],
  production: ["/production"],
  payments: ["/payments", "/reminders", "/banking", "/expenses"],
  reports: ["/reports"],
  settings: ["/settings"],
};

function normalizePathname(pathname: string): string {
  const trimmed = pathname.replace(/\/+$/, "");
  return trimmed === "" ? "/" : trimmed;
}

function sectionFromPath(pathname: string): AppSection {
  const normalized = normalizePathname(pathname);
  let best: { section: AppSection; length: number } = {
    section: "dashboard",
    length: 0,
  };
  for (const section of sections) {
    for (const prefix of sectionPathPrefixes[section]) {
      if (prefix === "/") continue;
      if (
        normalized === prefix ||
        normalized.startsWith(`${prefix}/`)
      ) {
        if (prefix.length > best.length) {
          best = { section, length: prefix.length };
        }
      }
    }
  }
  return best.section;
}

/**
 * A sidebar row is active only when both its pathname and its query
 * parameters match the current location. Exact matching keeps a single row
 * highlighted on `/sales/new?docType=...` and `/settings?section=...`.
 */
function isDestinationActive(
  pathname: string,
  search: string,
  to: string,
): boolean {
  const [toPath, toQuery = ""] = to.split("?");
  if (normalizePathname(pathname) !== normalizePathname(toPath)) return false;
  const target = new URLSearchParams(toQuery);
  const current = new URLSearchParams(search);
  const keys = new Set([...target.keys(), ...current.keys()]);
  for (const key of keys) {
    if ((target.get(key) ?? null) !== (current.get(key) ?? null)) return false;
  }
  return true;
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
  "inline-flex items-center justify-center bg-transparent p-1 text-sm font-medium text-[var(--chrome-fg)] hover:bg-[var(--chrome-hover)] focus-visible:outline-1 focus-visible:-outline-offset-1 focus-visible:outline-[var(--chrome-fg)] aria-expanded:bg-[var(--chrome-selected)]";
const headerIconButtonClass = cn(
  headerButtonClass,
  "size-8 min-h-0 min-w-0 rounded-full border-0 p-0",
);
const themes = [
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
  { value: "system", label: "System", icon: Monitor },
] as const;
const languages = [
  { value: "en", label: "English", keyword: "English" },
  { value: "hi", label: "हिन्दी", keyword: "Hindi" },
] as const;

const i18nProps = { i18n: appI18n };

export function HeaderActions() {
  const { theme, language, setPreferences } = useUIStore();
  const appInfo = useAppInfo();
  const themeIndex = themes.findIndex(({ value }) => value === theme);
  const currentTheme = themes[themeIndex] ?? themes[0];
  const nextTheme = themes[(themeIndex + 1) % themes.length] ?? themes[0];
  const ThemeIcon = currentTheme.icon;

  return (
    <div className="topbar-actions">
      <span
        data-testid="app-version-chip"
        className="mx-1 inline-flex h-6 shrink-0 items-center rounded-full border border-[var(--chrome-hover)] px-1.5 text-[11px] font-medium tabular-nums text-[var(--chrome-fg)]"
        title={
          appInfo.data?.version
            ? `Billify version ${appInfo.data.version}`
            : undefined
        }
      >
        v{appInfo.data?.version ?? "—"}
      </span>
      {__BILLIFY_DEV__ ? <DevBadge /> : null}
      <UpdateHeaderButton />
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

function roleLabel(role: string | undefined): string {
  switch (role) {
    case "accountant":
      return "Accountant";
    case "cashier":
      return "Cashier";
    case "stock_keeper":
      return "Stock keeper";
    default:
      return "Shop owner";
  }
}

export function RailAccountMenu() {
  const { data: session } = useAuthSession();
  const logout = useLogout();
  const navigate = useNavigate();
  const { theme, setPreferences } = useUIStore();
  const { t } = useTranslation(undefined, i18nProps);
  const editionQuery = useEdition();
  const username = session?.user?.username ?? "You";
  const initials = Array.from(username.trim())
    .slice(0, 2)
    .join("")
    .toUpperCase();
  const editionInfo = editionQuery.data;
  let planLine: string | null = null;
  if (editionInfo) {
    const editionLabel =
      editionInfo.edition === "cloud"
        ? t("edition.cloud")
        : t("edition.free");
    const planKey = editionInfo.plan_name.trim().toLowerCase();
    const planLabel =
      planKey === "offline"
        ? t("edition.plan.offline")
        : planKey === "active"
          ? t("edition.plan.active")
          : editionInfo.plan_name;
    const statusKey = editionInfo.status.trim().toLowerCase();
    const statusPart =
      statusKey && statusKey !== "active"
        ? ` · ${t(`edition.status.${statusKey}`, {
            defaultValue: editionInfo.status,
          })}`
        : "";
    const sourcePart =
      editionInfo.edition === "cloud" && editionInfo.source === "developer"
        ? ` (${t("edition.source.developer")})`
        : "";
    planLine = `${editionLabel} · ${planLabel}${statusPart}${sourcePart}`;
  }

  return (
    <div className="rail-account-menu">
      <DropdownMenu>
        <DropdownMenuTrigger
          className="rail-account-trigger"
          aria-label="You — account menu"
          {...hint("Account menu")}
        >
          <span aria-hidden="true">{initials || "U"}</span>
        </DropdownMenuTrigger>
        <DropdownMenuContent side="right" align="end" className="w-56">
          <DropdownMenuGroup>
            <DropdownMenuLabel className="truncate">
              {username}
              {planLine && (
                <span className="block text-xs font-normal text-muted-foreground">
                  {planLine}
                </span>
              )}
              <span className="block text-xs font-normal text-muted-foreground">
                {roleLabel(session?.user?.role)}
              </span>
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
          <DropdownMenuItem onClick={() => navigate("/system-health")}>
            <HeartPulse aria-hidden="true" /> System health
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => navigate("/notifications")}>
            <Bell aria-hidden="true" /> Notifications
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>
              <SunMoon aria-hidden="true" /> Theme
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent>
              <DropdownMenuRadioGroup
                value={theme}
                onValueChange={(value) => {
                  if (
                    value === "light" ||
                    value === "dark" ||
                    value === "system"
                  )
                    setPreferences({ theme: value });
                }}
              >
                {themes.map(({ value, label, icon: Icon }) => (
                  <DropdownMenuRadioItem key={value} value={value}>
                    <Icon aria-hidden="true" /> {label}
                  </DropdownMenuRadioItem>
                ))}
              </DropdownMenuRadioGroup>
            </DropdownMenuSubContent>
          </DropdownMenuSub>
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
        aria-label="Search"
        {...hint("Search", "Mod+K")}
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

const recentChatFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
});

const CHATS_PAGE_SIZE = 20;
/** Pixels from the end at which the next page starts loading. */
const CHATS_LOAD_MARGIN = 80;

function chatUpdatedLabel(iso: string): string {
  const time = Date.parse(iso);
  return Number.isFinite(time) ? recentChatFormat.format(time) : "";
}

/** Full-width pill that starts a fresh Wally thread. */
function NewChatButton({ onDestination }: { onDestination?: () => void }) {
  const navigate = useNavigate();
  const createConversation = useCreateWallyConversation();

  const startNewChat = async () => {
    try {
      const created = await createConversation.mutateAsync();
      onDestination?.();
      void navigate(`/wally?chat=${encodeURIComponent(created.id)}`);
    } catch {
      // Keep the sidebar usable; the chat screen reports its own errors.
    }
  };

  return (
    <Button
      type="button"
      variant="ghost"
      className="h-8 shrink-0 gap-1.5 rounded-full border-0 bg-[color-mix(in_srgb,var(--primary)_16%,transparent)] px-3 text-xs font-semibold text-[var(--chrome-fg)] hover:bg-[color-mix(in_srgb,var(--primary)_26%,transparent)]"
      aria-label="New chat"
      title="New chat"
      disabled={createConversation.isPending}
      onClick={() => void startNewChat()}
    >
      <PenLine aria-hidden="true" className="size-3.5" />
      <span>New</span>
    </Button>
  );
}

/** Recent Wally threads, shared by every section panel. */
function RecentChats({ onDestination }: { onDestination?: () => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const conversations = useWallyConversationPages(CHATS_PAGE_SIZE);
  const archiveConversation = useArchiveWallyConversation();
  const deleteConversation = useDeleteWallyConversation();
  const items =
    conversations.data?.pages
      .flatMap((page) => (Array.isArray(page?.items) ? page.items : []))
      .filter((item) => item && typeof item.id === "string") ?? [];
  const hasMore = conversations.hasNextPage;

  // Reaching the bottom of the panel loads the next (older) page.
  const loadMore = useCallback(() => {
    if (!conversations.hasNextPage || conversations.isFetchingNextPage) return;
    void conversations.fetchNextPage();
  }, [conversations]);

  return (
    <div className="recent-chats">
      <Button
        type="button"
        variant="ghost"
        className="mb-2 flex w-full items-center justify-between gap-2 rounded-full px-4 text-sm font-medium hover:bg-[var(--chrome-hover)]"
        onClick={() => {
          onDestination?.();
          void navigate("/wally?view=archived");
        }}
      >
        <span>Archived chats</span>
        <Archive aria-hidden="true" className="size-4" />
      </Button>
      <Collapsible defaultOpen className="recent-chats-collapsible">
        <CollapsibleTrigger className="recent-chats-trigger group/recent-chats">
          <span>{t("wally.recentChats")}</span>
          <span className="flex shrink-0 items-center gap-0.5">
            <MessagesSquare aria-hidden="true" className="size-3.5" />
            <ChevronRight
              aria-hidden="true"
              className="size-3.5 shrink-0 transition-transform group-aria-expanded/recent-chats:rotate-90"
            />
          </span>
        </CollapsibleTrigger>
        <CollapsibleContent className="recent-chats-content">
          {conversations.isPending ? (
            <p className="m-0 px-1 py-1 text-xs text-muted-foreground">
              {t("wally.loadingChats")}
            </p>
          ) : items.length === 0 ? (
            <p className="m-0 px-1 py-1 text-xs text-muted-foreground">
              {t("wally.noHistory")}
            </p>
          ) : (
            <div
              className="recent-chats-list"
              onScroll={(event) => {
                const node = event.currentTarget;
                if (
                  node.scrollHeight - node.scrollTop - node.clientHeight <
                  CHATS_LOAD_MARGIN
                )
                  loadMore();
              }}
            >
              {items.map((item) => (
                <div key={item.id} className="recent-chats-item group/recent">
                  <NavLink
                    to={`/wally?chat=${encodeURIComponent(item.id)}`}
                    className="recent-chats-link"
                    title={item.title}
                  >
                    <strong className="recent-chats-title">{item.title}</strong>
                    {item.updated_at && (
                      <span className="recent-chats-date">
                        {chatUpdatedLabel(item.updated_at)}
                      </span>
                    )}
                  </NavLink>
                  <div className="recent-chats-actions">
                    <button
                      type="button"
                      className="recent-chats-action"
                      aria-label={`Archive ${item.title}`}
                      title="Archive chat"
                      disabled={archiveConversation.isPending}
                      onClick={() =>
                        archiveConversation.mutate({
                          id: item.id,
                          archived: true,
                        })
                      }
                    >
                      <Archive aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      className="recent-chats-action"
                      aria-label={`Delete ${item.title}`}
                      title="Delete chat"
                      disabled={deleteConversation.isPending}
                      onClick={() => deleteConversation.mutate(item.id)}
                    >
                      <Trash2 aria-hidden="true" />
                    </button>
                  </div>
                </div>
              ))}
              {hasMore && (
                <p className="recent-chats-more" aria-live="polite">
                  {conversations.isFetchingNextPage
                    ? t("wally.loadingChats")
                    : "Scroll for older chats"}
                </p>
              )}
            </div>
          )}
        </CollapsibleContent>
      </Collapsible>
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
  pathname,
  locationSearch,
}: {
  section: AppSection;
  view: "menu" | "activity";
  setView: (view: "menu" | "activity") => void;
  scope: { businessId: string; financialYearId: string } | null;
  searchPalette: ReactNode;
  open: boolean;
  onDestination: () => void;
  pathname: string;
  locationSearch: string;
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
          <NewChatButton onDestination={onDestination} />
          <button
            type="button"
            className="sidebar-action-button"
            aria-label="Activity view"
            {...hint("Activity view", "Mod+Alt+U")}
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
          <h2 className="secondary-sidebar-section-heading">Activity</h2>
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
          <h2 className="secondary-sidebar-section-heading">
            {t(`navigation.${section}`)}
          </h2>
          <div className="secondary-sidebar-links">
            {sectionDestinations[section].map(({ label, to }) => {
              const active = isDestinationActive(pathname, locationSearch, to);
              return (
                <Link
                  key={to}
                  to={to}
                  aria-current={active ? "page" : undefined}
                  className={cn(
                    "secondary-sidebar-link",
                    active && "active",
                  )}
                >
                  <span>{label}</span>
                </Link>
              );
            })}
          </div>
          <RecentChats onDestination={onDestination} />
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
  const { pathname, search: locationSearch } = useLocation();
  const pageRef = useRef<HTMLElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [search, setSearch] = useState("");
  // While scanning sections from the rail the URL has not changed yet, so the
  // panel shows the chosen section until a destination is opened. Keying the
  // override to the pathname makes the URL win as soon as it changes.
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
  useDueBillNotificationsOnOpen();
  useRecurringInvoicesOnOpen();
  useNotificationSettingsSync();
  useUpdateStatusBridge();
  const updateStatusQuery = useUpdateStatus();
  useEffect(() => {
    void loadPersistedNotifications();
  }, []);
  const updateRequired = updateStatusQuery.data?.update_required === true;
  const allowBackupAccess =
    (normalizePathname(pathname) === "/settings" &&
      new URLSearchParams(locationSearch).get("section") === "data-backup") ||
    normalizePathname(pathname) === "/settings/data-backup";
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
  if (updateRequired && !allowBackupAccess) {
    return (
      <>
        <UpdateRequiredScreen />
        <ToastViewport />
      </>
    );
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
      <BannerArea />
      <EssentialUpdateBanner />
      <div className="shell-body">
        <aside className="primary-rail" aria-label="Primary navigation">
          <nav className="primary-rail-nav" aria-label="App sections">
            {sections
              .filter((section) => section !== "settings")
              .map((section) => {
                const Icon = navigationIcons[section];
                const label = t(`navigation.${section}`);
                return (
                  <button
                    key={section}
                    type="button"
                    className={`primary-rail-button${activeSection === section ? "active" : ""}`}
                    aria-label={label}
                    aria-pressed={activeSection === section}
                    {...hint(label, sectionShortcuts[section])}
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
            pathname={pathname}
            locationSearch={locationSearch}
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
          <WallyLauncher />
        </div>
      </div>
      <ToastViewport />
    </div>
  );
}
