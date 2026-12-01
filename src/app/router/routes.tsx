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
import { DataBackupPage } from "@/features/settings/pages/DataBackupPage";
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
      {open && (
        <>
          <DashboardBackupStatus />
          <DiagnosticChecks />
        </>
      )}
    </details>
  );
}

function DiagnosticChecks() {
  const info = useAppInfo();
  const health = useDbHealth();
  return (
    <>
      <section className="diagnostic" aria-label="Application information">
        <h2>Application information</h2>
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
          <dl>
            <dt>Name</dt>
            <dd>{info.data.name}</dd>
            <dt>Version</dt>
            <dd>{info.data.version}</dd>
            <dt>Schema version</dt>
            <dd>{info.data.schema_version}</dd>
            <dt>Device ID</dt>
            <dd>{info.data.device_id}</dd>
          </dl>
        )}
      </section>
      <section className="diagnostic" aria-label="Database health">
        <h2>Database health</h2>
        <p>Rust SQLite quick_check</p>
        {health.isPending ? (
          <p role="status">Checking database…</p>
        ) : health.isError ? (
          <div role="alert">
            <p>Unable to check database health.</p>
            <button
              onClick={() => {
                void health.refetch();
              }}
            >
              Retry database health
            </button>
          </div>
        ) : (
          <>
            <p role="status">
              {health.data.healthy
                ? "Database quick_check passed"
                : "Database quick_check failed"}
            </p>
            <button
              disabled={health.isFetching}
              onClick={() => {
                void health.refetch();
              }}
            >
              {health.isFetching ? "Checking…" : "Check again"}
            </button>
          </>
        )}
      </section>
    </>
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
          { path: "settings/data-backup", element: <DataBackupPage /> },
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
