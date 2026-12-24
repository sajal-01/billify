// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useMemo, useState, type ChangeEvent } from "react";
import { useTranslation } from "react-i18next";
import { formatINR } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import type {
  ReceivedInvoiceColumnMapping,
  ReceivedInvoicePreviewResult,
} from "@/types/generated/bindings";
import { Button } from "@/components/ui/button";
import {
  useCommitImsJsonImport,
  useCommitReceivedInvoiceImport,
  useConfirmPossibleMatch,
  useExportGstr2bReport,
  useExportImsDecisions,
  useExportPurchaseRegisterTemplate,
  useGstr2bReport,
  useGstr2bTolerance,
  useImsExportStatus,
  useItcSummary,
  usePreviewImsJsonImport,
  usePreviewReceivedInvoiceImport,
  useSaveReceivedInvoiceMapping,
  useSetGstr2bTolerance,
  useSetImsDecision,
  useSupplierFollowupMessage,
  useSupplierFollowups,
} from "@/features/reports/api/gstr2b-api";

type Bucket = "all" | "matched" | "mismatch" | "only_in_2b" | "only_in_books";

function todayPeriod(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
}

export function Gstr2bImsTab({
  businessGstin,
  financialYearId,
}: {
  businessGstin: string | null;
  financialYearId?: string | null;
}) {
  const { t } = useTranslation();
  const ids = useId();
  const [gstin, setGstin] = useState(businessGstin ?? "");
  const [period, setPeriod] = useState(todayPeriod());
  const [bucket, setBucket] = useState<Bucket>("all");
  const [days, setDays] = useState<string>("");
  const [rupees, setRupees] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [exportMessage, setExportMessage] = useState<string | null>(null);

  const effectiveGstin = gstin.trim().toUpperCase();
  const validScope = effectiveGstin.length === 15 && /^\d{4}-\d{2}$/.test(period);
  const periodInput = { gstin: effectiveGstin, tax_period: period };
  const reconciliationInput = {
    gstin: effectiveGstin,
    tax_period: period,
    date_tolerance_days: days.trim() === "" ? null : Number(days),
    amount_tolerance_paise:
      rupees.trim() === "" ? null : Math.round(Number(rupees) * 100),
  };

  const tolerance = useGstr2bTolerance();
  const exportStatus = useImsExportStatus();
  const report = useGstr2bReport(reconciliationInput, validScope);
  const itc = useItcSummary(periodInput, validScope);
  const followups = useSupplierFollowups(periodInput, validScope);
  const setDecision = useSetImsDecision();
  const followupMessage = useSupplierFollowupMessage();
  const setTolerance = useSetGstr2bTolerance();
  const confirmMatch = useConfirmPossibleMatch();
  const exportReport = useExportGstr2bReport();
  const exportPurchaseRegister = useExportPurchaseRegisterTemplate();
  const exportIms = useExportImsDecisions();

  const rows = useMemo(() => {
    const all = report.data?.rows ?? [];
    return bucket === "all" ? all : all.filter((row) => row.bucket === bucket);
  }, [report.data, bucket]);

  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [decisions, setDecisions] = useState<Record<string, "accept" | "reject" | "pending">>({});

  async function saveDecision(sourceKey: string) {
    setError(null);
    setStatus(null);
    try {
      const statusValue = decisions[sourceKey] ?? "accept";
      await setDecision.mutateAsync({
        gstin: effectiveGstin,
        tax_period: period,
        source_key: sourceKey,
        status: statusValue,
        reason: reasons[sourceKey] ?? null,
      });
      setStatus(t("reports.gstr2b.decisionSaved"));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  async function saveTolerance() {
    setError(null);
    setStatus(null);
    try {
      const dayValue = days.trim() === "" ? 0 : Number(days);
      const paiseValue = rupees.trim() === "" ? 0 : Math.round(Number(rupees) * 100);
      await setTolerance.mutateAsync({
        amount_tolerance_paise: paiseValue,
        date_tolerance_days: dayValue,
      });
      setStatus(t("reports.gstr2b.toleranceSaved"));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  async function shareFollowup(supplierGstin: string, kind: "whatsapp" | "email") {
    setError(null);
    setStatus(null);
    try {
      const result = await followupMessage.mutateAsync({
        gstin: effectiveGstin,
        tax_period: period,
        supplier_gstin: supplierGstin,
        language: "en",
      });
      const url = kind === "whatsapp" ? result.whatsapp_url : result.mailto_url;
      if (!url) {
        setError(t("reports.gstr2b.noContact"));
        return;
      }
      await unwrapCommand(
        commands.openShareUrl(kind, null, null, null, result.message, "user"),
      );
      setStatus(t("reports.gstr2b.shareOpened"));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  async function confirmPossible(
    receivedInvoiceId: string,
    purchaseBillId: string,
    confirmed: boolean,
  ) {
    setError(null);
    setStatus(null);
    try {
      await confirmMatch.mutateAsync({
        gstin: effectiveGstin,
        tax_period: period,
        received_invoice_id: receivedInvoiceId,
        purchase_bill_id: purchaseBillId,
        confirmed,
      });
      setStatus(
        confirmed
          ? t("reports.gstr2b.possibleConfirmed")
          : t("reports.gstr2b.possibleUnconfirmed"),
      );
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  async function onExportReport() {
    setError(null);
    setExportMessage(null);
    try {
      const path = await exportReport.mutateAsync(reconciliationInput);
      setExportMessage(t("reports.gstr2b.exportDone", { path }));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  async function onExportPurchaseRegister() {
    setError(null);
    setExportMessage(null);
    if (!financialYearId) {
      setError(t("reports.gstr2b.needFinancialYear"));
      return;
    }
    try {
      const path = await exportPurchaseRegister.mutateAsync({
        gstin: effectiveGstin,
        financial_year_id: financialYearId,
        tax_period: period,
      });
      setExportMessage(t("reports.gstr2b.exportDone", { path }));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  async function onExportImsDecisions() {
    setError(null);
    setExportMessage(null);
    try {
      const path = await exportIms.mutateAsync({
        gstin: effectiveGstin,
        tax_period: period,
      });
      setExportMessage(t("reports.gstr2b.exportDone", { path }));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.saveFailed"));
    }
  }

  return (
    <div className="space-y-4">
      <p role="note" className="m-0 rounded border p-2 text-xs">
        {t("reports.gstr2b.syntheticNotice")}
      </p>
      <p role="status" className="m-0 rounded border p-2 text-xs">
        {exportStatus.data?.message ?? t("reports.gstr2b.exportStatusLoading")}
      </p>
      {status && (
        <p role="status" className="m-0 text-sm text-success">
          {status}
        </p>
      )}
      {error && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {error}
        </p>
      )}

      <div className="flex flex-wrap items-end gap-2">
        <label htmlFor={`${ids}-gstin`} className="flex flex-col text-xs font-medium">
          {t("reports.gstr2b.gstin")}
          <input
            id={`${ids}-gstin`}
            value={gstin}
            onChange={(e) => setGstin(e.target.value)}
            className="min-h-11 rounded-md border border-input bg-background px-2 font-mono"
          />
        </label>
        <label htmlFor={`${ids}-period`} className="flex flex-col text-xs font-medium">
          {t("reports.gstr2b.period")}
          <input
            id={`${ids}-period`}
            value={period}
            placeholder="YYYY-MM"
            onChange={(e) => setPeriod(e.target.value)}
            className="min-h-11 rounded-md border border-input bg-background px-2 font-mono"
          />
        </label>
        <label htmlFor={`${ids}-days`} className="flex flex-col text-xs font-medium">
          {t("reports.gstr2b.dateTolerance")}
          <input
            id={`${ids}-days`}
            inputMode="numeric"
            value={days}
            placeholder={String(tolerance.data?.date_tolerance_days ?? 0)}
            onChange={(e) => setDays(e.target.value)}
            className="min-h-11 w-24 rounded-md border border-input bg-background px-2"
          />
        </label>
        <label htmlFor={`${ids}-rupees`} className="flex flex-col text-xs font-medium">
          {t("reports.gstr2b.amountTolerance")}
          <input
            id={`${ids}-rupees`}
            inputMode="decimal"
            value={rupees}
            placeholder={String((tolerance.data?.amount_tolerance_paise ?? 0) / 100)}
            onChange={(e) => setRupees(e.target.value)}
            className="min-h-11 w-28 rounded-md border border-input bg-background px-2"
          />
        </label>
        <Button type="button" onClick={() => void saveTolerance()}>
          {t("reports.gstr2b.saveTolerance")}
        </Button>
      </div>

      {validScope && (
        <div className="flex flex-wrap items-center gap-2">
          <Button type="button" onClick={() => void onExportReport()}>
            {t("reports.gstr2b.exportReport")}
          </Button>
          <Button type="button" onClick={() => void onExportPurchaseRegister()}>
            {t("reports.gstr2b.exportPurchaseRegister")}
          </Button>
          <Button type="button" onClick={() => void onExportImsDecisions()}>
            {t("reports.gstr2b.exportImsDecisions")}
          </Button>
        </div>
      )}
      {exportMessage && (
        <p role="status" className="m-0 text-xs font-mono">
          {exportMessage}
        </p>
      )}

      {!validScope ? (
        <p role="status">{t("reports.gstr2b.needScope")}</p>
      ) : (
        <>
          {itc.data && (
            <section aria-label={t("reports.gstr2b.itcSummary")} className="space-y-2">
              <h3 className="m-0 text-sm font-semibold">{t("reports.gstr2b.itcSummary")}</h3>
              <dl className="grid grid-cols-2 gap-2 text-xs md:grid-cols-5">
                <div>
                  <dt>{t("reports.gstr2b.available2b")}</dt>
                  <dd className="font-mono">{formatINR(itc.data.available_2b_itc)}</dd>
                </div>
                <div>
                  <dt>{t("reports.gstr2b.ineligible2b")}</dt>
                  <dd className="font-mono">{formatINR(itc.data.ineligible_2b_itc)}</dd>
                </div>
                <div>
                  <dt>{t("reports.gstr2b.bookEligible")}</dt>
                  <dd className="font-mono">{formatINR(itc.data.book_eligible_itc)}</dd>
                </div>
                <div>
                  <dt>{t("reports.gstr2b.atRisk")}</dt>
                  <dd className="font-mono">{formatINR(itc.data.at_risk_itc ?? "0.00")}</dd>
                </div>
                <div>
                  <dt>{t("reports.gstr2b.imsCounts")}</dt>
                  <dd className="font-mono">
                    {itc.data.ims_accept_count}/{itc.data.ims_reject_count}/
                    {itc.data.ims_pending_count}/{itc.data.ims_undecided_count}
                  </dd>
                </div>
              </dl>
            </section>
          )}

          <div className="flex flex-wrap items-center gap-2">
            <label htmlFor={`${ids}-bucket`} className="text-xs font-medium">
              {t("reports.gstr2b.bucket")}
            </label>
            <select
              id={`${ids}-bucket`}
              value={bucket}
              onChange={(e) => setBucket(e.target.value as Bucket)}
              className="min-h-11 rounded-md border border-input bg-background px-2"
            >
              <option value="all">{t("reports.gstr2b.bucketAll")}</option>
              <option value="matched">{t("reports.gstr2b.bucketMatched")}</option>
              <option value="mismatch">{t("reports.gstr2b.bucketMismatch")}</option>
              <option value="only_in_2b">{t("reports.gstr2b.bucketOnly2b")}</option>
              <option value="only_in_books">{t("reports.gstr2b.bucketOnlyBooks")}</option>
            </select>
          </div>

          <div className="overflow-x-auto rounded-md border">
            <table data-slot="table" className="w-full text-xs">
              <thead>
                <tr className="border-b text-left">
                  <th className="p-2">{t("reports.gstr2b.bucket")}</th>
                  <th className="p-2">{t("reports.gstr2b.supplier")}</th>
                  <th className="p-2">{t("reports.gstr2b.invoice")}</th>
                  <th className="p-2">{t("reports.gstr2b.date")}</th>
                  <th className="p-2 text-right">{t("reports.gstr2b.total2b")}</th>
                  <th className="p-2 text-right">{t("reports.gstr2b.totalBooks")}</th>
                  <th className="p-2">{t("reports.gstr2b.differences")}</th>
                  <th className="p-2">{t("reports.gstr2b.imsDecision")}</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((row, idx) => {
                  const key = row.source_key ?? `row-${idx}`;
                  const is2b = Boolean(row.received_invoice_id);
                  return (
                    <tr key={key} className="border-b align-top">
                      <td className="p-2">{t(`reports.gstr2b.bucket_${row.bucket}`)}</td>
                      <td className="p-2">
                        {row.supplier_name}
                        <div className="font-mono">{row.supplier_gstin}</div>
                      </td>
                      <td className="p-2 font-mono">
                        {row.invoice_number_2b ?? row.invoice_number_books}
                      </td>
                      <td className="p-2 font-mono">
                        {row.invoice_date_2b ?? row.invoice_date_books}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {row.total_2b ? formatINR(row.total_2b) : "—"}
                      </td>
                      <td className="p-2 text-right font-mono">
                        {row.total_books ? formatINR(row.total_books) : "—"}
                      </td>
                      <td className="p-2">
                        {row.differences
                          .map(
                            (d) =>
                              `${d.field}: ${d.in_2b} vs ${d.in_books} (${d.difference})`,
                          )
                          .join("; ")}
                        {row.minor_difference && (
                          <span className="block text-muted-foreground">
                            {t("reports.gstr2b.minorDifference")}:{" "}
                            {(row.minor_differences ?? [])
                              .map(
                                (d) =>
                                  `${d.field}: ${d.in_2b} vs ${d.in_books} (${d.difference})`,
                              )
                              .join("; ")}
                          </span>
                        )}
                      </td>
                      <td className="p-2">
                        {is2b && row.source_key ? (
                          <div className="flex flex-col gap-1">
                            <select
                              aria-label={t("reports.gstr2b.imsDecision")}
                              value={decisions[row.source_key] ?? row.ims_status ?? "accept"}
                              onChange={(e) =>
                                setDecisions((prev) => ({
                                  ...prev,
                                  [row.source_key as string]: e.target.value as
                                    | "accept"
                                    | "reject"
                                    | "pending",
                                }))
                              }
                              className="min-h-9 rounded-md border border-input bg-background px-1"
                            >
                              <option value="accept">{t("reports.gstr2b.accept")}</option>
                              <option value="reject">{t("reports.gstr2b.reject")}</option>
                              <option value="pending">{t("reports.gstr2b.pending")}</option>
                            </select>
                            <input
                              aria-label={t("reports.gstr2b.reason")}
                              placeholder={t("reports.gstr2b.reason")}
                              value={reasons[row.source_key] ?? row.ims_reason ?? ""}
                              onChange={(e) =>
                                setReasons((prev) => ({
                                  ...prev,
                                  [row.source_key as string]: e.target.value,
                                }))
                              }
                              className="min-h-9 rounded-md border border-input bg-background px-1"
                            />
                            <Button
                              type="button"
                              size="sm"
                              onClick={() => void saveDecision(row.source_key as string)}
                            >
                              {t("reports.gstr2b.saveDecision")}
                            </Button>
                          </div>
                        ) : (
                          "—"
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>

          {report.data && report.data.possible_matches.length > 0 && (
            <section
              aria-label={t("reports.gstr2b.possibleMatches")}
              className="space-y-2"
            >
              <h3 className="m-0 text-sm font-semibold">
                {t("reports.gstr2b.possibleMatches")}
              </h3>
              <p className="m-0 text-xs text-muted-foreground">
                {t("reports.gstr2b.possibleMatchesHelp")}
              </p>
              <ul className="space-y-2 text-xs">
                {report.data.possible_matches.map((m) => (
                  <li
                    key={`${m.received_invoice_id}-${m.purchase_bill_id}`}
                    className="rounded border p-2"
                  >
                    <div className="font-medium">
                      {t(`reports.gstr2b.possibleKind_${m.kind}`)}
                    </div>
                    <div className="font-mono">
                      {m.supplier_gstin_2b} ({m.invoice_number_2b}) ↔{" "}
                      {m.supplier_gstin_books} ({m.invoice_number_books})
                    </div>
                    <div>
                      {m.invoice_date_2b} / {m.invoice_date_books} ·{" "}
                      {formatINR(m.total_2b)} / {formatINR(m.total_books)}
                    </div>
                    <div>
                      {m.differences
                        .map((d) => `${d.field}: ${d.in_2b} vs ${d.in_books}`)
                        .join("; ")}
                    </div>
                    <div className="mt-1 flex items-center gap-2">
                      {m.confirmed ? (
                        <>
                          <span>{t("reports.gstr2b.confirmed")}</span>
                          <Button
                            type="button"
                            size="sm"
                            onClick={() =>
                              void confirmPossible(
                                m.received_invoice_id,
                                m.purchase_bill_id,
                                false,
                              )
                            }
                          >
                            {t("reports.gstr2b.undoConfirm")}
                          </Button>
                        </>
                      ) : (
                        <Button
                          type="button"
                          size="sm"
                          onClick={() =>
                            void confirmPossible(
                              m.received_invoice_id,
                              m.purchase_bill_id,
                              true,
                            )
                          }
                        >
                          {t("reports.gstr2b.confirmMatch")}
                        </Button>
                      )}
                    </div>
                  </li>
                ))}
              </ul>
            </section>
          )}

          {report.data && report.data.duplicates.length > 0 && (
            <section aria-label={t("reports.gstr2b.duplicates")} className="space-y-2">
              <h3 className="m-0 text-sm font-semibold">
                {t("reports.gstr2b.duplicates")}
              </h3>
              <p className="m-0 text-xs text-muted-foreground">
                {t("reports.gstr2b.duplicatesHelp")}
              </p>
              <ul className="space-y-1 text-xs">
                {report.data.duplicates.map((d, idx) => (
                  <li key={`${d.source}-${d.reason}-${idx}`}>
                    {d.source === "portal"
                      ? t("reports.gstr2b.duplicatePortal")
                      : t("reports.gstr2b.duplicateBooks")}{" "}
                    · {d.supplier_gstin} · {d.invoice_number} · {d.invoice_date} ·{" "}
                    {formatINR(d.total)} · {t("reports.gstr2b.duplicateCount", { count: d.count })}
                  </li>
                ))}
              </ul>
            </section>
          )}

          {followups.data && followups.data.length > 0 && (
            <section aria-label={t("reports.gstr2b.followups")} className="space-y-2">
              <h3 className="m-0 text-sm font-semibold">{t("reports.gstr2b.followups")}</h3>
              <ul className="space-y-2 text-xs">
                {followups.data.map((f) => (
                  <li key={f.supplier_gstin} className="rounded border p-2">
                    <div className="font-medium">
                      {f.supplier_name} · <span className="font-mono">{f.supplier_gstin}</span>
                    </div>
                    <div>
                      {t("reports.gstr2b.followupCounts", {
                        only2b: f.only_in_2b_count,
                        mismatch: f.mismatch_count,
                        onlyBooks: f.only_in_books_count,
                        tax2b: formatINR(f.itc_2b_total),
                        taxBooks: formatINR(f.itc_book_total),
                      })}
                    </div>
                    <div className="mt-1 flex gap-2">
                      <Button
                        type="button"
                        size="sm"
                        disabled={!f.phone}
                        onClick={() => void shareFollowup(f.supplier_gstin, "whatsapp")}
                      >
                        {t("reports.gstr2b.shareWhatsapp")}
                      </Button>
                      <Button
                        type="button"
                        size="sm"
                        disabled={!f.email}
                        onClick={() => void shareFollowup(f.supplier_gstin, "email")}
                      >
                        {t("reports.gstr2b.shareEmail")}
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </>
      )}

      <ReceivedInvoiceImportPanel gstin={effectiveGstin} period={period} />
      <ImsJsonImportPanel gstin={effectiveGstin} period={period} />
    </div>
  );
}

function ImsJsonImportPanel({ gstin, period }: { gstin: string; period: string }) {
  const { t } = useTranslation();
  const ids = useId();
  const preview = usePreviewImsJsonImport();
  const commit = useCommitImsJsonImport();
  const [bytes, setBytes] = useState<number[] | null>(null);
  const [fileName, setFileName] = useState<string | null>(null);
  const [previewData, setPreviewData] = useState<{
    total_rows: number;
    duplicate_rows: number;
    ignored_sections: string[];
    rows: Array<{ invoice_number: string; supplier_gstin: string; document_type: string; total: string; action: string | null }>;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  async function onFile(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    setError(null);
    setStatus(null);
    setPreviewData(null);
    try {
      const buf = await file.arrayBuffer();
      const data = Array.from(new Uint8Array(buf));
      setBytes(data);
      setFileName(file.name);
      const result = await preview.mutateAsync({
        bytes: data,
        file_name: file.name,
        gstin,
        tax_period: period,
      });
      setPreviewData(result);
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.importFailed"));
    }
  }

  async function onCommit() {
    if (!bytes) return;
    setError(null);
    setStatus(null);
    try {
      const committed = await commit.mutateAsync({
        bytes,
        file_name: fileName,
        gstin,
        tax_period: period,
      });
      setStatus(
        t("reports.gstr2b.imported", {
          imported: committed.imported_count,
          updated: committed.updated_count,
          duplicates: committed.duplicate_count,
        }),
      );
      setBytes(null);
      setPreviewData(null);
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.importFailed"));
    }
  }

  return (
    <section aria-label={t("reports.gstr2b.imsImportTitle")} className="space-y-2 rounded-md border p-3">
      <h3 className="m-0 text-sm font-semibold">{t("reports.gstr2b.imsImportTitle")}</h3>
      <p className="m-0 text-xs">{t("reports.gstr2b.imsImportHelp")}</p>
      <label htmlFor={`${ids}-ims-file`} className="block text-xs font-medium">
        {t("reports.gstr2b.imsImportFile")}
      </label>
      <input
        id={`${ids}-ims-file`}
        type="file"
        accept=".json,application/json"
        onChange={(e) => void onFile(e)}
        className="min-h-11 max-w-full"
      />
      {preview.isPending && <p role="status">{t("reports.gstr2b.previewing")}</p>}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      {status && (
        <p role="status" className="text-sm text-success">
          {status}
        </p>
      )}
      {previewData && (
        <div className="space-y-2 text-xs">
          <p className="m-0">
            {t("reports.gstr2b.imsPreviewSummary", {
              total: previewData.total_rows,
              duplicates: previewData.duplicate_rows,
            })}
          </p>
          {previewData.ignored_sections.length > 0 && (
            <p className="m-0 text-muted-foreground">
              {t("reports.gstr2b.imsIgnoredSections", {
                sections: previewData.ignored_sections.join(", "),
              })}
            </p>
          )}
          <Button
            type="button"
            disabled={!bytes || commit.isPending}
            onClick={() => void onCommit()}
          >
            {t("reports.gstr2b.commitImport")}
          </Button>
        </div>
      )}
    </section>
  );
}

function ReceivedInvoiceImportPanel({
  gstin,
  period,
}: {
  gstin: string;
  period: string;
}) {
  const { t } = useTranslation();
  const ids = useId();
  const preview = usePreviewReceivedInvoiceImport();
  const commit = useCommitReceivedInvoiceImport();
  const saveMapping = useSaveReceivedInvoiceMapping();
  const [bytes, setBytes] = useState<number[] | null>(null);
  const [fileName, setFileName] = useState<string | null>(null);
  const [result, setResult] = useState<ReceivedInvoicePreviewResult | null>(null);
  const [mapping, setMapping] = useState<ReceivedInvoiceColumnMapping | null>(null);
  const [mappingName, setMappingName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const columns: Array<[keyof ReceivedInvoiceColumnMapping, string]> = [
    ["supplier_gstin_col", t("reports.gstr2b.colSupplierGstin")],
    ["invoice_number_col", t("reports.gstr2b.colInvoiceNumber")],
    ["invoice_date_col", t("reports.gstr2b.colInvoiceDate")],
    ["taxable_col", t("reports.gstr2b.colTaxable")],
    ["cgst_col", "CGST"],
    ["sgst_col", "SGST"],
    ["igst_col", "IGST"],
    ["cess_col", "Cess"],
    ["total_col", t("reports.gstr2b.colTotal")],
    ["document_type_col", t("reports.gstr2b.colDocumentType")],
    ["supplier_name_col", t("reports.gstr2b.colSupplierName")],
    ["itc_eligible_col", t("reports.gstr2b.colItcEligible")],
  ];

  async function onFile(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    setError(null);
    setStatus(null);
    setResult(null);
    try {
      const buf = await file.arrayBuffer();
      const data = Array.from(new Uint8Array(buf));
      setBytes(data);
      setFileName(file.name);
      const previewResult = await preview.mutateAsync({
        bytes: data,
        file_name: file.name,
        gstin,
        tax_period: period,
        mapping: null,
      });
      setResult(previewResult);
      setMapping(previewResult.mapping ?? null);
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.importFailed"));
    }
  }

  async function rePreview(next: ReceivedInvoiceColumnMapping) {
    if (!bytes) return;
    setError(null);
    setStatus(null);
    setMapping(next);
    try {
      const previewResult = await preview.mutateAsync({
        bytes,
        file_name: fileName,
        gstin,
        tax_period: period,
        mapping: next,
      });
      setResult(previewResult);
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.importFailed"));
    }
  }

  async function saveCurrentMapping() {
    if (!result || !mapping) return;
    setError(null);
    try {
      await saveMapping.mutateAsync({
        name: mappingName.trim() || fileName || "Mapping",
        header_signature: result.header_signature,
        mapping,
      });
      setStatus(t("reports.gstr2b.mappingSaved"));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.importFailed"));
    }
  }

  async function commitImport() {
    if (!bytes || !mapping) return;
    setError(null);
    setStatus(null);
    try {
      const committed = await commit.mutateAsync({
        bytes,
        file_name: fileName,
        gstin,
        tax_period: period,
        mapping,
      });
      setStatus(
        t("reports.gstr2b.imported", {
          imported: committed.imported_count,
          updated: committed.updated_count,
          duplicates: committed.duplicate_count,
        }),
      );
      setBytes(null);
      setResult(null);
      setMapping(null);
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr2b.importFailed"));
    }
  }

  return (
    <section aria-label={t("reports.gstr2b.importTitle")} className="space-y-2 rounded-md border p-3">
      <h3 className="m-0 text-sm font-semibold">{t("reports.gstr2b.importTitle")}</h3>
      <p className="m-0 text-xs">{t("reports.gstr2b.importHelp")}</p>
      <label htmlFor={`${ids}-file`} className="block text-xs font-medium">
        {t("reports.gstr2b.importFile")}
      </label>
      <input
        id={`${ids}-file`}
        type="file"
        accept=".csv,.xlsx,text/csv"
        onChange={(e) => void onFile(e)}
        className="min-h-11 max-w-full"
      />
      {preview.isPending && <p role="status">{t("reports.gstr2b.previewing")}</p>}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      {status && (
        <p role="status" className="text-sm text-success">
          {status}
        </p>
      )}
      {result && mapping && (
        <div className="space-y-2">
          {result.preset && (
            <p role="note" className="m-0 text-xs">
              {t("reports.gstr2b.presetDetected", { preset: result.preset })}
            </p>
          )}
          <p className="m-0 text-xs">
            {t("reports.gstr2b.previewSummary", {
              total: result.total_rows,
              valid: result.valid_rows,
              duplicates: result.duplicate_rows,
              errors: result.error_rows,
            })}
          </p>
          <div className="grid gap-2 md:grid-cols-3">
            {columns.map(([field, label]) => {
              const current = mapping[field] ?? null;
              return (
                <label key={field} className="flex flex-col text-xs font-medium">
                  {label}
                  <select
                    value={current === null ? "" : String(current)}
                    onChange={(e) => {
                      const raw = e.target.value;
                      const next: ReceivedInvoiceColumnMapping = {
                        ...mapping,
                        [field]: raw === "" ? null : Number(raw),
                      };
                      if (raw !== "" || field === "gstin_col" || field === "tax_period_col") {
                        void rePreview(next);
                      } else {
                        setMapping(next);
                      }
                    }}
                    className="min-h-11 rounded-md border border-input bg-background px-1"
                  >
                    <option value="">{t("reports.gstr2b.colNone")}</option>
                    {result.headers.map((header, idx) => (
                      <option key={`${idx}-${header}`} value={String(idx)}>
                        {idx + 1}. {header}
                      </option>
                    ))}
                  </select>
                </label>
              );
            })}
          </div>
          {result.rows.some((r) => !r.valid) && (
            <ul role="alert" className="list-disc pl-4 text-xs text-destructive">
              {result.rows
                .filter((r) => !r.valid)
                .slice(0, 5)
                .flatMap((r) => r.errors)
                .map((msg, idx) => (
                  <li key={idx}>{msg}</li>
                ))}
            </ul>
          )}
          <div className="flex flex-wrap items-end gap-2">
            <label className="flex flex-col text-xs font-medium">
              {t("reports.gstr2b.mappingName")}
              <input
                value={mappingName}
                onChange={(e) => setMappingName(e.target.value)}
                className="min-h-11 rounded-md border border-input bg-background px-2"
              />
            </label>
            <Button type="button" onClick={() => void saveCurrentMapping()}>
              {t("reports.gstr2b.saveMapping")}
            </Button>
            <Button
              type="button"
              disabled={result.error_rows > 0 || result.valid_rows === 0 || commit.isPending}
              onClick={() => void commitImport()}
            >
              {t("reports.gstr2b.commitImport")}
            </Button>
          </div>
        </div>
      )}
    </section>
  );
}
