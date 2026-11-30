// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { useUIStore } from "@/stores/ui-store";
import {
  useBomsList,
  useProductionOrdersList,
  useSetBomActive,
  type BomListFilters,
  type ProductionOrderListFilters,
} from "@/features/production/api/production-api";
import { FeasibilityCalculatorPanel } from "@/features/production/components/FeasibilityCalculatorPanel";

function statusChipClass(status: string): string {
  switch (status) {
    case "completed":
      return "border-success text-success";
    case "in_progress":
      return "border-primary text-primary";
    case "cancelled":
      return "border-destructive text-destructive";
    default:
      return "border-border text-muted-foreground";
  }
}

export function ProductionPage() {
  const { t } = useTranslation();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".production-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [tab, setTab] = useState<"orders" | "boms" | "calculator">("orders");
  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [statusFilter, setStatusFilter] =
    useState<ProductionOrderListFilters["status"]>("all");
  const [activeBomsOnly, setActiveBomsOnly] = useState(true);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedSearch(searchInput), 200);
    return () => window.clearTimeout(timer);
  }, [searchInput]);

  const orderFilters: ProductionOrderListFilters = useMemo(
    () => ({
      status: statusFilter,
      finishedItemId: "",
      dateFrom: "",
      dateTo: "",
      search: debouncedSearch,
      limit: 100,
      offset: 0,
    }),
    [statusFilter, debouncedSearch],
  );

  const bomFilters: BomListFilters = useMemo(
    () => ({
      search: debouncedSearch,
      activeOnly: activeBomsOnly,
      finishedItemId: "",
      limit: 100,
      offset: 0,
    }),
    [debouncedSearch, activeBomsOnly],
  );

  const ordersQuery = useProductionOrdersList(scope, orderFilters);
  const bomsQuery = useBomsList(scope, bomFilters);
  const setBomActive = useSetBomActive(scope);

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.production")}
      className="production-reveal space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="m-0">{t("navigation.production")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            Single-level Bills of Materials, shortage checks, and production
            orders with atomic stock consumption.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Link
            to="/production/boms/new"
            className="inline-flex min-h-[44px] min-w-[44px] items-center rounded-lg border border-border px-4 text-sm font-medium"
          >
            + New BOM
          </Link>
          <Link
            to="/production/orders/new"
            className="inline-flex min-h-[44px] min-w-[44px] items-center rounded-lg bg-primary px-4 text-sm font-medium text-primary-foreground"
          >
            + New production order
          </Link>
        </div>
      </div>

      <Tabs
        value={tab}
        onValueChange={(v) => setTab(v as "orders" | "boms" | "calculator")}
      >
        <TabsList>
          <TabsTrigger value="orders" className="min-h-[44px]">
            Production Orders
          </TabsTrigger>
          <TabsTrigger value="boms" className="min-h-[44px]">
            Bills of Materials (BOMs)
          </TabsTrigger>
          <TabsTrigger value="calculator" className="min-h-[44px]">
            Shortage Calculator
          </TabsTrigger>
        </TabsList>

        <TabsContent value="orders" className="mt-3 space-y-3">
          <div className="diagnostic flex flex-wrap items-center gap-3">
            <div className="min-w-[200px] flex-1">
              <label htmlFor="po_search" className="sr-only">
                Search production orders
              </label>
              <input
                id="po_search"
                type="search"
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                placeholder="Search order # or finished item…"
                className="min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="po_status_filter" className="sr-only">
                Status
              </label>
              <select
                id="po_status_filter"
                value={statusFilter}
                onChange={(e) =>
                  setStatusFilter(
                    e.target.value as ProductionOrderListFilters["status"],
                  )
                }
                className="min-h-[44px] rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="all">All statuses</option>
                <option value="draft">Draft</option>
                <option value="in_progress">In Progress</option>
                <option value="completed">Completed</option>
                <option value="cancelled">Cancelled</option>
              </select>
            </div>
          </div>

          {ordersQuery.isPending ? (
            <p role="status">Loading production orders…</p>
          ) : ordersQuery.isError ? (
            <div role="alert" className="diagnostic">
              <p>Unable to load production orders.</p>
              <button
                type="button"
                onClick={() => {
                  void ordersQuery.refetch();
                }}
              >
                Retry
              </button>
            </div>
          ) : (ordersQuery.data?.items.length ?? 0) === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No production orders match your filters.
              </p>
            </div>
          ) : (
            <div className="overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <th className="p-2">Order #</th>
                    <th className="p-2">Start Date</th>
                    <th className="p-2">Finished Item</th>
                    <th className="p-2 text-right">Planned / Produced</th>
                    <th className="p-2 text-right">Total Cost</th>
                    <th className="p-2 text-right">Unit Cost</th>
                    <th className="p-2">Status</th>
                    <th className="p-2 text-right">Action</th>
                  </tr>
                </thead>
                <tbody>
                  {(ordersQuery.data?.items ?? []).map((po) => (
                    <tr key={po.id} className="border-b">
                      <td className="p-2 font-mono font-medium">
                        <Link
                          to={`/production/orders/${po.id}`}
                          className="text-primary underline"
                        >
                          {po.doc_number ?? "Draft"}
                        </Link>
                      </td>
                      <td className="p-2">{formatDate(po.start_date)}</td>
                      <td className="p-2">
                        {po.finished_item_name}{" "}
                        <span className="text-xs text-muted-foreground">
                          (BOM v{po.bom_version})
                        </span>
                        {po.cost_estimated && (
                          <span className="ml-2 rounded border border-amber-500 px-1 text-[11px] text-amber-600 dark:text-amber-400">
                            Cost estimated
                          </span>
                        )}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {po.planned_qty}
                        {po.produced_qty ? ` / ${po.produced_qty}` : ""}{" "}
                        {po.finished_unit_code}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {formatINR(po.total_cost)}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {formatINR(po.unit_cost)}
                      </td>
                      <td className="p-2">
                        <span
                          className={`rounded border px-1.5 py-0.5 text-xs font-semibold uppercase ${statusChipClass(po.status)}`}
                        >
                          {po.status.replace("_", " ")}
                        </span>
                      </td>
                      <td className="p-2 text-right">
                        <Link
                          to={`/production/orders/${po.id}`}
                          className="inline-flex min-h-[44px] items-center rounded-md border border-border px-3 text-xs font-medium"
                        >
                          View
                        </Link>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </TabsContent>

        <TabsContent value="boms" className="mt-3 space-y-3">
          <div className="diagnostic flex flex-wrap items-center gap-3">
            <div className="min-w-[200px] flex-1">
              <label htmlFor="bom_search" className="sr-only">
                Search BOMs
              </label>
              <input
                id="bom_search"
                type="search"
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                placeholder="Search finished item or SKU…"
                className="min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>
            <label className="flex min-h-[44px] items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={activeBomsOnly}
                onChange={(e) => setActiveBomsOnly(e.target.checked)}
                className="h-5 w-5"
              />
              Active BOMs only
            </label>
          </div>

          {bomsQuery.isPending ? (
            <p role="status">Loading BOMs…</p>
          ) : (bomsQuery.data?.items.length ?? 0) === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No Bills of Materials defined yet.
              </p>
            </div>
          ) : (
            <div className="overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <th className="p-2">Finished Item</th>
                    <th className="p-2">Version</th>
                    <th className="p-2">Components</th>
                    <th className="p-2">Status</th>
                    <th className="p-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {(bomsQuery.data?.items ?? []).map((bom) => (
                    <tr key={bom.id} className="border-b">
                      <td className="p-2 font-medium">
                        {bom.finished_item_name} ({bom.finished_unit_code})
                        {bom.is_used && (
                          <div className="text-xs text-muted-foreground">
                            Used in orders (edits create new version)
                          </div>
                        )}
                      </td>
                      <td className="p-2 font-mono">v{bom.version}</td>
                      <td className="p-2 text-xs">
                        {bom.components
                          .map(
                            (c) =>
                              `${c.component_item_name} × ${c.qty} ${c.unit_code}`,
                          )
                          .join(", ")}
                      </td>
                      <td className="p-2">
                        {bom.is_active ? "Active" : "Inactive"}
                      </td>
                      <td className="p-2 text-right">
                        <div className="flex justify-end gap-2">
                          <Link
                            to={`/production/boms/${bom.id}/edit`}
                            className="inline-flex min-h-[44px] items-center rounded-md border border-border px-3 text-xs font-medium"
                          >
                            {bom.is_used ? "New version" : "Edit"}
                          </Link>
                          <button
                            type="button"
                            disabled={setBomActive.isPending}
                            onClick={() => {
                              void setBomActive.mutateAsync({
                                id: bom.id,
                                isActive: !bom.is_active,
                              });
                            }}
                            className="min-h-[44px] rounded-md border border-border px-3 text-xs font-medium"
                          >
                            {bom.is_active ? "Deactivate" : "Activate"}
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </TabsContent>

        <TabsContent value="calculator" className="mt-3">
          <FeasibilityCalculatorPanel />
        </TabsContent>
      </Tabs>
    </section>
  );
}
