// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import {
  Link,
  Navigate,
  Outlet,
  useLocation,
  type RouteObject,
} from "react-router";
import { useTranslation } from "react-i18next";
import { RefreshCw } from "lucide-react";
import { AppShell } from "@/app/layout/AppShell/AppShell";
import { AuthGate } from "@/features/auth/AuthGate";
import { AuthPage } from "@/features/auth/AuthPage";
import { RouteError } from "@/components/common/ErrorBoundary";
import { useAppInfo, useDbHealth } from "@/lib/ipc";
import { useSetupStatus } from "@/features/setup/api/setup-api";
import { SetupWizardPage } from "@/features/setup/pages/SetupWizardPage";
import { useUIStore } from "@/stores/ui-store";
import { SalesPage } from "@/features/sales/pages/SalesPage";
import { SalesInvoiceEditorPage } from "@/features/sales/pages/SalesInvoiceEditorPage";
import { SalesInvoiceDetailPage } from "@/features/sales/pages/SalesInvoiceDetailPage";
import { PurchasesPage } from "@/features/purchases/pages/PurchasesPage";
import { PurchaseBillEditorPage } from "@/features/purchases/pages/PurchaseBillEditorPage";
import { PurchaseBillDetailPage } from "@/features/purchases/pages/PurchaseBillDetailPage";
import { PartiesPage } from "@/features/parties/pages/PartiesPage";
import { PartyDetailPage } from "@/features/parties/pages/PartyDetailPage";
import { PaymentsPage } from "@/features/payments/pages/PaymentsPage";
import { CatalogPage } from "@/features/catalog/pages/CatalogPage";
import { StockSummaryPage } from "@/features/inventory/pages/StockSummaryPage";
import { ItemStockLedgerPage } from "@/features/inventory/pages/ItemStockLedgerPage";
import { ProductionPage } from "@/features/production/pages/ProductionPage";
import { BomEditorPage } from "@/features/production/pages/BomEditorPage";
import { ProductionOrderEditorPage } from "@/features/production/pages/ProductionOrderEditorPage";
import { ProductionOrderDetailPage } from "@/features/production/pages/ProductionOrderDetailPage";
import { ReportsPage } from "@/features/reports/pages/ReportsPage";
import { SettingsPage } from "@/features/settings/pages/SettingsPage";
import { NotificationsPage } from "@/features/notifications/NotificationsPage";
import {
  DashboardBackupStatus,
  DashboardPage,
} from "@/features/dashboard/DashboardPage";

function ApplicationDiagnostics() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <details
      className="mt-6 space-y-3"
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary className="cursor-pointer font-medium">
        {t("dashboard.diagnostics")}
      </summary>
      {open && <DiagnosticChecks />}
    </details>
  );
}

type HealthCheckEvent = {
  healthy: boolean | null;
  timestamp: string;
  example: boolean;
};

const HEALTH_HISTORY_DAYS = 364;
const COMPLETED_HEALTH_DAYS = Math.round(HEALTH_HISTORY_DAYS * 0.7);
const EXAMPLE_FAILURES = new Set([42, 43, 117, 208, 209]);
const EXAMPLE_OFFLINE_DAYS = new Set([68, 147, 192]);
const EXAMPLE_HEALTH_HISTORY: HealthCheckEvent[] = Array.from(
  { length: COMPLETED_HEALTH_DAYS - 1 },
  (_, index) => ({
    healthy: EXAMPLE_OFFLINE_DAYS.has(index)
      ? null
      : !EXAMPLE_FAILURES.has(index),
    timestamp: new Date(
      Date.now() - (COMPLETED_HEALTH_DAYS - 1 - index) * 86_400_000,
    ).toISOString(),
    example: true,
  }),
);

function formatBytes(value: string | null | undefined) {
  if (value === null || value === undefined) return "Not available";
  const bytes = Number(value);
  if (!Number.isFinite(bytes) || bytes < 0) return "Not available";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let size = bytes / 1024;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(1)} ${units[unit]}`;
}

function DiagnosticChecks() {
  const info = useAppInfo();
  const health = useDbHealth();
  const [checkHistory, setCheckHistory] = useState<HealthCheckEvent[]>([]);
  const [initialCheckTimestamp] = useState(() => new Date().toISOString());
  const recentChecks = checkHistory.length
    ? checkHistory
    : health.data
      ? [
          ...EXAMPLE_HEALTH_HISTORY,
          {
            healthy: health.data.healthy,
            timestamp: initialCheckTimestamp,
            example: false,
          },
        ]
      : [];
  const checkDots = Array.from({ length: HEALTH_HISTORY_DAYS }, (_, index) =>
    index < recentChecks.length ? recentChecks[index] : undefined,
  );
  const [activePointIndex, setActivePointIndex] = useState<number | null>(null);
  const activeEvent =
    activePointIndex === null ? undefined : checkDots[activePointIndex];
  const activeTimestamp = activeEvent
    ? new Intl.DateTimeFormat(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      }).format(new Date(activeEvent.timestamp))
    : "";
  const activeMetrics = activeEvent
    ? activeEvent.example
      ? [
          {
            label: "Memory",
            value: `${96 + (((activePointIndex ?? 0) * 17) % 120)} MB (example)`,
            color: "bg-violet-400",
          },
          {
            label: "CPU time",
            value: `${8 + (((activePointIndex ?? 0) * 13) % 33)} ms (example)`,
            color: "bg-amber-400",
          },
          {
            label: "Network",
            value: "Local check · no transfer",
            color: "bg-cyan-400",
          },
        ]
      : [
          {
            label: "Memory",
            value: "Not collected",
            color: "bg-violet-400",
          },
          {
            label: "CPU time",
            value: "Not collected",
            color: "bg-amber-400",
          },
          {
            label: "Network",
            value: "Local check · no transfer",
            color: "bg-cyan-400",
          },
        ]
    : [];

  async function checkDatabase() {
    const previousResult = health.data?.healthy;
    const result = await health.refetch();
    if (result.isSuccess && result.data) {
      setCheckHistory((previous) => {
        const existing = previous.length
          ? previous
          : health.data
            ? [
                ...EXAMPLE_HEALTH_HISTORY,
                {
                  healthy: previousResult ?? result.data.healthy,
                  timestamp: new Date().toISOString(),
                  example: false,
                },
              ]
            : EXAMPLE_HEALTH_HISTORY;
        return [
          ...existing,
          {
            healthy: result.data.healthy,
            timestamp: new Date().toISOString(),
            example: false,
          },
        ].slice(-COMPLETED_HEALTH_DAYS);
      });
    }
  }

  return (
    <div className="space-y-3">
      <div className="diagnostic my-0 grid min-w-0 gap-5 rounded-b-none p-4 md:grid-cols-2 md:gap-6">
        <DashboardBackupStatus embedded />
        <section
          className="min-w-0 md:border-s md:ps-6"
          aria-label="Application information"
          role="region"
        >
          <h2 className="mb-3">Application information</h2>
          {info.isPending ? (
            <p role="status">Loading application information…</p>
          ) : info.isError ? (
            <div role="alert">
              <p>Unable to load application information.</p>
              <button
                onClick={() => {
                  void info.refetch();
                }}
              >
                Retry application information
              </button>
            </div>
          ) : (
            <dl className="m-0 grid grid-cols-2 gap-x-4 gap-y-3 text-sm">
              <div>
                <dt>App</dt>
                <dd className="mt-1 mb-0">{info.data.name}</dd>
              </div>
              <div>
                <dt>Version</dt>
                <dd className="mt-1 mb-0">{info.data.version}</dd>
              </div>
              <div>
                <dt>Database schema</dt>
                <dd className="mt-1 mb-0">v{info.data.schema_version}</dd>
              </div>
              <div>
                <dt>Device type</dt>
                <dd className="mt-1 mb-0 capitalize">
                  {info.data.platform} · {info.data.architecture}
                </dd>
              </div>
              <div>
                <dt>SQLite version</dt>
                <dd className="mt-1 mb-0">{info.data.sqlite_version}</dd>
              </div>
              <div>
                <dt>SQLite version</dt>
                <dd className="mt-1 mb-0">{info.data.sqlite_version}</dd>
              </div>
              <div>
                <dt>Database size</dt>
                <dd className="mt-1 mb-0">
                  {formatBytes(info.data.database_size_bytes)}
                  <span className="block text-xs text-muted-foreground">
                    SQLite page count × page size
                  </span>
                </dd>
              </div>
              <div>
                <dt>App executable</dt>
                <dd className="mt-1 mb-0">
                  {formatBytes(info.data.app_binary_size_bytes)}
                  <span className="block text-xs text-muted-foreground">
                    Bundle assets not included
                  </span>
                </dd>
              </div>
              <div>
                <dt>Network address</dt>
                <dd className="mt-1 mb-0">Not collected for privacy</dd>
              </div>
              <div className="col-span-2 min-w-0">
                <dt>Device ID</dt>
                <dd className="mt-1 mb-0 break-all">{info.data.device_id}</dd>
              </div>
            </dl>
          )}
        </section>
      </div>
      <section
        className="diagnostic my-0 flex min-w-0 flex-col rounded-t-none p-4"
        aria-label="Database health"
      >
        <h2 className="mb-3">Database health</h2>
        <button
          type="button"
          className="mb-3 inline-flex items-center justify-center gap-2 self-start"
          disabled={health.isFetching}
          onClick={() => {
            void checkDatabase();
          }}
        >
          <RefreshCw aria-hidden="true" className="size-4" />
          {health.isFetching ? "Refreshing…" : "Refresh"}
        </button>
        {health.isPending ? (
          <p role="status">Checking database…</p>
        ) : health.isError ? (
          <div role="alert" className="space-y-2">
            <p>Unable to check database health.</p>
            <button
              onClick={() => {
                void checkDatabase();
              }}
            >
              Retry database health
            </button>
          </div>
        ) : (
          <>
            <div
              role="group"
              aria-label="Database health by day; filled bars are recorded days and outlined bars are future days"
              className="grid w-full grid-flow-col grid-cols-[repeat(52,minmax(0,1fr))] grid-rows-7 gap-1 sm:gap-1.5"
            >
              {checkDots.map((event, index) => {
                const pointLabel = event
                  ? `${event.example ? "Example" : "Live"} check, ${event.healthy === null ? "unknown / offline" : event.healthy ? "passed" : "failed"}`
                  : "Future day, not reached yet";
                const statusColor =
                  event === undefined
                    ? "border border-dashed border-muted-foreground/50 bg-transparent"
                    : event.healthy === null
                      ? "bg-muted-foreground/40"
                      : event.healthy
                        ? "bg-success"
                        : "bg-destructive";
                return (
                  <span
                    key={`${event?.timestamp ?? "empty"}-${index}`}
                    tabIndex={event ? 0 : -1}
                    aria-label={pointLabel}
                    aria-describedby={
                      activePointIndex === index
                        ? `health-point-${index}`
                        : undefined
                    }
                    onFocus={() => setActivePointIndex(index)}
                    onBlur={() => setActivePointIndex(null)}
                    onMouseEnter={() => setActivePointIndex(index)}
                    onMouseLeave={() => setActivePointIndex(null)}
                    className={`group/bar relative block h-3 w-1.5 justify-self-center rounded-t-sm ring-offset-2 outline-none focus-visible:ring-2 focus-visible:ring-ring ${statusColor}`}
                  >
                    {activePointIndex === index && (
                      <span
                        id={`health-point-${index}`}
                        role="tooltip"
                        className="pointer-events-none absolute bottom-full left-1/2 z-50 mb-2 w-64 -translate-x-1/2 rounded-md border border-border bg-popover p-3 text-start text-xs text-popover-foreground shadow-lg"
                      >
                        <span className="mb-2 block font-semibold">
                          {event
                            ? event.example
                              ? "Example check"
                              : "Database check"
                            : "Future day"}
                        </span>
                        <span className="grid gap-1.5">
                          <span className="flex items-start gap-2">
                            <span className="mt-1 size-2 shrink-0 rounded-full bg-sky-400" />
                            <span>
                              <strong>Time:</strong>{" "}
                              {event ? activeTimestamp : "Not reached yet"}
                            </span>
                          </span>
                          <span className="flex items-start gap-2">
                            <span
                              className={`mt-1 size-2 shrink-0 rounded-full ${statusColor}`}
                            />
                            <span>
                              <strong>Health:</strong>{" "}
                              {event
                                ? event.healthy === null
                                  ? "Unknown / offline"
                                  : event.healthy
                                    ? "Passed"
                                    : "Failed"
                                : "Not reached yet"}
                            </span>
                          </span>
                          {activeMetrics.map((metric) => (
                            <span
                              key={metric.label}
                              className="flex items-start gap-2"
                            >
                              <span
                                className={`mt-1 size-2 shrink-0 rounded-full ${metric.color}`}
                              />
                              <span>
                                <strong>{metric.label}:</strong> {metric.value}
                              </span>
                            </span>
                          ))}
                          <span className="mt-1 border-t border-border pt-2 text-muted-foreground">
                            {event?.example
                              ? "Illustrative values, not measured telemetry."
                              : event
                                ? "Live quick_check result; system telemetry is not collected."
                                : "No health check recorded for this future day."}
                          </span>
                        </span>
                      </span>
                    )}
                  </span>
                );
              })}
            </div>
            <p className="mt-2 text-xs text-muted-foreground">
              Example history and representative metrics are illustrative; live
              checks record database health only.
            </p>
            <div
              className="mt-3 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted-foreground"
              aria-hidden="true"
            >
              <span className="inline-flex items-center gap-1.5">
                <span className="h-3 w-1.5 rounded-t-sm bg-success" />
                Passed
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="h-3 w-1.5 rounded-t-sm bg-destructive" />
                Failed
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="h-3 w-1.5 rounded-t-sm bg-muted-foreground/40" />
                Unknown / offline
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="h-3 w-1.5 rounded-t-sm border border-dashed border-muted-foreground/50" />
                Future
              </span>
            </div>
            <span className="sr-only" role="status">
              {health.data.healthy
                ? "Database quick_check passed"
                : "Database quick_check failed"}
            </span>
          </>
        )}
      </section>
    </div>
  );
}

function SetupGuard() {
  const location = useLocation();
  const status = useSetupStatus();
  const activeBusinessId = useUIStore((s) => s.activeBusinessId);
  const activeFinancialYearId = useUIStore((s) => s.activeFinancialYearId);
  const setActiveContext = useUIStore((s) => s.setActiveContext);

  useEffect(() => {
    if (!status.data?.is_complete) return;
    const bId = status.data.business_id ?? null;
    const fyId = status.data.financial_year_id ?? null;
    if (bId !== activeBusinessId || fyId !== activeFinancialYearId) {
      setActiveContext(bId, fyId);
    }
  }, [status.data, activeBusinessId, activeFinancialYearId, setActiveContext]);

  if (status.isPending) {
    return <p role="status">Checking business setup…</p>;
  }
  if (status.isError) {
    return (
      <div role="alert">
        <p>Unable to verify business setup status.</p>
        <button
          type="button"
          onClick={() => {
            void status.refetch();
          }}
        >
          Retry setup check
        </button>
      </div>
    );
  }

  const onSetupRoute = location.pathname === "/setup";
  if (!status.data.is_complete && !onSetupRoute) {
    return <Navigate to="/setup" replace />;
  }
  if (status.data.is_complete && onSetupRoute) {
    return <Navigate to="/" replace />;
  }
  return <Outlet />;
}

export const routes: RouteObject[] = [
  {
    path: "login",
    element: (
      <AuthGate guest>
        <AuthPage key="login" mode="login" />
      </AuthGate>
    ),
  },
  {
    path: "signup",
    element: (
      <AuthGate guest>
        <AuthPage key="signup" mode="signup" />
      </AuthGate>
    ),
  },
  {
    element: (
      <AuthGate>
        <AppShell />
      </AuthGate>
    ),
    errorElement: <RouteError />,
    children: [
      {
        element: <SetupGuard />,
        children: [
          { path: "setup", element: <SetupWizardPage /> },
          {
            index: true,
            element: (
              <>
                <DashboardPage />
                <ApplicationDiagnostics />
              </>
            ),
          },
          { path: "sales", element: <SalesPage /> },
          { path: "sales/new", element: <SalesInvoiceEditorPage /> },
          { path: "sales/:invoiceId", element: <SalesInvoiceDetailPage /> },
          {
            path: "sales/:invoiceId/edit",
            element: <SalesInvoiceEditorPage />,
          },
          { path: "purchases", element: <PurchasesPage /> },
          { path: "purchases/new", element: <PurchaseBillEditorPage /> },
          { path: "purchases/:billId", element: <PurchaseBillDetailPage /> },
          {
            path: "purchases/:billId/edit",
            element: <PurchaseBillEditorPage />,
          },
          { path: "parties", element: <PartiesPage /> },
          { path: "parties/:partyId", element: <PartyDetailPage /> },
          { path: "items", element: <CatalogPage /> },
          { path: "inventory", element: <StockSummaryPage /> },
          { path: "inventory/:itemId", element: <ItemStockLedgerPage /> },
          { path: "production", element: <ProductionPage /> },
          { path: "production/boms/new", element: <BomEditorPage /> },
          { path: "production/boms/:bomId/edit", element: <BomEditorPage /> },
          {
            path: "production/orders/new",
            element: <ProductionOrderEditorPage />,
          },
          {
            path: "production/orders/:orderId",
            element: <ProductionOrderDetailPage />,
          },
          {
            path: "production/orders/:orderId/edit",
            element: <ProductionOrderEditorPage />,
          },
          { path: "payments", element: <PaymentsPage /> },
          { path: "reports", element: <ReportsPage /> },
          { path: "settings", element: <SettingsPage /> },
          {
            path: "settings/data-backup",
            element: <Navigate to="/settings?section=data-backup" replace />,
          },
          { path: "notifications", element: <NotificationsPage /> },
          {
            path: "*",
            element: (
              <section>
                <h1>Page not found</h1>
                <Link to="/">Return to dashboard</Link>
              </section>
            ),
          },
        ],
      },
    ],
  },
];
