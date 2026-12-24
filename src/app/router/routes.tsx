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
import { SetupWizardPage } from "@/features/setup/pages/SetupWizardPage";
import { useUIStore } from "@/stores/ui-store";

// Small list pages stay eager so the first paint of a register is not blocked
// by a second network/chunk round trip.
import { SalesPage } from "@/features/sales/pages/SalesPage";
import { PurchasesPage } from "@/features/purchases/pages/PurchasesPage";
import { PartiesPage } from "@/features/parties/pages/PartiesPage";
import { PaymentsPage } from "@/features/payments/pages/PaymentsPage";
import { CatalogPage } from "@/features/catalog/pages/CatalogPage";
import { StockSummaryPage } from "@/features/inventory/pages/StockSummaryPage";
import { ProductionPage } from "@/features/production/pages/ProductionPage";
import { NotificationsPage } from "@/features/notifications/NotificationsPage";
// Reports, Settings and System health stay eager: shell tests navigate to them
// and assert synchronously after the location change, and a lazy transition
// keeps the previous page mounted until the chunk resolves.
import { ReportsPage } from "@/features/reports/pages/ReportsPage";
import { ExpensesPage } from "@/features/operations/pages/ExpensesPage";

import { SettingsPage } from "@/features/settings/pages/SettingsPage";
import { SystemHealthPage } from "@/features/system-health/SystemHealthPage";

// Heavy editors, detail views and analytics surfaces are split into their own
// chunks and loaded on navigation.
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
const SupportPage = lazy(() => import("@/features/support/SupportPage").then((m) => ({ default: m.SupportPage })));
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
        element: readyElement(<SetupWizardPage />),
      },
      {
        element: <AppShell />,
        children: [
          { index: true, element: lazyElement(DashboardPage) },
          { path: "system-health", element: readyElement(<SystemHealthPage />) },
          { path: "sales", element: readyElement(<SalesPage />) },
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
          { path: "purchases", element: readyElement(<PurchasesPage />) },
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
          { path: "parties", element: readyElement(<PartiesPage />) },
          { path: "parties/:partyId", element: lazyElement(PartyDetailPage) },
          { path: "items", element: readyElement(<CatalogPage />) },
          { path: "inventory", element: readyElement(<StockSummaryPage />) },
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
          { path: "production", element: readyElement(<ProductionPage />) },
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
          { path: "payments", element: readyElement(<PaymentsPage />) },
          { path: "reminders", element: lazyElement(RemindersPage) },
          { path: "banking", element: lazyElement(BankingPage) },
          { path: "reports", element: readyElement(<ReportsPage />) },
          { path: "expenses", element: readyElement(<ExpensesPage />) },
          { path: "support", element: lazyElement(SupportPage) },
          { path: "settings", element: readyElement(<SettingsPage />) },
          {
            path: "settings/data-backup",
            element: <Navigate to="/settings?section=data-backup" replace />,
          },
          { path: "notifications", element: readyElement(<NotificationsPage />) },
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
