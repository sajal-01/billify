// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useNegativeStockPolicy,
  useSetNegativeStockPolicy,
  useStockSummary,
  useWarehouses,
  type StockSummaryFilters,
} from "@/features/inventory/api/inventory-api";
import { StockAdjustmentDialog } from "@/features/inventory/components/StockAdjustmentDialog";
import type {
  StockMutationResult,
  StockSummaryItemDto,
} from "@/types/generated/bindings";

const PAGE_SIZE = 100;

export function StockSummaryPage() {
  const { t } = useTranslation();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".inventory-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [activeTab, setActiveTab] = useState<"all" | "low-stock" | "warehouses">(
    "all",
  );
  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [warehouseId, setWarehouseId] = useState("");
  const [includeUntracked, setIncludeUntracked] = useState(false);
  const [offset, setOffset] = useState(0);

  const [dialogState, setDialogState] = useState<{
    open: boolean;
    mode: "adjustment" | "opening";
    item: StockSummaryItemDto | null;
  }>({ open: false, mode: "adjustment", item: null });
  const [banner, setBanner] = useState<string | null>(null);
  const [warningBanner, setWarningBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 200);
    return () => window.clearTimeout(timer);
  }, [searchInput]);

  const filters: StockSummaryFilters = useMemo(
    () => ({
      search: debouncedSearch,
      warehouseId,
      lowStockOnly: activeTab === "low-stock",
      includeUntracked: activeTab === "all" ? includeUntracked : false,
      limit: PAGE_SIZE,
      offset,
    }),
    [debouncedSearch, warehouseId, activeTab, includeUntracked, offset],
  );

  const warehousesQuery = useWarehouses(scope);
  const summaryQuery = useStockSummary(scope, filters);
  const policyQuery = useNegativeStockPolicy(scope);
  const setPolicyMutation = useSetNegativeStockPolicy(scope);

  const items = summaryQuery.data?.items ?? [];
  const total = summaryQuery.data?.total ?? 0;
  const totalValue = summaryQuery.data?.total_stock_value ?? "0.00";
  const lowStockCount = summaryQuery.data?.low_stock_count ?? 0;

  async function handlePolicyChange(nextPolicy: string) {
    setBanner(null);
    setErrorBanner(null);
    try {
      await setPolicyMutation.mutateAsync(nextPolicy);
      setBanner(`Negative stock policy updated to "${nextPolicy}".`);
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError
          ? err.message
          : "Unable to update negative stock policy.",
      );
    }
  }

  function handleMutationSuccess(res: StockMutationResult) {
    setErrorBanner(null);
    setBanner(
      `Stock updated for ${res.movement.item_name}: balance ${res.movement.running_stock} ${res.movement.unit_code} (WAC ${formatINR(res.movement.running_wac)}).`,
    );
    setWarningBanner(res.warning ?? null);
  }

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.inventory")}
      className="inventory-reveal space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="m-0">{t("navigation.inventory")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            Append-only stock ledger, weighted average cost valuation, opening
            stock, adjustments, and low-stock alerts.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <label
            htmlFor="neg_stock_policy_select"
            className="text-sm font-medium"
          >
            Negative stock policy:
          </label>
          <select
            id="neg_stock_policy_select"
            value={policyQuery.data?.policy ?? "warn"}
            disabled={policyQuery.isPending || setPolicyMutation.isPending}
            onChange={(e) => {
              void handlePolicyChange(e.target.value);
            }}
            className="min-h-[44px] rounded-md border border-input bg-background px-3 py-2 text-sm"
          >
            <option value="block">Block (strict)</option>
            <option value="warn">Warn (allow with alert)</option>
            <option value="allow">Allow (silent)</option>
          </select>
        </div>
      </div>

      {banner && (
        <p
          role="status"
          className="rounded-md border border-success p-3 text-sm text-success"
        >
          {banner}
        </p>
      )}
      {warningBanner && (
        <p
          role="status"
          className="rounded-md border border-amber-500 p-3 text-sm text-amber-600 dark:text-amber-400"
        >
          {warningBanner}
        </p>
      )}
      {errorBanner && (
        <p
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {errorBanner}
        </p>
      )}

      <div className="grid gap-3 sm:grid-cols-3">
        <div className="diagnostic">
          <div className="text-xs uppercase text-muted-foreground">
            Tracked SKUs Shown
          </div>
          <div className="mt-1 text-2xl font-semibold">{total}</div>
        </div>
        <div className="diagnostic">
          <div className="text-xs uppercase text-muted-foreground">
            Total Inventory Value (WAC)
          </div>
          <div className="mt-1 text-2xl font-semibold">
            {formatINR(totalValue)}
          </div>
        </div>
        <div className="diagnostic">
          <div className="text-xs uppercase text-muted-foreground">
            Low Stock Alerts
          </div>
          <div
            className={`mt-1 text-2xl font-semibold ${lowStockCount > 0 ? "text-destructive" : ""}`}
          >
            {lowStockCount}
          </div>
        </div>
      </div>

      <Tabs
        value={activeTab}
        onValueChange={(v) => {
          setActiveTab(v as "all" | "low-stock" | "warehouses");
          setOffset(0);
        }}
      >
        <TabsList>
          <TabsTrigger value="all" className="min-h-[44px]">
            Stock Summary
          </TabsTrigger>
          <TabsTrigger value="low-stock" className="min-h-[44px]">
            Low Stock ({lowStockCount})
          </TabsTrigger>
          <TabsTrigger value="warehouses" className="min-h-[44px]">
            Warehouses
          </TabsTrigger>
        </TabsList>

        <TabsContent value="warehouses" className="mt-3 space-y-3">
          {warehousesQuery.isPending ? (
            <p role="status">Loading warehouses…</p>
          ) : (
            <div className="overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <th className="p-2">Code</th>
                    <th className="p-2">Warehouse Name</th>
                    <th className="p-2">Default</th>
                    <th className="p-2">Status</th>
                  </tr>
                </thead>
                <tbody>
                  {(warehousesQuery.data ?? []).map((wh) => (
                    <tr key={wh.id} className="border-b">
                      <td className="p-2 font-mono font-medium">{wh.code}</td>
                      <td className="p-2">{wh.name}</td>
                      <td className="p-2">
                        {wh.is_default ? "Default location" : "Secondary"}
                      </td>
                      <td className="p-2">
                        {wh.is_active ? "Active" : "Inactive"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </TabsContent>

        {activeTab !== "warehouses" && (
          <TabsContent value={activeTab} className="mt-3 space-y-3">
            <div className="diagnostic flex flex-wrap items-center gap-3">
              <div className="min-w-[220px] flex-1">
                <label htmlFor="stock_search" className="sr-only">
                  Search inventory items
                </label>
                <input
                  id="stock_search"
                  type="search"
                  value={searchInput}
                  onChange={(e) => setSearchInput(e.target.value)}
                  placeholder="Search item name, SKU, or HSN…"
                  className="min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                />
              </div>

              {(warehousesQuery.data?.length ?? 0) > 1 && (
                <div>
                  <label htmlFor="wh_filter" className="sr-only">
                    Warehouse
                  </label>
                  <select
                    id="wh_filter"
                    value={warehouseId}
                    onChange={(e) => {
                      setWarehouseId(e.target.value);
                      setOffset(0);
                    }}
                    className="min-h-[44px] rounded-md border border-input bg-background px-3 py-2 text-sm"
                  >
                    <option value="">Default Warehouse</option>
                    {(warehousesQuery.data ?? []).map((wh) => (
                      <option key={wh.id} value={wh.id}>
                        {wh.name}
                      </option>
                    ))}
                  </select>
                </div>
              )}

              {activeTab === "all" && (
                <label className="flex min-h-[44px] items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={includeUntracked}
                    onChange={(e) => {
                      setIncludeUntracked(e.target.checked);
                      setOffset(0);
                    }}
                    className="h-5 w-5"
                  />
                  Include untracked goods
                </label>
              )}
            </div>

            {summaryQuery.isPending ? (
              <p role="status">Loading inventory summary…</p>
            ) : summaryQuery.isError ? (
              <div role="alert" className="diagnostic">
                <p>Unable to load stock summary.</p>
                <button
                  type="button"
                  onClick={() => {
                    void summaryQuery.refetch();
                  }}
                >
                  Retry
                </button>
              </div>
            ) : items.length === 0 ? (
              <div className="diagnostic">
                <p className="m-0 text-muted-foreground">
                  {activeTab === "low-stock"
                    ? "No items are currently at or below their reorder level."
                    : "No stock-tracked items match your search."}
                </p>
              </div>
            ) : (
              <div className="overflow-x-auto rounded-lg border border-border">
                <table className="w-full text-left text-sm">
                  <thead className="border-b bg-muted">
                    <tr>
                      <th className="p-2">Item / SKU</th>
                      <th className="p-2">HSN</th>
                      <th className="p-2 text-right">On Hand</th>
                      <th className="p-2 text-right">Reorder Lvl</th>
                      <th className="p-2 text-right">WAC Rate</th>
                      <th className="p-2 text-right">Stock Value</th>
                      <th className="p-2">Last Moved</th>
                      <th className="p-2 text-right">Actions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {items.map((item) => (
                      <tr key={item.item_id} className="border-b">
                        <td className="p-2">
                          <Link
                            to={`/inventory/${item.item_id}`}
                            className="font-medium text-primary underline"
                          >
                            {item.item_name}
                          </Link>
                          <div className="text-xs text-muted-foreground">
                            {item.sku ? `${item.sku} · ` : ""}
                            {item.track_stock ? "Tracked" : "Untracked"}
                            {item.track_batch ? " · Batch" : ""}
                            {item.track_serial ? " · Serial" : ""}
                            {item.has_expiry ? " · Expiry" : ""}
                          </div>
                        </td>
                        <td className="p-2 font-mono text-xs">
                          {item.hsn_sac_code ?? "—"}
                        </td>
                        <td className="p-2 text-right font-semibold">
                          <span
                            className={
                              item.is_low_stock ? "text-destructive" : undefined
                            }
                          >
                            {item.current_stock} {item.unit_code}
                          </span>
                          {item.is_low_stock && (
                            <div className="text-xs font-normal text-destructive">
                              Low stock
                            </div>
                          )}
                        </td>
                        <td className="p-2 text-right">
                          {item.reorder_level > 0
                            ? `${item.reorder_level} ${item.unit_code}`
                            : "—"}
                        </td>
                        <td className="p-2 text-right font-mono">
                          {formatINR(item.wac_cost)}
                        </td>
                        <td className="p-2 text-right font-semibold">
                          {formatINR(item.stock_value)}
                        </td>
                        <td className="p-2 text-xs text-muted-foreground">
                          {item.last_movement_date
                            ? formatDate(item.last_movement_date)
                            : "—"}
                        </td>
                        <td className="p-2 text-right">
                          <div className="flex justify-end gap-2">
                            <Link
                              to={`/inventory/${item.item_id}`}
                              className="inline-flex min-h-[44px] items-center rounded-md border border-border px-3 text-xs font-medium"
                            >
                              Ledger
                            </Link>
                            {item.track_stock && (
                              <>
                                <button
                                  type="button"
                                  onClick={() =>
                                    setDialogState({
                                      open: true,
                                      mode: "adjustment",
                                      item,
                                    })
                                  }
                                  className="min-h-[44px] rounded-md border border-border px-3 text-xs font-medium"
                                >
                                  Adjust
                                </button>
                                {!item.last_movement_date && (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setDialogState({
                                        open: true,
                                        mode: "opening",
                                        item,
                                      })
                                    }
                                    className="min-h-[44px] rounded-md border border-border px-3 text-xs font-medium"
                                  >
                                    Opening
                                  </button>
                                )}
                              </>
                            )}
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}

            {total > PAGE_SIZE && (
              <div className="flex items-center justify-between text-sm">
                <span>
                  Showing {offset + 1}–{Math.min(offset + PAGE_SIZE, total)} of{" "}
                  {total}
                </span>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={offset === 0}
                    onClick={() => setOffset((o) => Math.max(0, o - PAGE_SIZE))}
                    className="min-h-[44px] min-w-[44px]"
                  >
                    Previous
                  </button>
                  <button
                    type="button"
                    disabled={offset + PAGE_SIZE >= total}
                    onClick={() => setOffset((o) => o + PAGE_SIZE)}
                    className="min-h-[44px] min-w-[44px]"
                  >
                    Next
                  </button>
                </div>
              </div>
            )}
          </TabsContent>
        )}
      </Tabs>

      <StockAdjustmentDialog
        open={dialogState.open}
        mode={dialogState.mode}
        item={dialogState.item}
        onOpenChange={(open) => setDialogState((prev) => ({ ...prev, open }))}
        onSuccess={handleMutationSuccess}
      />
    </section>
  );
}
