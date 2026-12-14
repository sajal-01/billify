// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { PageHeader } from "@/components/common/PageHeader";
import { TablePagination } from "@/components/common/TablePagination";
import { SearchInput } from "@/components/ui/search-input";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useAllWarehouses,
  useNegativeStockPolicy,
  useSetNegativeStockPolicy,
  useSetWarehouseActive,
  useStockSummary,
  useWarehouses,
  type StockSummaryFilters,
} from "@/features/inventory/api/inventory-api";
import { GodownFormDialog } from "@/features/inventory/components/GodownFormDialog";
import { StockAdjustmentDialog } from "@/features/inventory/components/StockAdjustmentDialog";
import type {
  StockMutationResult,
  StockSummaryItemDto,
  WarehouseDto,
} from "@/types/generated/bindings";

const PAGE_SIZE = 100;

const stockSortColumns = [
  { key: "item_name", label: "Item / SKU" },
  { key: "hsn_sac_code", label: "HSN" },
  { key: "current_stock", label: "On Hand", numeric: true },
  { key: "reorder_level", label: "Reorder Lvl", numeric: true },
  { key: "wac_cost", label: "WAC Rate", numeric: true },
  { key: "stock_value", label: "Stock Value", numeric: true },
  { key: "last_movement_date", label: "Last Moved" },
] as const satisfies ReadonlyArray<{
  key: keyof StockSummaryItemDto;
  label: string;
  numeric?: boolean;
}>;

type StockSortColumn = (typeof stockSortColumns)[number];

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
  const [sort, setSort] = useState<{
    column: StockSortColumn;
    direction: SortDirection;
  } | null>(null);

  const [dialogState, setDialogState] = useState<{
    open: boolean;
    mode: "adjustment" | "opening";
    item: StockSummaryItemDto | null;
  }>({ open: false, mode: "adjustment", item: null });
  const [banner, setBanner] = useState<string | null>(null);
  const [warningBanner, setWarningBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [godownDialog, setGodownDialog] = useState<{
    open: boolean;
    warehouse: WarehouseDto | null;
  }>({ open: false, warehouse: null });

  useEffect(() => {
    if (searchInput === debouncedSearch) return;
    const timer = window.setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 200);
    return () => window.clearTimeout(timer);
  }, [searchInput, debouncedSearch]);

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
  const allWarehousesQuery = useAllWarehouses(scope);
  const summaryQuery = useStockSummary(scope, filters);
  const policyQuery = useNegativeStockPolicy(scope);
  const setPolicyMutation = useSetNegativeStockPolicy(scope);
  const setWarehouseActiveMutation = useSetWarehouseActive(scope);

  const warehouses = warehousesQuery.data ?? [];
  const allWarehouses = allWarehousesQuery.data ?? [];
  const warehouseSelection = useTableSelection(
    allWarehouses,
    (row) => row.id,
  );
  const items = summaryQuery.data?.items ?? [];
  const stockSelection = useTableSelection(items, (row) => row.item_id);
  const sortedItems = sort
    ? [...items].sort((a, b) => {
        const left = a[sort.column.key];
        const right = b[sort.column.key];
        if (left == null) return right == null ? 0 : 1;
        if (right == null) return -1;
        const order = "numeric" in sort.column
          ? Number(left) - Number(right)
          : String(left).localeCompare(String(right));
        return sort.direction === "asc" ? order : -order;
      })
    : items;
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

  function handleGodownSaved(saved: WarehouseDto) {
    setErrorBanner(null);
    setBanner(
      saved.is_default
        ? `Godown "${saved.name}" saved as the default location.`
        : `Godown "${saved.name}" saved.`,
    );
  }

  async function handleToggleGodownActive(wh: WarehouseDto) {
    setErrorBanner(null);
    setBanner(null);
    try {
      await setWarehouseActiveMutation.mutateAsync({
        id: wh.id,
        isActive: !wh.is_active,
      });
      setBanner(
        `Godown "${wh.name}" ${wh.is_active ? "deactivated" : "activated"}.`,
      );
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError
          ? err.message
          : "Unable to update godown status.",
      );
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.inventory")}
      className="inventory-reveal min-w-0 space-y-3"
    >
      <PageHeader
        title={t("navigation.inventory")}
        description="Append-only stock ledger, weighted average cost valuation, opening stock, adjustments, and low-stock alerts."
        actions={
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
            className="h-8 max-w-full rounded-md border border-input bg-background px-2.5 text-sm"
          >
            <option value="block">Block (strict)</option>
            <option value="warn">Warn (allow with alert)</option>
            <option value="allow">Allow (silent)</option>
          </select>
          </div>
        }
      />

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
        className="gap-1"
        value={activeTab}
        onValueChange={(v) => {
          setActiveTab(v as "all" | "low-stock" | "warehouses");
          setOffset(0);
        }}
      >
        {activeTab !== "warehouses" && (
          <div className="space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <SearchInput
                aria-label="Search inventory items"
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                placeholder="Search item name, SKU, or HSN…"
                className="min-h-11"
                wrapperClassName="min-w-0 flex-[1_1_13rem]"
              />

            {warehouses.length > 1 && (
              <div className="min-w-0">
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
                  className="min-h-11 max-w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                >
                  <option value="">Default Warehouse</option>
                  {warehouses.map((wh) => (
                    <option key={wh.id} value={wh.id}>
                      {wh.name}
                    </option>
                  ))}
                </select>
              </div>
            )}

            </div>

            {activeTab === "all" && (
              <label className="flex min-h-8 items-center justify-start gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={includeUntracked}
                  onChange={(e) => {
                    setIncludeUntracked(e.target.checked);
                    setOffset(0);
                  }}
                  className="size-4 shrink-0"
                />
                Include untracked goods
              </label>
            )}
          </div>
        )}

        <TabsList>
          <TabsTrigger value="all" className="min-h-11">
            Stock Summary
          </TabsTrigger>
          <TabsTrigger value="low-stock" className="min-h-11">
            Low Stock ({lowStockCount})
          </TabsTrigger>
          <TabsTrigger value="warehouses" className="min-h-11">
            Warehouses
          </TabsTrigger>
        </TabsList>

        <TabsContent value="warehouses" className="space-y-2">
          <div className="flex flex-wrap items-center justify-end gap-2">
            <button
              type="button"
              onClick={() =>
                setGodownDialog({ open: true, warehouse: null })
              }
              className="min-h-11 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground"
            >
              New godown
            </button>
          </div>
          {allWarehousesQuery.isPending ? (
            <p role="status">Loading warehouses…</p>
          ) : allWarehousesQuery.isError ? (
            <div role="alert" className="diagnostic">
              <p>Unable to load godowns.</p>
              <button
                type="button"
                onClick={() => {
                  void allWarehousesQuery.refetch();
                }}
              >
                Retry
              </button>
            </div>
          ) : allWarehouses.length === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No godowns yet. Add one to track stock in more than one
                location.
              </p>
            </div>
          ) : (
            <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <TableSelectAll selection={warehouseSelection} />
                    <th className="p-2">Code</th>
                    <th className="p-2">Name</th>
                    <th className="p-2">GSTIN</th>
                    <th className="p-2">Policy</th>
                    <th className="p-2">Default</th>
                    <th className="p-2">Status</th>
                    <th className="p-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {allWarehouses.map((wh) => {
                    const deactivateBlocked = wh.is_default && wh.is_active;
                    return (
                      <tr key={wh.id} className="border-b">
                        <TableSelectRow
                          selection={warehouseSelection}
                          rowId={wh.id}
                          label={wh.name}
                        />
                        <td className="p-2 font-mono font-medium">{wh.code}</td>
                        <td className="p-2">{wh.name}</td>
                        <td className="p-2 font-mono text-xs">
                          {wh.gstin ?? "—"}
                        </td>
                        <td className="p-2">
                          {wh.negative_stock_policy
                            ? wh.negative_stock_policy[0]?.toUpperCase() +
                              wh.negative_stock_policy.slice(1)
                            : "Inherit"}
                        </td>
                        <td className="p-2">
                          {wh.is_default ? "Default location" : "Secondary"}
                        </td>
                        <td className="p-2">
                          {wh.is_active ? "Active" : "Inactive"}
                        </td>
                        <td className="p-2 text-right">
                          <div className="flex justify-end gap-2">
                            <button
                              type="button"
                              onClick={() =>
                                setGodownDialog({ open: true, warehouse: wh })
                              }
                              className="min-h-11 rounded-md border border-border px-3 text-xs font-medium"
                            >
                              Edit
                            </button>
                            <button
                              type="button"
                              disabled={
                                deactivateBlocked ||
                                setWarehouseActiveMutation.isPending
                              }
                              title={
                                deactivateBlocked
                                  ? "The default godown cannot be deactivated. Set another godown as default first."
                                  : undefined
                              }
                              onClick={() => {
                                void handleToggleGodownActive(wh);
                              }}
                              className="min-h-11 rounded-md border border-border px-3 text-xs font-medium disabled:cursor-not-allowed disabled:opacity-50"
                            >
                              {wh.is_active ? "Deactivate" : "Activate"}
                            </button>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </TabsContent>

        {activeTab !== "warehouses" && (
          <TabsContent value={activeTab} className="space-y-2">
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
              <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
                <table className="w-full text-left text-sm">
                  {total > PAGE_SIZE && (
                    <caption className="p-2 text-left text-muted-foreground">
                      Sorting applies only to the current page.
                    </caption>
                  )}
                  <thead className="border-b bg-muted">
                    <tr>
                      <TableSelectAll selection={stockSelection} />
                      {stockSortColumns.map((column) => (
                        <SortableTableHeading
                          key={column.key}
                          className={
                            "numeric" in column ? "text-right" : undefined
                          }
                          direction={
                            sort?.column.key === column.key
                              ? sort.direction
                              : undefined
                          }
                          onSort={() =>
                            setSort((current) => ({
                              column,
                              direction:
                                current?.column.key === column.key &&
                                current.direction === "asc"
                                  ? "desc"
                                  : "asc",
                            }))
                          }
                        >
                          {column.label}
                        </SortableTableHeading>
                      ))}
                      <th className="p-2 text-right">Actions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {sortedItems.map((item) => (
                      <tr key={item.item_id} className="border-b">
                        <TableSelectRow
                          selection={stockSelection}
                          rowId={item.item_id}
                          label={item.item_name}
                        />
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
                              className="inline-flex min-h-11 items-center rounded-md border border-border px-3 text-xs font-medium"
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
                                  className="min-h-11 rounded-md border border-border px-3 text-xs font-medium"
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
                                    className="min-h-11 rounded-md border border-border px-3 text-xs font-medium"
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

            {summaryQuery.data && (
              <TablePagination
                total={total}
                offset={offset}
                pageSize={PAGE_SIZE}
                onPageChange={setOffset}
                disabled={summaryQuery.isPlaceholderData}
              />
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

      <GodownFormDialog
        open={godownDialog.open}
        warehouse={godownDialog.warehouse}
        onOpenChange={(open) =>
          setGodownDialog((prev) => ({ ...prev, open }))
        }
        onSaved={handleGodownSaved}
      />
    </section>
  );
}
