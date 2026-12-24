// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { DatePickerInput } from "@/components/ui/date-picker-input";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { Button } from "@/components/ui/button";
import {
  useCashCreditSummary,
  useExportCashCredit,
  useExportMsmeAgeing,
  useExportProfitability,
  useExportTopSlow,
  useMsmeAgeing,
  useMsmeSettings,
  usePaymentModeSummary,
  useProfitabilityReport,
  useSetMsmeSettings,
  useTopSlowSellers,
} from "@/features/reports/api/profitability-api";
import type { ProfitabilityInput } from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate(),
  ).padStart(2, "0")}`;
}

const GROUPS: Array<ProfitabilityInput["group_by"]> = ["bill", "party", "item", "godown"];

export function ProfitabilityMsmeTab({
  financialYearId,
  dateFrom,
  dateTo,
}: {
  financialYearId: string | null;
  dateFrom: string;
  dateTo: string;
}) {
  const { t } = useTranslation();
  const ids = useId();
  const [groupBy, setGroupBy] = useState<ProfitabilityInput["group_by"]>("bill");
  const [asOf, setAsOf] = useState(todayISO);
  const [limitDays, setLimitDays] = useState<string>("");
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const base = {
    financial_year_id: financialYearId,
    date_from: dateFrom || null,
    date_to: dateTo || null,
  };
  const profitInput: ProfitabilityInput = { ...base, group_by: groupBy, limit: null };
  const summaryInput = { ...base };
  const topSlowInput = { ...base, window_days: null, limit: null };

  const msmeSettings = useMsmeSettings();
  const effectiveLimit = limitDays.trim() === "" ? null : Number(limitDays);
  const msmeInput = { as_of_date: asOf, limit_days: effectiveLimit };

  const profit = useProfitabilityReport(profitInput, true);
  const topSlow = useTopSlowSellers(topSlowInput, true);
  const cashCredit = useCashCreditSummary(summaryInput, true);
  const paymentModes = usePaymentModeSummary(summaryInput, true);
  const msme = useMsmeAgeing(msmeInput, Boolean(asOf));
  const setSettings = useSetMsmeSettings();
  const exportProfit = useExportProfitability();
  const exportTopSlow = useExportTopSlow();
  const exportCashCredit = useExportCashCredit();
  const exportMsme = useExportMsmeAgeing();

  async function onSaveLimit() {
    setError(null);
    setStatus(null);
    try {
      const days = effectiveLimit ?? msmeSettings.data?.limit_days ?? 45;
      await setSettings.mutateAsync({ limit_days: days });
      setLimitDays("");
      setStatus(t("reports.profitability.limitSaved"));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.profitability.loadError"));
    }
  }

  async function runExport(run: () => Promise<string>) {
    setError(null);
    setStatus(null);
    try {
      const path = await run();
      setStatus(t("reports.profitability.exportDone", { path }));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.profitability.loadError"));
    }
  }

  return (
    <div className="space-y-6">
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      {status && (
        <p role="status" className="break-all text-xs">
          {status}
        </p>
      )}

      <section aria-label={t("reports.profitability.profitTitle")} className="space-y-2">
        <div className="flex flex-wrap items-end justify-between gap-2">
          <h3 className="m-0 text-sm font-semibold">
            {t("reports.profitability.profitTitle")}
          </h3>
          <div className="flex flex-wrap items-end gap-2">
            <label htmlFor={`${ids}-group`} className="flex flex-col text-xs font-medium">
              {t("reports.profitability.groupBy")}
              <select
                id={`${ids}-group`}
                value={groupBy}
                onChange={(e) => setGroupBy(e.target.value as ProfitabilityInput["group_by"])}
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-2"
              >
                {GROUPS.map((g) => (
                  <option key={g} value={g}>
                    {t(`reports.profitability.groups.${g}`)}
                  </option>
                ))}
              </select>
            </label>
            <Button
              type="button"
              variant="outline"
              onClick={() => void runExport(() => exportProfit.mutateAsync({ input: profitInput, excel: false }))}
            >
              {t("reports.profitability.exportCsv")}
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => void runExport(() => exportProfit.mutateAsync({ input: profitInput, excel: true }))}
            >
              {t("reports.profitability.exportXlsx")}
            </Button>
          </div>
        </div>
        {profit.isPending && <p role="status">{t("reports.profitability.loading")}</p>}
        {profit.isError && (
          <p role="alert" className="text-sm text-destructive">
            {t("reports.profitability.loadError")}
          </p>
        )}
        {profit.data && (
          <>
            <div className="overflow-x-auto rounded border">
              <table data-slot="table" className="w-full text-xs">
                <thead>
                  <tr className="border-b text-left">
                    <th className="p-2">{t("reports.profitability.label")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.revenue")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.cost")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.profit")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.margin")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.coverage")}</th>
                  </tr>
                </thead>
                <tbody>
                  {profit.data.rows.map((row) => (
                    <tr key={row.key} className="border-b">
                      <td className="p-2">
                        {row.label} {row.detail && <span className="text-muted-foreground">— {row.detail}</span>}
                      </td>
                      <td className="p-2 text-right font-mono">{formatINR(row.revenue)}</td>
                      <td className="p-2 text-right font-mono">{formatINR(row.cost)}</td>
                      <td className="p-2 text-right font-mono">{formatINR(row.gross_profit)}</td>
                      <td className="p-2 text-right font-mono">{(row.margin_bps / 100).toFixed(2)}%</td>
                      <td className="p-2 text-right font-mono">
                        {(row.cost_coverage_bps / 100).toFixed(0)}%
                      </td>
                    </tr>
                  ))}
                  <tr className="font-semibold">
                    <td className="p-2">{t("reports.profitability.total")}</td>
                    <td className="p-2 text-right font-mono">{formatINR(profit.data.total_revenue)}</td>
                    <td className="p-2 text-right font-mono">{formatINR(profit.data.total_cost)}</td>
                    <td className="p-2 text-right font-mono">{formatINR(profit.data.total_gross_profit)}</td>
                    <td className="p-2 text-right font-mono">
                      {(profit.data.total_margin_bps / 100).toFixed(2)}%
                    </td>
                    <td className="p-2" />
                  </tr>
                </tbody>
              </table>
            </div>
            <p className="m-0 text-xs">
              {t("reports.profitability.cogsCheck", {
                cost: formatINR(profit.data.total_cost),
                cogs: formatINR(profit.data.cogs_journal_total),
                difference: formatINR(profit.data.cogs_difference),
              })}
            </p>
          </>
        )}
      </section>

      <section aria-label={t("reports.profitability.topSlowTitle")} className="space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="m-0 text-sm font-semibold">{t("reports.profitability.topSlowTitle")}</h3>
          <div className="flex gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => void runExport(() => exportTopSlow.mutateAsync({ input: topSlowInput, excel: false }))}
            >
              {t("reports.profitability.exportCsv")}
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => void runExport(() => exportTopSlow.mutateAsync({ input: topSlowInput, excel: true }))}
            >
              {t("reports.profitability.exportXlsx")}
            </Button>
          </div>
        </div>
        {topSlow.data && (
          <div className="grid gap-3 md:grid-cols-2">
            {[
              { key: "top", rows: topSlow.data.top_sellers },
              { key: "slow", rows: topSlow.data.slow_sellers },
            ].map(({ key, rows }) => (
              <div key={key} className="rounded border">
                <h4 className="m-0 border-b p-2 text-xs font-semibold">
                  {key === "top"
                    ? t("reports.profitability.topSellers")
                    : t("reports.profitability.slowSellers")}
                </h4>
                <table data-slot="table" className="w-full text-xs">
                  <tbody>
                    {rows.length === 0 && (
                      <tr>
                        <td className="p-2">{t("reports.profitability.noRows")}</td>
                      </tr>
                    )}
                    {rows.map((r) => (
                      <tr key={r.item_id} className="border-b">
                        <td className="p-2">{r.item_name}</td>
                        <td className="p-2 text-right font-mono">
                          {key === "top"
                            ? t("reports.profitability.qtyRevenue", {
                                qty: r.quantity,
                                revenue: formatINR(r.revenue),
                              })
                            : t("reports.profitability.stockValue", {
                                qty: r.stock_quantity,
                                value: formatINR(r.stock_value),
                              })}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ))}
          </div>
        )}
      </section>

      <section aria-label={t("reports.profitability.salesMixTitle")} className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="m-0 text-sm font-semibold">{t("reports.profitability.salesMixTitle")}</h3>
          <div className="flex gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => void runExport(() => exportCashCredit.mutateAsync({ input: summaryInput, excel: true }))}
            >
              {t("reports.profitability.exportXlsx")}
            </Button>
          </div>
        </div>
        {cashCredit.data && (
          <div className="overflow-x-auto rounded border">
            <table data-slot="table" className="w-full text-xs">
              <thead>
                <tr className="border-b text-left">
                  <th className="p-2">{t("reports.profitability.basis")}</th>
                  <th className="p-2 text-right">{t("reports.profitability.documents")}</th>
                  <th className="p-2 text-right">{t("reports.profitability.invoiceValue")}</th>
                  <th className="p-2 text-right">{t("reports.profitability.share")}</th>
                </tr>
              </thead>
              <tbody>
                <tr className="border-b">
                  <td className="p-2">{t("reports.profitability.cash")}</td>
                  <td className="p-2 text-right font-mono">{cashCredit.data.cash_count}</td>
                  <td className="p-2 text-right font-mono">{formatINR(cashCredit.data.cash_total)}</td>
                  <td className="p-2 text-right font-mono">
                    {(cashCredit.data.cash_share_bps / 100).toFixed(2)}%
                  </td>
                </tr>
                <tr className="border-b">
                  <td className="p-2">{t("reports.profitability.credit")}</td>
                  <td className="p-2 text-right font-mono">{cashCredit.data.credit_count}</td>
                  <td className="p-2 text-right font-mono">{formatINR(cashCredit.data.credit_total)}</td>
                  <td className="p-2 text-right font-mono">
                    {(cashCredit.data.credit_share_bps / 100).toFixed(2)}%
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        )}
        {paymentModes.data && (
          <div className="overflow-x-auto rounded border">
            <table data-slot="table" className="w-full text-xs">
              <thead>
                <tr className="border-b text-left">
                  <th className="p-2">{t("reports.profitability.mode")}</th>
                  <th className="p-2 text-right">{t("reports.profitability.receipts")}</th>
                  <th className="p-2 text-right">{t("reports.profitability.payments")}</th>
                </tr>
              </thead>
              <tbody>
                {paymentModes.data.rows.map((r) => (
                  <tr key={r.mode} className="border-b">
                    <td className="p-2">{r.mode}</td>
                    <td className="p-2 text-right font-mono">{formatINR(r.receipt_amount)}</td>
                    <td className="p-2 text-right font-mono">{formatINR(r.payment_amount)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section aria-label={t("reports.profitability.msmeTitle")} className="space-y-2">
        <h3 className="m-0 text-sm font-semibold">{t("reports.profitability.msmeTitle")}</h3>
        <p className="m-0 rounded border border-warning p-2 text-xs" role="note">
          {msme.data?.notice ??
            t("reports.profitability.confirmWithCa")}
        </p>
        <div className="flex flex-wrap items-end gap-2">
          <label htmlFor={`${ids}-asof`} className="flex flex-col text-xs font-medium">
            {t("reports.profitability.asOfDate")}
            <DatePickerInput
              id={`${ids}-asof`}
              value={asOf}
              onValueChange={setAsOf}
              className="mt-1 min-h-11"
            />
          </label>
          <label htmlFor={`${ids}-limit`} className="flex flex-col text-xs font-medium">
            {t("reports.profitability.limitDays")}
            <input
              id={`${ids}-limit`}
              type="number"
              min={1}
              max={365}
              value={limitDays}
              placeholder={String(msmeSettings.data?.limit_days ?? 45)}
              onChange={(e) => setLimitDays(e.target.value)}
              className="mt-1 min-h-11 w-24 rounded-md border border-input bg-background px-2"
            />
          </label>
          <Button type="button" variant="outline" onClick={() => void onSaveLimit()}>
            {t("reports.profitability.saveLimit")}
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => void runExport(() => exportMsme.mutateAsync({ input: msmeInput, excel: false }))}
          >
            {t("reports.profitability.exportCsv")}
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => void runExport(() => exportMsme.mutateAsync({ input: msmeInput, excel: true }))}
          >
            {t("reports.profitability.exportXlsx")}
          </Button>
        </div>
        {msme.data && (
          <>
            <p className="m-0 text-xs">
              <span className="rounded border border-warning px-1">
                {t("reports.profitability.confirmWithCaBadge")}
              </span>{" "}
              {t("reports.profitability.msmeTotals", {
                outstanding: formatINR(msme.data.total_outstanding),
                exceeding: formatINR(msme.data.total_exceeding_limit),
                limit: msme.data.limit_days,
              })}
            </p>
            <div className="overflow-x-auto rounded border">
              <table data-slot="table" className="w-full text-xs">
                <thead>
                  <tr className="border-b text-left">
                    <th className="p-2">{t("reports.profitability.vendor")}</th>
                    <th className="p-2">{t("reports.profitability.bill")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.outstanding")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.daysOverdue")}</th>
                    <th className="p-2">{t("reports.profitability.bucket")}</th>
                    <th className="p-2 text-right">{t("reports.profitability.exceeding")}</th>
                  </tr>
                </thead>
                <tbody>
                  {msme.data.rows.map((r) => (
                    <tr key={`${r.vendor_id}-${r.bill_id}`} className="border-b">
                      <td className="p-2">
                        {r.vendor_name} <span className="text-muted-foreground">({r.msme_type})</span>
                      </td>
                      <td className="p-2 font-mono">{r.bill_number}</td>
                      <td className="p-2 text-right font-mono">{formatINR(r.outstanding)}</td>
                      <td className="p-2 text-right font-mono">{r.days_overdue}</td>
                      <td className="p-2">{r.bucket}</td>
                      <td className="p-2 text-right font-mono">{formatINR(r.amount_exceeding_limit)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
      </section>
    </div>
  );
}
