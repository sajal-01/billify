// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { DatePickerInput } from "@/components/ui/date-picker-input";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery } from "@tanstack/react-query";
import { PageHeader } from "@/components/common/PageHeader";
import { useUIStore } from "@/stores/ui-store";
import { formatINR } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { inventoryKeys } from "@/features/inventory/api/query-keys";
import { useWarehouses } from "@/features/inventory/api/inventory-api";

type Tab = "ageing" | "slow" | "reorder";

const AGEING_BUCKETS = [
  { key: "bucket_0_30", label: "0–30 days" },
  { key: "bucket_31_60", label: "31–60 days" },
  { key: "bucket_61_90", label: "61–90 days" },
  { key: "bucket_91_180", label: "91–180 days" },
  { key: "bucket_181_365", label: "181–365 days" },
  { key: "bucket_over_365", label: "Over 365 days" },
] as const;

const DAY_WINDOWS = [30, 60, 90, 180] as const;

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof IpcError ? err.message : fallback;
}

/**
 * B06: stock ageing (FIFO layers, analysis only), slow/dead stock and reorder
 * suggestions. None of these screens writes anything; valuation stays
 * weighted-average.
 */
export function StockAnalyticsPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [tab, setTab] = useState<Tab>("ageing");
  const [warehouseId, setWarehouseId] = useState("");
  const [asOfDate, setAsOfDate] = useState("");
  const [slowDays, setSlowDays] = useState<(typeof DAY_WINDOWS)[number]>(90);

  const warehousesQuery = useWarehouses(scope);
  const godowns = warehousesQuery.data ?? [];

  const ageingQuery = useQuery({
    queryKey: scope
      ? [
          ...inventoryKeys.lists(scope),
          "ageing",
          warehouseId,
          asOfDate,
        ]
      : ["inventory", "ageing", "disabled"],
    queryFn: () =>
      unwrapCommand(
        commands.getStockAgeing({
          warehouse_id: warehouseId || null,
          item_id: null,
          as_of_date: asOfDate || null,
          limit: 200,
          offset: 0,
        }),
      ),
    enabled: scope !== null && tab === "ageing",
  });

  const slowQuery = useQuery({
    queryKey: scope
      ? [
          ...inventoryKeys.lists(scope),
          "slow-moving",
          warehouseId,
          slowDays,
        ]
      : ["inventory", "slow-moving", "disabled"],
    queryFn: () =>
      unwrapCommand(
        commands.getSlowMovingStock({
          days: slowDays,
          warehouse_id: warehouseId || null,
          limit: 200,
          offset: 0,
        }),
      ),
    enabled: scope !== null && tab === "slow",
  });

  const reorderQuery = useQuery({
    queryKey: scope
      ? [...inventoryKeys.lists(scope), "reorder", warehouseId]
      : ["inventory", "reorder", "disabled"],
    queryFn: () =>
      unwrapCommand(
        commands.getReorderReport({
          warehouse_id: warehouseId || null,
          limit: 200,
          offset: 0,
        }),
      ),
    enabled: scope !== null && tab === "reorder",
  });

  const ageing = ageingQuery.data;
  const slow = slowQuery.data;
  const reorder = reorderQuery.data;

  const tabs = useMemo(
    () =>
      [
        { key: "ageing" as const, label: t("inventory.ageingTab") },
        { key: "slow" as const, label: t("inventory.slowTab") },
        { key: "reorder" as const, label: t("inventory.reorderTab") },
      ],
    [t],
  );

  return (
    <section aria-label="Stock analytics" className="min-w-0 space-y-4">
      <PageHeader
        title={t("inventory.analyticsTitle")}
        description={t("inventory.analyticsSubtitle")}
      />

      <div className="flex flex-wrap items-end gap-3">
        <div className="flex flex-wrap gap-2" role="tablist" aria-label="Views">
          {tabs.map((entry) => (
            <button
              key={entry.key}
              type="button"
              role="tab"
              aria-selected={tab === entry.key}
              onClick={() => setTab(entry.key)}
              className={`min-h-11 rounded border px-3 text-sm ${
                tab === entry.key
                  ? "border-foreground bg-secondary font-medium"
                  : "border-border"
              }`}
            >
              {entry.label}
            </button>
          ))}
        </div>
        <div>
          <label htmlFor="analytics_godown" className="block text-xs font-medium">
            Godown
          </label>
          <select
            id="analytics_godown"
            value={warehouseId}
            onChange={(e) => setWarehouseId(e.target.value)}
            className="mt-1 min-h-11 rounded border border-input bg-background px-2 text-sm"
          >
            <option value="">Default godown</option>
            {godowns
              .filter((w) => w.is_active)
              .map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name}
                </option>
              ))}
          </select>
        </div>
        {tab === "ageing" && (
          <div>
            <label htmlFor="analytics_as_of" className="block text-xs font-medium">
              As of
            </label>
            <DatePickerInput
              id="analytics_as_of"
              value={asOfDate}
              onValueChange={setAsOfDate}
              className="mt-1 min-h-11"
            />
          </div>
        )}
        {tab === "slow" && (
          <div className="flex items-end gap-2">
            <span className="text-xs font-medium">
              {t("inventory.noSaleFor")}
            </span>
            {DAY_WINDOWS.map((days) => (
              <button
                key={days}
                type="button"
                aria-pressed={slowDays === days}
                onClick={() => setSlowDays(days)}
                className={`min-h-11 rounded border px-3 text-sm ${
                  slowDays === days
                    ? "border-foreground bg-secondary font-medium"
                    : "border-border"
                }`}
              >
                {days} days
              </button>
            ))}
          </div>
        )}
      </div>

      {tab === "ageing" && (
        <div className="space-y-2">
          {ageing && (
            <p className="m-0 text-sm text-muted-foreground">
              As of {ageing.as_of_date} · {ageing.total_quantity} units ·{" "}
              {formatINR(ageing.total_value)}
            </p>
          )}
          <div className="overflow-x-auto">
            <table data-slot="table" className="w-full text-sm">
              <caption className="sr-only">Stock ageing by FIFO layer</caption>
              <thead>
                <tr className="border-b text-left">
                  <th scope="col" className="py-2 pr-3">
                    Item
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Godown
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    Quantity
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    Value
                  </th>
                  {AGEING_BUCKETS.map((bucket) => (
                    <th
                      key={bucket.key}
                      scope="col"
                      className="py-2 pr-3 text-right"
                    >
                      {bucket.label}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {ageingQuery.isPending && (
                  <tr>
                    <td colSpan={10} className="py-3 text-muted-foreground">
                      Loading ageing…
                    </td>
                  </tr>
                )}
                {ageingQuery.isError && (
                  <tr>
                    <td colSpan={10} className="py-3 text-destructive">
                      {errorMessage(ageingQuery.error, "Unable to load ageing.")}
                    </td>
                  </tr>
                )}
                {!ageingQuery.isPending &&
                  (ageing?.rows.length ?? 0) === 0 && (
                    <tr>
                      <td colSpan={10} className="py-3 text-muted-foreground">
                        No stock on hand to age.
                      </td>
                    </tr>
                  )}
                {ageing?.rows.map((row) => (
                  <tr key={row.item_id} className="border-b">
                    <td className="py-2 pr-3">{row.item_name}</td>
                    <td className="py-2 pr-3">{row.warehouse_name}</td>
                    <td className="py-2 pr-3 text-right">{row.quantity}</td>
                    <td className="py-2 pr-3 text-right">
                      {formatINR(row.value)}
                    </td>
                    {AGEING_BUCKETS.map((bucket) => (
                      <td key={bucket.key} className="py-2 pr-3 text-right">
                        {row[bucket.key]}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === "slow" && (
        <div className="overflow-x-auto">
          <table data-slot="table" className="w-full text-sm">
            <caption className="sr-only">Slow-moving and dead stock</caption>
            <thead>
              <tr className="border-b text-left">
                <th scope="col" className="py-2 pr-3">
                  Item
                </th>
                <th scope="col" className="py-2 pr-3">
                  Godown
                </th>
                <th scope="col" className="py-2 pr-3 text-right">
                  Quantity
                </th>
                <th scope="col" className="py-2 pr-3 text-right">
                  Value
                </th>
                <th scope="col" className="py-2 pr-3">
                  Last sold
                </th>
                <th scope="col" className="py-2">
                  Status
                </th>
              </tr>
            </thead>
            <tbody>
              {slowQuery.isPending && (
                <tr>
                  <td colSpan={6} className="py-3 text-muted-foreground">
                    Loading…
                  </td>
                </tr>
              )}
              {slowQuery.isError && (
                <tr>
                  <td colSpan={6} className="py-3 text-destructive">
                    {errorMessage(slowQuery.error, "Unable to load the report.")}
                  </td>
                </tr>
              )}
              {!slowQuery.isPending && (slow?.rows.length ?? 0) === 0 && (
                <tr>
                  <td colSpan={6} className="py-3 text-muted-foreground">
                    No stock has been idle for {slowDays} days.
                  </td>
                </tr>
              )}
              {slow?.rows.map((row) => (
                <tr key={row.item_id} className="border-b">
                  <td className="py-2 pr-3">{row.item_name}</td>
                  <td className="py-2 pr-3">{row.warehouse_name}</td>
                  <td className="py-2 pr-3 text-right">{row.quantity}</td>
                  <td className="py-2 pr-3 text-right">
                    {formatINR(row.value)}
                  </td>
                  <td className="py-2 pr-3">
                    {row.last_outward_date ?? "Never"}
                    {row.days_since_outward != null
                      ? ` (${row.days_since_outward} d)`
                      : ""}
                  </td>
                  <td
                    className={`py-2 ${
                      row.is_dead ? "font-medium text-destructive" : ""
                    }`}
                  >
                    {row.is_dead
                      ? t("inventory.deadStock")
                      : t("inventory.slowMovingLabel")}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {tab === "reorder" && (
        <div className="space-y-2">
          <p className="m-0 text-xs text-muted-foreground">
            Suggested quantities are a guide only; nothing is ordered.
          </p>
          <div className="overflow-x-auto">
            <table data-slot="table" className="w-full text-sm">
              <caption className="sr-only">Reorder suggestions</caption>
              <thead>
                <tr className="border-b text-left">
                  <th scope="col" className="py-2 pr-3">
                    Item
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Godown
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    On hand
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    Reorder level
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    Suggested qty
                  </th>
                  <th scope="col" className="py-2 text-right">
                    Suggested value
                  </th>
                </tr>
              </thead>
              <tbody>
                {reorderQuery.isPending && (
                  <tr>
                    <td colSpan={6} className="py-3 text-muted-foreground">
                      Loading…
                    </td>
                  </tr>
                )}
                {reorderQuery.isError && (
                  <tr>
                    <td colSpan={6} className="py-3 text-destructive">
                      {errorMessage(
                        reorderQuery.error,
                        "Unable to load the reorder report.",
                      )}
                    </td>
                  </tr>
                )}
                {!reorderQuery.isPending && (reorder?.rows.length ?? 0) === 0 && (
                  <tr>
                    <td colSpan={6} className="py-3 text-muted-foreground">
                      Every item is above its reorder level.
                    </td>
                  </tr>
                )}
                {reorder?.rows.map((row) => (
                  <tr key={row.item_id} className="border-b">
                    <td className="py-2 pr-3">{row.item_name}</td>
                    <td className="py-2 pr-3">{row.warehouse_name}</td>
                    <td className="py-2 pr-3 text-right">{row.on_hand}</td>
                    <td className="py-2 pr-3 text-right">
                      {row.reorder_level}
                    </td>
                    <td className="py-2 pr-3 text-right font-medium">
                      {row.suggested_qty}
                    </td>
                    <td className="py-2 text-right">
                      {formatINR(row.suggested_value)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </section>
  );
}
