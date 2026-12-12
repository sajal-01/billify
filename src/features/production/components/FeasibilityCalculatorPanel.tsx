// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { useState } from "react";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
import { formatINR } from "@/lib/format";
import { useUIStore } from "@/stores/ui-store";
import {
  useBomsList,
  useProductionFeasibility,
} from "@/features/production/api/production-api";

export type FeasibilityCalculatorPanelProps = {
  /** When passed from an order form, tracks that finished item & qty directly. */
  fixedFinishedItemId?: string;
  fixedQty?: string;
};

export function FeasibilityCalculatorPanel({
  fixedFinishedItemId,
  fixedQty,
}: FeasibilityCalculatorPanelProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const bomsQuery = useBomsList(scope, {
    search: "",
    activeOnly: true,
    finishedItemId: "",
    limit: 200,
    offset: 0,
  });

  const [selectedFinishedId, setSelectedFinishedId] = useState("");
  const [qtyInput, setQtyInput] = useState("");
  const [shortfallSort, setShortfallSort] = useState<SortDirection>();

  const activeBoms = bomsQuery.data?.items ?? [];
  const effectiveFinishedId =
    fixedFinishedItemId ?? (selectedFinishedId || activeBoms[0]?.finished_item_id || "");
  const effectiveQty = (fixedQty ?? qtyInput).trim() || "1";

  const feasibilityQuery = useProductionFeasibility(
    scope,
    effectiveFinishedId,
    effectiveQty,
  );
  const data = feasibilityQuery.data;
  const components = data?.components ?? [];
  const componentSelection = useTableSelection(components, (row) => row.component_item_id);
  const sortedComponents = shortfallSort
    ? [...components].sort((a, b) => {
        const difference = Number(a.shortfall_qty) - Number(b.shortfall_qty);
        return shortfallSort === "asc" ? difference : -difference;
      })
    : components;

  return (
    <section
      aria-label="Production shortage calculator"
      className="diagnostic min-w-0 space-y-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <h2 className="m-0 text-base font-semibold">
            Can I produce N units?
          </h2>
          <p className="m-0 text-xs text-muted-foreground">
            Read-only component availability, scrap allowance, and cost
            estimate check.
          </p>
        </div>
        {data && (
          <span
            className={`shrink-0 whitespace-nowrap rounded-md border px-2.5 py-1 text-xs font-semibold ${
              data.blocked_by_policy || data.has_zero_cost
                ? "border-destructive text-destructive"
                : data.has_shortage
                  ? "border-amber-500 text-amber-600 dark:text-amber-400"
                  : "border-success text-success"
            }`}
          >
            {data.has_zero_cost
              ? "Blocked: component missing cost"
              : data.blocked_by_policy
                ? "Blocked: insufficient stock"
                : data.has_shortage
                  ? `Shortage (${data.negative_stock_policy})`
                  : "Ready to produce"}
          </span>
        )}
      </div>

      {!fixedFinishedItemId && (
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label
              htmlFor="calc_finished_item"
              className="block text-xs font-medium"
            >
              Finished item (active BOM)
            </label>
            <select
              id="calc_finished_item"
              value={effectiveFinishedId}
              onChange={(e) => setSelectedFinishedId(e.target.value)}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
            >
              {activeBoms.length === 0 ? (
                <option value="">No active BOMs found</option>
              ) : (
                activeBoms.map((bom) => (
                  <option
                    key={bom.id}
                    value={bom.finished_item_id}
                  >{`${bom.finished_item_name} (v${bom.version})`}</option>
                ))
              )}
            </select>
          </div>
          <div>
            <label htmlFor="calc_qty" className="block text-xs font-medium">
              Units to produce (N)
            </label>
            <input
              id="calc_qty"
              type="text"
              inputMode="decimal"
              value={qtyInput}
              onChange={(e) => setQtyInput(e.target.value)}
              placeholder="1"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
            />
          </div>
        </div>
      )}

      {!effectiveFinishedId ? (
        <p className="m-0 text-sm text-muted-foreground">
          Select a finished item with an active BOM to check material readiness.
        </p>
      ) : feasibilityQuery.isPending ? (
        <p role="status" className="m-0 text-sm">
          Checking component stock…
        </p>
      ) : feasibilityQuery.isError ? (
        <p role="alert" className="m-0 text-sm text-destructive">
          Unable to calculate production feasibility for the entered quantity.
        </p>
      ) : (
        data && (
          <div className="space-y-3">
            {data.cost_estimated && (
              <p
                role="status"
                className="m-0 rounded border border-amber-500 p-2 text-xs text-amber-600 dark:text-amber-400"
              >
                Warning: One or more components have zero WAC; estimated using
                catalog purchase price.
              </p>
            )}
            <div
              tabIndex={0}
              role="region"
              aria-label="Component feasibility breakdown"
              className="table-scroll overflow-x-auto rounded-md border border-border"
            >
              <table className="w-full min-w-[540px] text-left text-xs sm:text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <TableSelectAll selection={componentSelection} />
                    <th className="p-2">Component</th>
                    <th className="whitespace-nowrap p-2 text-right">
                      BOM × (1+Scrap)
                    </th>
                    <th className="whitespace-nowrap p-2 text-right">Required</th>
                    <th className="whitespace-nowrap p-2 text-right">Available</th>
                    <SortableTableHeading
                      className="text-right"
                      direction={shortfallSort}
                      onSort={() =>
                        setShortfallSort((dir) => (dir === "asc" ? "desc" : "asc"))
                      }
                    >
                      Shortfall
                    </SortableTableHeading>
                    <th className="whitespace-nowrap p-2 text-right">Est. Cost</th>
                  </tr>
                </thead>
                <tbody>
                  {sortedComponents.map((comp) => (
                    <tr key={comp.component_item_id} className="border-b">
                      <TableSelectRow
                        selection={componentSelection}
                        rowId={comp.component_item_id}
                        label={comp.component_item_name}
                      />
                      <td className="p-2 font-medium">
                        <div>{comp.component_item_name}</div>
                        {(comp.is_cost_estimated || comp.has_zero_cost) && (
                          <div className="mt-1 flex flex-wrap gap-1">
                            {comp.is_cost_estimated && (
                              <span className="inline-flex whitespace-nowrap rounded border border-amber-500 px-1.5 py-0.5 text-[11px] text-amber-600 dark:text-amber-400">
                                Est. cost
                              </span>
                            )}
                            {comp.has_zero_cost && (
                              <span className="inline-flex whitespace-nowrap rounded border border-destructive px-1.5 py-0.5 text-[11px] text-destructive">
                                No cost
                              </span>
                            )}
                          </div>
                        )}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {comp.bom_qty} {comp.unit_code}
                        {comp.scrap_bp > 0
                          ? ` (+${(comp.scrap_bp / 100).toFixed(2)}%)`
                          : ""}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {comp.required_qty} {comp.unit_code}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {comp.available_qty} {comp.unit_code}
                      </td>
                      <td
                        className={`p-2 text-right font-mono font-semibold ${
                          comp.shortfall_qty !== "0"
                            ? "text-destructive"
                            : "text-success"
                        }`}
                      >
                        {comp.shortfall_qty} {comp.unit_code}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {formatINR(comp.line_cost)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
              <span>
                BOM v{data.bom_version} · Negative stock policy:{" "}
                <strong>{data.negative_stock_policy}</strong>
              </span>
              <span>
                Estimated component cost:{" "}
                <strong className="text-foreground">
                  {formatINR(data.estimated_components_cost)}
                </strong>
              </span>
            </div>
          </div>
        )
      )}
    </section>
  );
}
