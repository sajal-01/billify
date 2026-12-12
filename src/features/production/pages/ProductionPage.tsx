// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Plus } from "lucide-react";
import { Link } from "react-router";
import { PageHeader } from "@/components/common/PageHeader";
import { TablePagination } from "@/components/common/TablePagination";
import { SearchInput } from "@/components/ui/search-input";
import { buttonVariants } from "@/components/ui/button";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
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

const PAGE_SIZE = 100;

const orderSortColumns = [
  { key: "doc_number", label: "Order #" },
  { key: "start_date", label: "Start Date" },
  { key: "finished_item_name", label: "Finished Item" },
] as const;

type OrderSortKey = (typeof orderSortColumns)[number]["key"];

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
  const [orderOffset, setOrderOffset] = useState(0);
  const [bomOffset, setBomOffset] = useState(0);
  const [orderSort, setOrderSort] = useState<{
    key: OrderSortKey;
    direction: SortDirection;
  }>({ key: "start_date", direction: "desc" });
  const [bomSortDirection, setBomSortDirection] = useState<SortDirection>("asc");

  useEffect(() => {
    if (searchInput === debouncedSearch) return;
    const timer = window.setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOrderOffset(0);
      setBomOffset(0);
    }, 200);
    return () => window.clearTimeout(timer);
  }, [searchInput, debouncedSearch]);

  const orderFilters: ProductionOrderListFilters = useMemo(
    () => ({
      status: statusFilter,
      finishedItemId: "",
      dateFrom: "",
      dateTo: "",
      search: debouncedSearch,
      limit: PAGE_SIZE,
      offset: orderOffset,
    }),
    [statusFilter, debouncedSearch, orderOffset],
  );

  const bomFilters: BomListFilters = useMemo(
    () => ({
      search: debouncedSearch,
      activeOnly: activeBomsOnly,
      finishedItemId: "",
      limit: PAGE_SIZE,
      offset: bomOffset,
    }),
    [debouncedSearch, activeBomsOnly, bomOffset],
  );

  const ordersQuery = useProductionOrdersList(scope, orderFilters);
  const bomsQuery = useBomsList(scope, bomFilters);
  const setBomActive = useSetBomActive(scope);
  const orders = ordersQuery.data?.items ?? [];
  const orderSelection = useTableSelection(orders, (row) => row.id);
  const sortedOrders = [...orders].sort((a, b) => {
    const left = a[orderSort.key];
    const right = b[orderSort.key];
    if (left == null) return right == null ? 0 : 1;
    if (right == null) return -1;
    const order = left.localeCompare(right, undefined, { numeric: true });
    return orderSort.direction === "asc" ? order : -order;
  });
  const boms = bomsQuery.data?.items ?? [];
  const bomSelection = useTableSelection(boms, (row) => row.id);
  const sortedBoms = [...boms].sort((a, b) => {
    const order = a.finished_item_name.localeCompare(b.finished_item_name);
    return bomSortDirection === "asc" ? order : -order;
  });

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.production")}
      className="production-reveal min-w-0 space-y-2"
    >
      <PageHeader
        title={t("navigation.production")}
        description="Single-level Bills of Materials, shortage checks, and production orders with atomic stock consumption."
        actions={
          <>
          <Link
            to="/production/boms/new"
            className={buttonVariants({ variant: "outline" })}
          >
            <Plus className="size-4" aria-hidden="true" />
            New BOM
          </Link>
          <Link to="/production/orders/new" className={buttonVariants()}>
            <Plus className="size-4" aria-hidden="true" />
            New production order
          </Link>
          </>
        }
      />

      <Tabs
        className="gap-1"
        value={tab}
        onValueChange={(v) => setTab(v as "orders" | "boms" | "calculator")}
      >
        {tab === "orders" && (
          <div className="flex flex-wrap items-center gap-2">
            <SearchInput
              aria-label="Search production orders"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Search order # or finished item…"
              className="min-h-11"
              wrapperClassName="min-w-0 flex-[1_1_13rem]"
            />
            <div className="min-w-0">
              <label htmlFor="po_status_filter" className="sr-only">
                Status
              </label>
              <select
                id="po_status_filter"
                value={statusFilter}
                onChange={(e) => {
                  setStatusFilter(
                    e.target.value as ProductionOrderListFilters["status"],
                  );
                  setOrderOffset(0);
                }}
                className="min-h-11 max-w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="all">All statuses</option>
                <option value="draft">Draft</option>
                <option value="in_progress">In Progress</option>
                <option value="completed">Completed</option>
                <option value="cancelled">Cancelled</option>
              </select>
            </div>
          </div>
        )}

        {tab === "boms" && (
          <div className="space-y-1">
            <SearchInput
              aria-label="Search BOMs"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Search finished item or SKU…"
              className="min-h-11"
            />
            <label className="flex min-h-8 items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={activeBomsOnly}
                onChange={(e) => {
                  setActiveBomsOnly(e.target.checked);
                  setBomOffset(0);
                }}
                className="size-4 shrink-0"
              />
              Active BOMs only
            </label>
          </div>
        )}

        <TabsList>
          <TabsTrigger value="orders">
            Production Orders
          </TabsTrigger>
          <TabsTrigger value="boms">
            Bills of Materials (BOMs)
          </TabsTrigger>
          <TabsTrigger value="calculator">
            Shortage Calculator
          </TabsTrigger>
        </TabsList>

        <TabsContent value="orders" className="space-y-2">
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
          ) : orders.length === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No production orders match your filters.
              </p>
            </div>
          ) : (
            <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                {ordersQuery.data && ordersQuery.data.total > PAGE_SIZE && (
                  <caption className="p-2 text-left text-muted-foreground">
                    Sorting applies only to the current page.
                  </caption>
                )}
                <thead className="border-b bg-muted">
                  <tr>
                    <TableSelectAll selection={orderSelection} />
                    {orderSortColumns.map(({ key, label }) => (
                      <SortableTableHeading
                        key={key}
                        direction={
                          orderSort.key === key ? orderSort.direction : undefined
                        }
                        onSort={() =>
                          setOrderSort((current) => ({
                            key,
                            direction:
                              current.key === key && current.direction === "asc"
                                ? "desc"
                                : "asc",
                          }))
                        }
                      >
                        {label}
                      </SortableTableHeading>
                    ))}
                    <th className="p-2 text-right">Planned / Produced</th>
                    <th className="p-2 text-right">Total Cost</th>
                    <th className="p-2 text-right">Unit Cost</th>
                    <th className="p-2">Status</th>
                    <th className="p-2 text-right">Action</th>
                  </tr>
                </thead>
                <tbody>
                  {sortedOrders.map((po) => (
                    <tr key={po.id} className="border-b">
                      <TableSelectRow
                        selection={orderSelection}
                        rowId={po.id}
                        label={po.doc_number ?? `Draft: ${po.finished_item_name}`}
                      />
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
                          className="inline-flex min-h-11 items-center rounded-md border border-border px-3 text-xs font-medium"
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
          {ordersQuery.data && (
            <TablePagination
              total={ordersQuery.data.total}
              offset={orderOffset}
              pageSize={PAGE_SIZE}
              onPageChange={setOrderOffset}
              disabled={ordersQuery.isPlaceholderData}
            />
          )}
        </TabsContent>

        <TabsContent value="boms" className="space-y-2">
          {bomsQuery.isPending ? (
            <p role="status">Loading BOMs…</p>
          ) : boms.length === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No Bills of Materials defined yet.
              </p>
            </div>
          ) : (
            <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                {bomsQuery.data && bomsQuery.data.total > PAGE_SIZE && (
                  <caption className="p-2 text-left text-muted-foreground">
                    Sorting applies only to the current page.
                  </caption>
                )}
                <thead className="border-b bg-muted">
                  <tr>
                    <TableSelectAll selection={bomSelection} />
                    <SortableTableHeading
                      direction={bomSortDirection}
                      onSort={() =>
                        setBomSortDirection((dir) =>
                          dir === "asc" ? "desc" : "asc",
                        )
                      }
                    >
                      Finished Item
                    </SortableTableHeading>
                    <th className="p-2">Version</th>
                    <th className="p-2">Components</th>
                    <th className="p-2">Status</th>
                    <th className="p-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {sortedBoms.map((bom) => (
                    <tr key={bom.id} className="border-b">
                      <TableSelectRow
                        selection={bomSelection}
                        rowId={bom.id}
                        label={`${bom.finished_item_name} · v${bom.version}`}
                      />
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
                          <button
                            type="button"
                            disabled={setBomActive.isPending}
                            onClick={() => {
                              void setBomActive.mutateAsync({
                                id: bom.id,
                                isActive: !bom.is_active,
                              });
                            }}
                            className="min-h-11 rounded-md border border-border px-3 text-xs font-medium"
                          >
                            {bom.is_active ? "Deactivate" : "Activate"}
                          </button>
                          <Link
                            to={`/production/boms/${bom.id}/edit`}
                            className="inline-flex min-h-11 items-center rounded-md border border-border px-3 text-xs font-medium"
                          >
                            {bom.is_used ? "New version" : "Edit"}
                          </Link>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {bomsQuery.data && (
            <TablePagination
              total={bomsQuery.data.total}
              offset={bomOffset}
              pageSize={PAGE_SIZE}
              onPageChange={setBomOffset}
              disabled={bomsQuery.isPlaceholderData}
            />
          )}
        </TabsContent>

        <TabsContent value="calculator">
          <FeasibilityCalculatorPanel />
        </TabsContent>
      </Tabs>
    </section>
  );
}
