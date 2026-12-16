// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/common/PageHeader";
import { Button } from "@/components/ui/button";
import { useUIStore } from "@/stores/ui-store";
import { formatDate } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import {
  useExpiringBatches,
  useItemSerials,
  useSetSerialWarranty,
} from "@/features/inventory/api/inventory-api";
import type { ItemSerialDto } from "@/types/generated/bindings";

type Tab = "expiry" | "serials";

const WINDOWS = [30, 60, 90] as const;

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof IpcError ? err.message : fallback;
}

/**
 * B05: batch expiry alerts (30/60/90 days) and serial history search.
 * Balances come from the append-only ledger through Rust; nothing is
 * recomputed in the browser.
 */
export function BatchExpiryPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [tab, setTab] = useState<Tab>("expiry");
  const [windowDays, setWindowDays] = useState<(typeof WINDOWS)[number]>(90);
  const [serialSearch, setSerialSearch] = useState("");
  const [serialStatus, setSerialStatus] = useState("");
  const [warrantyTarget, setWarrantyTarget] = useState<ItemSerialDto | null>(
    null,
  );
  const [warrantyStart, setWarrantyStart] = useState("");
  const [warrantyEnd, setWarrantyEnd] = useState("");
  const [warrantyNotes, setWarrantyNotes] = useState("");
  const [banner, setBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const expiryQuery = useExpiringBatches(scope, {
    within_days: windowDays,
    warehouse_id: null,
    limit: 200,
  });
  const serialsQuery = useItemSerials(scope, {
    item_id: null,
    serial_no: serialSearch.trim() || null,
    status: serialStatus || null,
    limit: 100,
    offset: 0,
  });
  const setWarranty = useSetSerialWarranty(scope);

  const expiry = expiryQuery.data;
  const serials = serialsQuery.data?.serials ?? [];

  function openWarranty(serial: ItemSerialDto) {
    setWarrantyTarget(serial);
    setWarrantyStart(serial.warranty_start_date ?? "");
    setWarrantyEnd(serial.warranty_end_date ?? "");
    setWarrantyNotes(serial.warranty_notes ?? "");
    setErrorBanner(null);
  }

  async function saveWarranty() {
    if (!warrantyTarget) return;
    setErrorBanner(null);
    try {
      await setWarranty.mutateAsync({
        serial_id: warrantyTarget.id,
        warranty_start_date: warrantyStart.trim() || null,
        warranty_end_date: warrantyEnd.trim() || null,
        warranty_notes: warrantyNotes.trim() || null,
      });
      setWarrantyTarget(null);
      setBanner("Warranty saved.");
    } catch (err) {
      setErrorBanner(errorMessage(err, "Unable to save warranty dates."));
    }
  }

  return (
    <section aria-label="Batches and serials" className="min-w-0 space-y-4">
      <PageHeader
        title={t("inventory.batchesTitle")}
        description={t("inventory.batchesSubtitle")}
      />

      {banner && (
        <p
          role="status"
          className="rounded-md border border-success p-2 text-sm text-success"
        >
          {banner}
        </p>
      )}
      {errorBanner && (
        <p
          role="alert"
          className="rounded-md border border-destructive p-2 text-sm text-destructive"
        >
          {errorBanner}
        </p>
      )}

      <div className="flex flex-wrap gap-2" role="tablist" aria-label="Views">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "expiry"}
          onClick={() => setTab("expiry")}
          className={`min-h-11 rounded border px-3 text-sm ${
            tab === "expiry"
              ? "border-foreground bg-secondary font-medium"
              : "border-border"
          }`}
        >
          {t("inventory.expiryTab")}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "serials"}
          onClick={() => setTab("serials")}
          className={`min-h-11 rounded border px-3 text-sm ${
            tab === "serials"
              ? "border-foreground bg-secondary font-medium"
              : "border-border"
          }`}
        >
          {t("inventory.serialsTab")}
        </button>
      </div>

      {tab === "expiry" && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-medium">
              {t("inventory.withinDays")}
            </span>
            {WINDOWS.map((days) => (
              <button
                key={days}
                type="button"
                aria-pressed={windowDays === days}
                onClick={() => setWindowDays(days)}
                className={`min-h-11 rounded border px-3 text-sm ${
                  windowDays === days
                    ? "border-foreground bg-secondary font-medium"
                    : "border-border"
                }`}
              >
                {days} {t("inventory.dayUnit")}
              </button>
            ))}
          </div>

          {expiry && (
            <div className="flex flex-wrap gap-4 text-sm">
              <span>
                <strong className="text-destructive">
                  {expiry.expired_count}
                </strong>{" "}
                already expired
              </span>
              <span>
                <strong>{expiry.within_30_days}</strong> within 30 days
              </span>
              <span>
                <strong>{expiry.within_60_days}</strong> within 60 days
              </span>
              <span>
                <strong>{expiry.within_90_days}</strong> within 90 days
              </span>
            </div>
          )}

          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <caption className="sr-only">
                Batches expiring within {windowDays} days
              </caption>
              <thead>
                <tr className="border-b text-left">
                  <th scope="col" className="py-2 pr-3">
                    Item
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Batch
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Godown
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Expiry
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    Balance
                  </th>
                  <th scope="col" className="py-2 text-right">
                    Days left
                  </th>
                </tr>
              </thead>
              <tbody>
                {expiryQuery.isPending && (
                  <tr>
                    <td colSpan={6} className="py-3 text-muted-foreground">
                      Loading batches…
                    </td>
                  </tr>
                )}
                {expiryQuery.isError && (
                  <tr>
                    <td colSpan={6} className="py-3 text-destructive">
                      {errorMessage(
                        expiryQuery.error,
                        "Unable to load expiring batches.",
                      )}
                    </td>
                  </tr>
                )}
                {!expiryQuery.isPending && (expiry?.batches.length ?? 0) === 0 && (
                  <tr>
                    <td colSpan={6} className="py-3 text-muted-foreground">
                      No batches expire in this window.
                    </td>
                  </tr>
                )}
                {expiry?.batches.map((batch) => (
                  <tr
                    key={`${batch.item_id}-${batch.warehouse_id}-${batch.batch_no}`}
                    className="border-b"
                  >
                    <td className="py-2 pr-3">{batch.item_name}</td>
                    <td className="py-2 pr-3 font-mono text-xs">
                      {batch.batch_no}
                    </td>
                    <td className="py-2 pr-3">{batch.warehouse_name}</td>
                    <td className="py-2 pr-3">{formatDate(batch.expiry_date)}</td>
                    <td className="py-2 pr-3 text-right">
                      {batch.quantity} {batch.unit_code}
                    </td>
                    <td
                      className={`py-2 text-right ${
                        batch.is_expired || batch.days_to_expiry <= 30
                          ? "font-medium text-destructive"
                          : ""
                      }`}
                    >
                      {batch.is_expired
                        ? `Expired ${Math.abs(batch.days_to_expiry)} d ago`
                        : `${batch.days_to_expiry} d`}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === "serials" && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-end gap-3">
            <div>
              <label
                htmlFor="serial_search"
                className="block text-sm font-medium"
              >
                Serial number
              </label>
              <input
                id="serial_search"
                type="search"
                value={serialSearch}
                onChange={(e) => setSerialSearch(e.target.value)}
                placeholder="Type part of a serial number"
                className="mt-1 min-h-11 w-64 rounded border border-input bg-background px-3 text-sm"
              />
            </div>
            <div>
              <label
                htmlFor="serial_status"
                className="block text-sm font-medium"
              >
                Status
              </label>
              <select
                id="serial_status"
                value={serialStatus}
                onChange={(e) => setSerialStatus(e.target.value)}
                className="mt-1 min-h-11 rounded border border-input bg-background px-2 text-sm"
              >
                <option value="">Any</option>
                <option value="in_stock">In stock</option>
                <option value="issued">Issued</option>
                <option value="returned">Returned</option>
              </select>
            </div>
          </div>

          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <caption className="sr-only">Serial register</caption>
              <thead>
                <tr className="border-b text-left">
                  <th scope="col" className="py-2 pr-3">
                    Item
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Serial
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Godown
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Status
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    Warranty
                  </th>
                  <th scope="col" className="py-2 text-right">
                    Action
                  </th>
                </tr>
              </thead>
              <tbody>
                {serialsQuery.isPending && (
                  <tr>
                    <td colSpan={6} className="py-3 text-muted-foreground">
                      Loading serials…
                    </td>
                  </tr>
                )}
                {serialsQuery.isError && (
                  <tr>
                    <td colSpan={6} className="py-3 text-destructive">
                      {errorMessage(
                        serialsQuery.error,
                        "Unable to load serials.",
                      )}
                    </td>
                  </tr>
                )}
                {!serialsQuery.isPending && serials.length === 0 && (
                  <tr>
                    <td colSpan={6} className="py-3 text-muted-foreground">
                      No serials match.
                    </td>
                  </tr>
                )}
                {serials.map((serial) => (
                  <tr key={serial.id} className="border-b">
                    <td className="py-2 pr-3">{serial.item_name}</td>
                    <td className="py-2 pr-3 font-mono text-xs">
                      {serial.serial_no}
                    </td>
                    <td className="py-2 pr-3">{serial.warehouse_name}</td>
                    <td className="py-2 pr-3">
                      {serial.status === "in_stock"
                        ? "In stock"
                        : serial.status === "issued"
                          ? "Issued"
                          : "Returned"}
                    </td>
                    <td className="py-2 pr-3">
                      {serial.warranty_start_date && serial.warranty_end_date
                        ? `${formatDate(serial.warranty_start_date)} – ${formatDate(
                            serial.warranty_end_date,
                          )}`
                        : "—"}
                    </td>
                    <td className="py-2 text-right">
                      <Button
                        type="button"
                        variant="ghost"
                        className="min-h-11"
                        onClick={() => openWarranty(serial)}
                      >
                        Warranty
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {warrantyTarget && (
        <div
          role="dialog"
          aria-modal="true"
          aria-labelledby="warranty_title"
          className="rounded-md border border-border p-4"
        >
          <h3 id="warranty_title" className="m-0 text-sm font-medium">
            Warranty for {warrantyTarget.serial_no}
          </h3>
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            <div>
              <label
                htmlFor="warranty_start"
                className="block text-xs font-medium"
              >
                Start date
              </label>
              <input
                id="warranty_start"
                type="date"
                value={warrantyStart}
                onChange={(e) => setWarrantyStart(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div>
              <label
                htmlFor="warranty_end"
                className="block text-xs font-medium"
              >
                End date
              </label>
              <input
                id="warranty_end"
                type="date"
                value={warrantyEnd}
                onChange={(e) => setWarrantyEnd(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div className="sm:col-span-2">
              <label
                htmlFor="warranty_notes"
                className="block text-xs font-medium"
              >
                Notes
              </label>
              <input
                id="warranty_notes"
                type="text"
                value={warrantyNotes}
                onChange={(e) => setWarrantyNotes(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
          </div>
          <div className="mt-3 flex gap-2">
            <Button
              type="button"
              className="min-h-11"
              disabled={setWarranty.isPending}
              onClick={() => void saveWarranty()}
            >
              Save warranty
            </Button>
            <Button
              type="button"
              variant="ghost"
              className="min-h-11"
              onClick={() => setWarrantyTarget(null)}
            >
              Cancel
            </Button>
          </div>
        </div>
      )}
    </section>
  );
}
