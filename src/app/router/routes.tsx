// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  lazy,
  Suspense,
  useEffect,
  type ComponentType,
  type LazyExoticComponent,
  type ReactElement,
} from "react";
import {
  Link,
  Navigate,
  Outlet,
  useLocation,
  type RouteObject,
} from "react-router";
import { AppShell } from "@/app/layout/AppShell/AppShell";
import { StartupReady } from "@/app/StartupReady";
import { AuthGate } from "@/features/auth/AuthGate";
import { AuthPage } from "@/features/auth/AuthPage";
import { RecoverAccountPage } from "@/features/auth/RecoverAccountPage";
import { RouteError } from "@/components/common/ErrorBoundary";
import { useSetupStatus } from "@/features/setup/api/setup-api";
import { useUIStore } from "@/stores/ui-store";

function lazyPage<K extends string>(
  load: () => Promise<Record<K, ComponentType>>,
  name: K,
) {
  return lazy(async () => ({ default: (await load())[name] }));
}

// Leave login and the shell eager, but keep feature code off the startup path.

const SetupWizardPage = lazyPage(
  () => import("@/features/setup/pages/SetupWizardPage"),
  "SetupWizardPage",
);
const SalesPage = lazyPage(
  () => import("@/features/sales/pages/SalesPage"),
  "SalesPage",
);
const PurchasesPage = lazyPage(
  () => import("@/features/purchases/pages/PurchasesPage"),
  "PurchasesPage",
);
const PartiesPage = lazyPage(
  () => import("@/features/parties/pages/PartiesPage"),
  "PartiesPage",
);
const PaymentsPage = lazyPage(
  () => import("@/features/payments/pages/PaymentsPage"),
  "PaymentsPage",
);
const CatalogPage = lazyPage(
  () => import("@/features/catalog/pages/CatalogPage"),
  "CatalogPage",
);
const StockSummaryPage = lazyPage(
  () => import("@/features/inventory/pages/StockSummaryPage"),
  "StockSummaryPage",
);
const ProductionPage = lazyPage(
  () => import("@/features/production/pages/ProductionPage"),
  "ProductionPage",
);
const NotificationsPage = lazyPage(
  () => import("@/features/notifications/NotificationsPage"),
  "NotificationsPage",
);
const ReportsPage = lazyPage(
  () => import("@/features/reports/pages/ReportsPage"),
  "ReportsPage",
);
const ExpensesPage = lazyPage(
  () => import("@/features/operations/pages/ExpensesPage"),
  "ExpensesPage",
);
const SettingsPage = lazyPage(
  () => import("@/features/settings/pages/SettingsPage"),
  "SettingsPage",
);
const SystemHealthPage = lazyPage(
  () => import("@/features/system-health/SystemHealthPage"),
  "SystemHealthPage",
);
const DashboardPage = lazy(() =>
  import("@/features/dashboard/DashboardPage").then((m) => ({
    default: m.DashboardPage,
  })),
);
const SalesInvoiceEditorPage = lazy(() =>
  import("@/features/sales/pages/SalesInvoiceEditorPage").then((m) => ({
    default: m.SalesInvoiceEditorPage,
  })),
);
const SalesInvoiceDetailPage = lazy(() =>
  import("@/features/sales/pages/SalesInvoiceDetailPage").then((m) => ({
    default: m.SalesInvoiceDetailPage,
  })),
);
const PendingIrnPage = lazy(() =>
  import("@/features/sales/pages/PendingIrnPage").then((m) => ({
    default: m.PendingIrnPage,
  })),
);
const PurchaseBillEditorPage = lazy(() =>
  import("@/features/purchases/pages/PurchaseBillEditorPage").then((m) => ({
    default: m.PurchaseBillEditorPage,
  })),
);
const PurchaseBillDetailPage = lazy(() =>
  import("@/features/purchases/pages/PurchaseBillDetailPage").then((m) => ({
    default: m.PurchaseBillDetailPage,
  })),
);
const PartyDetailPage = lazy(() =>
  import("@/features/parties/pages/PartyDetailPage").then((m) => ({
    default: m.PartyDetailPage,
  })),
);
const ItemStockLedgerPage = lazy(() =>
  import("@/features/inventory/pages/ItemStockLedgerPage").then((m) => ({
    default: m.ItemStockLedgerPage,
  })),
);
const StockTransferPage = lazy(() =>
  import("@/features/inventory/pages/StockTransferPage").then((m) => ({
    default: m.StockTransferPage,
  })),
);
const BatchExpiryPage = lazy(() =>
  import("@/features/inventory/pages/BatchExpiryPage").then((m) => ({
    default: m.BatchExpiryPage,
  })),
);
const PriceListsPage = lazy(() =>
  import("@/features/pricing/pages/PriceListsPage").then((m) => ({
    default: m.PriceListsPage,
  })),
);
const BankingPage = lazy(() =>
  import("@/features/banking/pages/BankingPage").then((m) => ({
    default: m.BankingPage,
  })),
);
const RemindersPage = lazy(() =>
  import("@/features/reminders/pages/RemindersPage").then((m) => ({
    default: m.RemindersPage,
  })),
);
const PosPage = lazy(() =>
  import("@/features/pos/pages/PosPage").then((m) => ({
    default: m.PosPage,
  })),
);
const StockAnalyticsPage = lazy(() =>
  import("@/features/inventory/pages/StockAnalyticsPage").then((m) => ({
    default: m.StockAnalyticsPage,
  })),
);
const BomEditorPage = lazy(() =>
  import("@/features/production/pages/BomEditorPage").then((m) => ({
    default: m.BomEditorPage,
  })),
);
const ProductionOrderEditorPage = lazy(() =>
  import("@/features/production/pages/ProductionOrderEditorPage").then((m) => ({
    default: m.ProductionOrderEditorPage,
  })),
);
const ProductionOrderDetailPage = lazy(() =>
  import("@/features/production/pages/ProductionOrderDetailPage").then((m) => ({
    default: m.ProductionOrderDetailPage,
  })),
);
const SupportPage = lazy(() =>
  import("@/features/support/SupportPage").then((m) => ({
    default: m.SupportPage,
  })),
);
const WallyPage = lazy(() =>
  import("@/features/wally/pages/WallyPage").then((m) => ({
    default: m.WallyPage,
  })),
);

function readyElement(element: ReactElement) {
  return (
    <>
      <StartupReady />
      {element}
    </>
  );
}

function lazyElement(Component: LazyExoticComponent<ComponentType>) {
  return (
    <Suspense fallback={<p role="status">Loading…</p>}>
      {readyElement(<Component />)}
    </Suspense>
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
        <StartupReady />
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
    path: "recover-account",
    element: (
      <AuthGate guest>
        <RecoverAccountPage />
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
        <SetupGuard />
      </AuthGate>
    ),
    errorElement: <RouteError />,
    children: [
      {
        path: "setup",
        element: lazyElement(SetupWizardPage),
      },
      {
        element: <AppShell />,
        children: [
          { index: true, element: lazyElement(DashboardPage) },
          { path: "system-health", element: lazyElement(SystemHealthPage) },
          { path: "sales", element: lazyElement(SalesPage) },
          { path: "pos", element: lazyElement(PosPage) },
          { path: "sales/new", element: lazyElement(SalesInvoiceEditorPage) },
          {
            path: "sales/irn-pending",
            element: lazyElement(PendingIrnPage),
          },
          {
            path: "sales/:invoiceId",
            element: lazyElement(SalesInvoiceDetailPage),
          },
          {
            path: "sales/:invoiceId/edit",
            element: lazyElement(SalesInvoiceEditorPage),
          },
          { path: "purchases", element: lazyElement(PurchasesPage) },
          {
            path: "purchases/new",
            element: lazyElement(PurchaseBillEditorPage),
          },
          {
            path: "purchases/:billId",
            element: lazyElement(PurchaseBillDetailPage),
          },
          {
            path: "purchases/:billId/edit",
            element: lazyElement(PurchaseBillEditorPage),
          },
          { path: "parties", element: lazyElement(PartiesPage) },
          { path: "parties/:partyId", element: lazyElement(PartyDetailPage) },
          { path: "items", element: lazyElement(CatalogPage) },
          { path: "inventory", element: lazyElement(StockSummaryPage) },
          {
            path: "inventory/transfers",
            element: lazyElement(StockTransferPage),
          },
          {
            path: "inventory/batches",
            element: lazyElement(BatchExpiryPage),
          },
          {
            path: "inventory/analytics",
            element: lazyElement(StockAnalyticsPage),
          },
          {
            path: "pricing",
            element: lazyElement(PriceListsPage),
          },
          {
            path: "inventory/:itemId",
            element: lazyElement(ItemStockLedgerPage),
          },
          { path: "production", element: lazyElement(ProductionPage) },
          { path: "production/boms/new", element: lazyElement(BomEditorPage) },
          {
            path: "production/boms/:bomId/edit",
            element: lazyElement(BomEditorPage),
          },
          {
            path: "production/orders/new",
            element: lazyElement(ProductionOrderEditorPage),
          },
          {
            path: "production/orders/:orderId",
            element: lazyElement(ProductionOrderDetailPage),
          },
          {
            path: "production/orders/:orderId/edit",
            element: lazyElement(ProductionOrderEditorPage),
          },
          { path: "payments", element: lazyElement(PaymentsPage) },
          { path: "reminders", element: lazyElement(RemindersPage) },
          { path: "banking", element: lazyElement(BankingPage) },
          { path: "reports", element: lazyElement(ReportsPage) },
          { path: "expenses", element: lazyElement(ExpensesPage) },
          { path: "support", element: lazyElement(SupportPage) },
          { path: "settings", element: lazyElement(SettingsPage) },
          {
            path: "settings/data-backup",
            element: <Navigate to="/settings?section=data-backup" replace />,
          },
          { path: "notifications", element: lazyElement(NotificationsPage) },
          { path: "wally", element: lazyElement(WallyPage) },
          {
            path: "*",
            element: readyElement(
              <section>
                <h1>Page not found</h1>
                <Link to="/">Return to dashboard</Link>
              </section>,
            ),
          },
        ],
      },
    ],
  },
];
