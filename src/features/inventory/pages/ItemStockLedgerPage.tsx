// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { TablePagination } from "@/components/common/TablePagination";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
import { useRef, useState } from "react";
import { PackagePlus, SlidersHorizontal } from "lucide-react";
import { Link, useParams } from "react-router";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useItemStockLedger,
  useAssignStockToBatch,
  useAssignStockToSerials,
  useUpdateItemTrackingFlags,
  useWarehouses,
} from "@/features/inventory/api/inventory-api";
import { StockAdjustmentDialog } from "@/features/inventory/components/StockAdjustmentDialog";
import type { StockMutationResult } from "@/types/generated/bindings";

const PAGE_SIZE = 200;

function sourceDocHref(
  docType: string,
  docId: string | null,
): string | null {
  if (!docId) return null;
  if (
    docType.startsWith("sales_invoice") ||
    docType.startsWith("credit_note") ||
    docType.startsWith("debit_note")
  ) {
    return `/sales/${docId}`;
  }
  if (
    docType.startsWith("purchase_bill") ||
    docType.startsWith("purchase_return")
  ) {
    return `/purchases/${docId}`;
  }
  return null;
}

function sourceDocLabel(docType: string): string {
  return docType.replace(/_/g, " ");
}

export function ItemStockLedgerPage() {
  const { itemId } = useParams<{ itemId: string }>();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".item-ledger-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [{ from, to }, setDateRange] = useState({ from: "", to: "" });
  const [offset, setOffset] = useState(0);
  const [sortDirection, setSortDirection] = useState<SortDirection>("desc");
  const [dialogMode, setDialogMode] = useState<"adjustment" | "opening" | null>(
    null,
  );
  const [banner, setBanner] = useState<string | null>(null);
  const [warningBanner, setWarningBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [warehouseId, setWarehouseId] = useState("");

  const warehousesQuery = useWarehouses(scope);
  const warehouses = warehousesQuery.data ?? [];
  const showWarehouseSelect = warehouses.length > 1;
  const selectedWarehouse = warehouses.find((wh) => wh.id === warehouseId);

  const ledgerQuery = useItemStockLedger(
    scope,
    itemId
      ? {
          item_id: itemId,
          warehouse_id: showWarehouseSelect ? warehouseId || null : null,
          from_date: from || null,
          to_date: to || null,
          limit: PAGE_SIZE,
          offset,
        }
      : null,
  );
  const updateFlags = useUpdateItemTrackingFlags(scope);
  const assignBatch = useAssignStockToBatch(scope);
  const assignSerials = useAssignStockToSerials(scope);
  const [rescueVisible, setRescueVisible] = useState(false);
  const [rescueBatchNo, setRescueBatchNo] = useState("");
  const [rescueBatchExpiry, setRescueBatchExpiry] = useState("");
  const [rescueSerials, setRescueSerials] = useState("");

  const item = ledgerQuery.data?.item;
  const movements = ledgerQuery.data?.movements ?? [];
  const movementSelection = useTableSelection(movements, (row) => row.id);
  // Retain backend order for same-day movements and keep their recorded balances.
  const sortedMovements =
    sortDirection === "asc"
      ? [...movements].sort((a, b) =>
          a.movement_date.localeCompare(b.movement_date),
        )
      : movements;

  async function toggleFlag(
    flag: "track_batch" | "track_serial" | "has_expiry",
    nextVal: boolean,
  ) {
    if (!item) return;
    setErrorBanner(null);
    setBanner(null);
    try {
      await updateFlags.mutateAsync({
        item_id: item.item_id,
        track_batch: flag === "track_batch" ? nextVal : item.track_batch,
        track_serial: flag === "track_serial" ? nextVal : item.track_serial,
        has_expiry: flag === "has_expiry" ? nextVal : item.has_expiry,
      });
      setBanner("Item tracking flags updated.");
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError
          ? err.message
          : "Unable to update tracking flags.",
      );
      if (
        err instanceof IpcError &&
        (err.code === "TRACKING_REQUIRES_BATCH_ASSIGNMENT" ||
          err.code === "TRACKING_REQUIRES_SERIAL_ASSIGNMENT")
      ) {
        setRescueVisible(true);
      }
    }
  }

  async function submitBatchRescue() {
    if (!item) return;
    setErrorBanner(null);
    setBanner(null);
    try {
      const result = await assignBatch.mutateAsync({
        item_id: item.item_id,
        warehouse_id: null,
        batch_no: rescueBatchNo.trim(),
        expiry_date: rescueBatchExpiry.trim() || null,
        quantity: null,
      });
      setBanner(`Assigned ${result.quantity} to batch ${result.batch_no}.`);
      setRescueBatchNo("");
      setRescueBatchExpiry("");
      setRescueVisible(false);
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError
          ? err.message
          : "Unable to assign stock to a batch.",
      );
    }
  }

  async function submitSerialRescue() {
    if (!item) return;
    setErrorBanner(null);
    setBanner(null);
    try {
      const result = await assignSerials.mutateAsync({
        item_id: item.item_id,
        warehouse_id: null,
        serials: rescueSerials
          .split(/[,\n]/)
          .map((s) => s.trim())
          .filter(Boolean),
      });
      setBanner(`${result.total} serial(s) now hold the existing stock.`);
      setRescueSerials("");
      setRescueVisible(false);
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError
          ? err.message
          : "Unable to register those serial numbers.",
      );
    }
  }

  function handleMutationSuccess(res: StockMutationResult) {
    setErrorBanner(null);
    setBanner(
      `Recorded ${res.movement.direction.toUpperCase()} ${res.movement.quantity} ${res.movement.unit_code}. New balance: ${res.movement.running_stock} ${res.movement.unit_code}.`,
    );
    setWarningBanner(res.warning ?? null);
  }

  return (
    <section
      ref={pageRef}
      aria-label="Item stock ledger"
      className="item-ledger-reveal space-y-4"
    >
      <PageActions backTo="/inventory">
        {item?.track_stock && (
          <>
            <Button
              type="button"
              variant="outline"
              onClick={() => setDialogMode("opening")}
            >
              <PackagePlus className="size-4" aria-hidden="true" />
              Set opening stock
            </Button>
            <Button
              type="button"
              variant="warning"
              onClick={() => setDialogMode("adjustment")}
            >
              <SlidersHorizontal className="size-4" aria-hidden="true" />
              Stock adjustment
            </Button>
          </>
        )}
      </PageActions>

      <div>
        <h1 className="m-0">
          {item ? `${item.item_name} — Stock Ledger` : "Item Stock Ledger"}
        </h1>
        {item && (
          <p className="m-0 text-sm text-muted-foreground">
            {item.sku ? `SKU: ${item.sku} · ` : ""}
            {item.hsn_sac_code ? `HSN: ${item.hsn_sac_code} · ` : ""}
            Warehouse: {item.warehouse_name}
          </p>
        )}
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

      {ledgerQuery.isPending ? (
        <p role="status">Loading stock ledger…</p>
      ) : ledgerQuery.isError || !item ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load item stock ledger.</p>
          <button
            type="button"
            onClick={() => {
              void ledgerQuery.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : (
        <>
          <div className="grid gap-3 sm:grid-cols-4">
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Current On Hand
              </div>
              <div
                className={`mt-1 text-2xl font-semibold ${item.is_low_stock ? "text-destructive" : ""}`}
              >
                {item.current_stock} {item.unit_code}
              </div>
            </div>
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Weighted Avg Cost
              </div>
              <div className="mt-1 text-2xl font-semibold">
                {formatINR(item.wac_cost)}
              </div>
            </div>
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Stock Valuation
              </div>
              <div className="mt-1 text-2xl font-semibold">
                {formatINR(item.stock_value)}
              </div>
            </div>
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Reorder Level
              </div>
              <div className="mt-1 text-2xl font-semibold">
                {item.reorder_level} {item.unit_code}
              </div>
            </div>
          </div>

          <div className="diagnostic flex flex-wrap items-center justify-between gap-4">
            <div className="flex flex-wrap items-center gap-4">
              <span className="text-sm font-medium">
                Optional tracking flags:
              </span>
              <label className="flex min-h-11 items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={item.track_batch}
                  disabled={!item.track_stock || updateFlags.isPending}
                  onChange={(e) => {
                    void toggleFlag("track_batch", e.target.checked);
                  }}
                  className="h-5 w-5"
                />
                Track batch numbers
              </label>
              <label className="flex min-h-11 items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={item.track_serial}
                  disabled={!item.track_stock || updateFlags.isPending}
                  onChange={(e) => {
                    void toggleFlag("track_serial", e.target.checked);
                  }}
                  className="h-5 w-5"
                />
                Track serial numbers
              </label>
              <label className="flex min-h-11 items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={item.has_expiry}
                  disabled={!item.track_stock || updateFlags.isPending}
                  onChange={(e) => {
                    void toggleFlag("has_expiry", e.target.checked);
                  }}
                  className="h-5 w-5"
                />
                Track expiry dates
              </label>
            </div>

            {rescueVisible && (
              <div className="mt-2 grid gap-3 rounded-md border border-border p-3 sm:grid-cols-2">
                <div>
                  <h3 className="m-0 text-sm font-medium">
                    Assign existing stock to a batch
                  </h3>
                  <p className="mt-1 text-xs text-muted-foreground">
                    Batch or expiry tracking can only start once every on-hand
                    unit belongs to a batch.
                  </p>
                  <label
                    htmlFor="rescue_batch_no"
                    className="mt-2 block text-xs font-medium"
                  >
                    Batch no.
                  </label>
                  <input
                    id="rescue_batch_no"
                    type="text"
                    value={rescueBatchNo}
                    onChange={(e) => setRescueBatchNo(e.target.value)}
                    className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                  />
                  <label
                    htmlFor="rescue_batch_expiry"
                    className="mt-2 block text-xs font-medium"
                  >
                    Expiry date
                  </label>
                  <input
                    id="rescue_batch_expiry"
                    type="date"
                    value={rescueBatchExpiry}
                    onChange={(e) => setRescueBatchExpiry(e.target.value)}
                    className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                  />
                  <button
                    type="button"
                    className="mt-2 min-h-11 text-sm"
                    disabled={!rescueBatchNo.trim() || assignBatch.isPending}
                    onClick={() => void submitBatchRescue()}
                  >
                    Assign to batch
                  </button>
                </div>
                <div>
                  <h3 className="m-0 text-sm font-medium">
                    Register existing serials
                  </h3>
                  <p className="mt-1 text-xs text-muted-foreground">
                    One serial per on-hand unit, separated by commas or new
                    lines.
                  </p>
                  <label
                    htmlFor="rescue_serials"
                    className="mt-2 block text-xs font-medium"
                  >
                    Serial numbers
                  </label>
                  <textarea
                    id="rescue_serials"
                    rows={4}
                    value={rescueSerials}
                    onChange={(e) => setRescueSerials(e.target.value)}
                    className="mt-1 w-full rounded border border-input bg-background px-2 text-sm"
                  />
                  <button
                    type="button"
                    className="mt-2 min-h-11 text-sm"
                    disabled={!rescueSerials.trim() || assignSerials.isPending}
                    onClick={() => void submitSerialRescue()}
                  >
                    Register serials
                  </button>
                </div>
              </div>
            )}

            <DateRangePicker
              label="Movement date range"
              from={from}
              to={to}
              onChange={(from, to) => {
                setDateRange({ from, to });
                setOffset(0);
              }}
            />
          </div>

          {showWarehouseSelect && (
            <div className="diagnostic flex flex-wrap items-center gap-2">
              <label htmlFor="ledger_warehouse" className="text-sm font-medium">
                Godown:
              </label>
              <select
                id="ledger_warehouse"
                value={warehouseId}
                onChange={(e) => {
                  setWarehouseId(e.target.value);
                  setOffset(0);
                }}
                className="min-h-11 max-w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="">Default godown</option>
                {warehouses.map((wh) => (
                  <option key={wh.id} value={wh.id}>
                    {wh.name}
                  </option>
                ))}
              </select>
            </div>
          )}

          {movements.length === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                {selectedWarehouse
                  ? `No stock movements recorded yet for this item in ${selectedWarehouse.name}.`
                  : "No stock movements recorded yet for this item."}
              </p>
            </div>
          ) : (
            <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                {ledgerQuery.data &&
                  ledgerQuery.data.total > PAGE_SIZE && (
                    <caption className="p-2 text-left text-muted-foreground">
                      Sorting applies only to the current page.
                    </caption>
                  )}
                <thead className="border-b bg-muted">
                  <tr>
                    <TableSelectAll selection={movementSelection} />
                    <SortableTableHeading
                      direction={sortDirection}
                      onSort={() =>
                        setSortDirection((dir) =>
                          dir === "asc" ? "desc" : "asc",
                        )
                      }
                    >
                      Date
                    </SortableTableHeading>
                    <th className="p-2">Source / Document</th>
                    <th className="p-2">Dir</th>
                    <th className="p-2 text-right">Qty</th>
                    <th className="p-2 text-right">Unit Cost</th>
                    <th className="p-2 text-right">Running Bal</th>
                    <th className="p-2 text-right">Running WAC</th>
                    <th className="p-2">Notes / Batch / Expiry</th>
                  </tr>
                </thead>
                <tbody>
                  {sortedMovements.map((mov) => {
                    const href = sourceDocHref(
                      mov.source_doc_type,
                      mov.source_doc_id,
                    );
                    return (
                      <tr key={mov.id} className="border-b">
                        <TableSelectRow
                          selection={movementSelection}
                          rowId={mov.id}
                          label={`${formatDate(mov.movement_date)} · ${mov.source_doc_number ?? sourceDocLabel(mov.source_doc_type)} · ${mov.quantity} ${mov.unit_code}`}
                        />
                        <td className="p-2">{formatDate(mov.movement_date)}</td>
                        <td className="p-2">
                          <span className="capitalize">
                            {sourceDocLabel(mov.source_doc_type)}
                          </span>
                          {mov.source_doc_number && (
                            <div>
                              {href ? (
                                <Link
                                  to={href}
                                  className="font-mono text-xs text-primary underline"
                                >
                                  {mov.source_doc_number}
                                </Link>
                              ) : (
                                <span className="font-mono text-xs">
                                  {mov.source_doc_number}
                                </span>
                              )}
                            </div>
                          )}
                        </td>
                        <td className="p-2">
                          <span
                            className={`rounded px-1.5 py-0.5 text-xs font-semibold uppercase ${
                              mov.direction === "in"
                                ? "border border-success text-success"
                                : "border border-destructive text-destructive"
                            }`}
                          >
                            {mov.direction}
                          </span>
                        </td>
                        <td className="p-2 text-right font-mono font-medium">
                          {mov.direction === "in" ? "+" : "-"}
                          {mov.quantity} {mov.unit_code}
                        </td>
                        <td className="p-2 text-right font-mono">
                          {formatINR(mov.unit_cost)}
                        </td>
                        <td className="p-2 text-right font-semibold">
                          {mov.running_stock} {mov.unit_code}
                        </td>
                        <td className="p-2 text-right font-mono">
                          {formatINR(mov.running_wac)}
                        </td>
                        <td className="p-2 text-xs text-muted-foreground">
                          {mov.reason && <div>{mov.reason}</div>}
                          {(mov.batch_no || mov.serial_no || mov.expiry_date) && (
                            <div>
                              {mov.batch_no ? `Batch: ${mov.batch_no} ` : ""}
                              {mov.serial_no ? `SN: ${mov.serial_no} ` : ""}
                              {mov.expiry_date
                                ? `Exp: ${formatDate(mov.expiry_date)}`
                                : ""}
                            </div>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
          <TablePagination
            total={ledgerQuery.data.total}
            offset={offset}
            pageSize={PAGE_SIZE}
            onPageChange={setOffset}
            disabled={ledgerQuery.isPlaceholderData}
          />
        </>
      )}

      <StockAdjustmentDialog
        open={dialogMode !== null}
        mode={dialogMode ?? "adjustment"}
        item={item ?? null}
        onOpenChange={(open) => {
          if (!open) setDialogMode(null);
        }}
        onSuccess={handleMutationSuccess}
      />
    </section>
  );
}
