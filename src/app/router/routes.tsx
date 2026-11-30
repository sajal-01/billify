// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Link, type RouteObject } from "react-router";
import { useTranslation } from "react-i18next";
import { AppShell } from "@/app/layout/AppShell/AppShell";
import { RouteError } from "@/components/common/ErrorBoundary";
import { useAppInfo, useDbHealth } from "@/lib/ipc";
import { SalesPage } from "@/features/sales/pages/SalesPage";
import { PartiesPage } from "@/features/parties/pages/PartiesPage";
import { CatalogPage } from "@/features/catalog/pages/CatalogPage";
import { SettingsPage } from "@/features/settings/pages/SettingsPage";

function Dashboard() {
  const { t } = useTranslation();
  const info = useAppInfo();
  const health = useDbHealth();
  return (
    <section>
      <h1>{t("navigation.dashboard")}</h1>
      <p>Local application diagnostics. Business setup is not yet available.</p>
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
    </section>
  );
}
function ComingSoon({ section }: { section: string }) {
  const { t } = useTranslation();
  return (
    <section>
      <h1>{t(`navigation.${section}`)}</h1>
      <p>Coming soon. This section is not available yet.</p>
    </section>
  );
}
export const routes: RouteObject[] = [
  {
    element: <AppShell />,
    errorElement: <RouteError />,
    children: [
      { index: true, element: <Dashboard /> },
      { path: "sales", element: <SalesPage /> },
      { path: "parties", element: <PartiesPage /> },
      { path: "items", element: <CatalogPage /> },
      { path: "settings", element: <SettingsPage /> },
      ...["purchases", "inventory", "payments", "reports"].map((section) => ({
        path: section,
        element: <ComingSoon section={section} />,
      })),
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
];
