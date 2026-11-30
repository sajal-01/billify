// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useRef, useState } from "react";
import { Link, useParams } from "react-router";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useItemStockLedger,
  useUpdateItemTrackingFlags,
} from "@/features/inventory/api/inventory-api";
import { StockAdjustmentDialog } from "@/features/inventory/components/StockAdjustmentDialog";
import type { StockMutationResult } from "@/types/generated/bindings";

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

  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [dialogMode, setDialogMode] = useState<"adjustment" | "opening" | null>(
    null,
  );
  const [banner, setBanner] = useState<string | null>(null);
  const [warningBanner, setWarningBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const ledgerQuery = useItemStockLedger(
    scope,
    itemId
      ? {
          item_id: itemId,
          warehouse_id: null,
          from_date: fromDate || null,
          to_date: toDate || null,
          limit: 200,
          offset: 0,
        }
      : null,
  );
  const updateFlags = useUpdateItemTrackingFlags(scope);

  const item = ledgerQuery.data?.item;
  const movements = ledgerQuery.data?.movements ?? [];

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
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <Link to="/inventory" className="text-sm text-primary underline">
            ← Back to Inventory
          </Link>
          <h1 className="mt-1 mb-0">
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

        {item?.track_stock && (
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => setDialogMode("opening")}
              className="min-h-[44px] min-w-[44px] rounded-md border border-border px-4 text-sm font-medium"
            >
              Set opening stock
            </button>
            <button
              type="button"
              onClick={() => setDialogMode("adjustment")}
              className="min-h-[44px] min-w-[44px] rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground"
            >
              + Stock adjustment
            </button>
          </div>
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
              <label className="flex min-h-[44px] items-center gap-2 text-sm">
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
              <label className="flex min-h-[44px] items-center gap-2 text-sm">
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
              <label className="flex min-h-[44px] items-center gap-2 text-sm">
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

            <div className="flex flex-wrap items-center gap-2">
              <label htmlFor="ledger_from" className="text-xs font-medium">
                From:
              </label>
              <input
                id="ledger_from"
                type="date"
                value={fromDate}
                onChange={(e) => setFromDate(e.target.value)}
                className="min-h-[44px] rounded-md border border-input bg-background px-2 text-sm"
              />
              <label htmlFor="ledger_to" className="text-xs font-medium">
                To:
              </label>
              <input
                id="ledger_to"
                type="date"
                value={toDate}
                onChange={(e) => setToDate(e.target.value)}
                className="min-h-[44px] rounded-md border border-input bg-background px-2 text-sm"
              />
            </div>
          </div>

          {movements.length === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No stock movements recorded yet for this item.
              </p>
            </div>
          ) : (
            <div className="overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <th className="p-2">Date</th>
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
                  {movements.map((mov) => {
                    const href = sourceDocHref(
                      mov.source_doc_type,
                      mov.source_doc_id,
                    );
                    return (
                      <tr key={mov.id} className="border-b">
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
