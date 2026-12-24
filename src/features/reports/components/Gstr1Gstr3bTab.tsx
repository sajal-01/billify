// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Fragment, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { Button } from "@/components/ui/button";
import {
  useExportGstr1SectionCsvs,
  useExportGstr3bCsv,
  useGstr1ExportStatus,
  useGstr1Preflight,
  useGstr1PreparedSections,
  useGstr3bSummary,
  useGstr3bTables,
  useRequestGstr1Export,
} from "@/features/reports/api/gstr13b-api";
import type { PreflightDocumentDto, DocumentRefDto } from "@/types/generated/bindings";

function todayPeriod(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
}

function Ticket({
  documents,
  emptyLabel,
}: {
  documents: Array<DocumentRefDto | PreflightDocumentDto>;
  emptyLabel: string;
}) {
  if (documents.length === 0) return <p className="m-0 text-xs">{emptyLabel}</p>;
  return (
    <ul className="m-0 list-disc pl-4 text-xs">
      {documents.map((d, index) => (
        <li key={`${d.document_id}-${index}`}>
          <span className="font-mono">{d.doc_number ?? d.doc_type}</span>{" "}
          {d.doc_date} {d.party_name}{" "}
          {"taxable_value" in d && d.taxable_value ? (
            <span className="font-mono">{formatINR(d.taxable_value)}</span>
          ) : null}
          {d.detail ? ` — ${d.detail}` : ""}
        </li>
      ))}
    </ul>
  );
}

export function Gstr1Gstr3bTab({
  businessId,
  financialYearId,
}: {
  businessId: string | null;
  financialYearId: string | null;
}) {
  const { t } = useTranslation();
  const ids = useId();
  const [period, setPeriod] = useState(todayPeriod());
  const [error, setError] = useState<string | null>(null);
  const [csvStatus, setCsvStatus] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<string | null>(null);

  const valid =
    Boolean(businessId) &&
    Boolean(financialYearId) &&
    /^\d{4}-\d{2}$/.test(period);
  const input = {
    business_id: businessId ?? "",
    financial_year_id: financialYearId ?? "",
    period,
  };

  const preflight = useGstr1Preflight(input, valid);
  const exportStatus = useGstr1ExportStatus(input, valid);
  const sections = useGstr1PreparedSections(input, valid);
  const summary = useGstr3bSummary(input, valid);
  const tables = useGstr3bTables(input, valid);
  const requestExport = useRequestGstr1Export();
  const exportGstr1Sections = useExportGstr1SectionCsvs();
  const exportGstr3b = useExportGstr3bCsv();

  async function onRequestExport() {
    setError(null);
    try {
      await requestExport.mutateAsync(input);
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("reports.gstr13b.exportError"));
    }
  }

  async function onExportGstr1Sections() {
    setError(null);
    setCsvStatus(null);
    try {
      const result = await exportGstr1Sections.mutateAsync(input);
      setCsvStatus(
        t("reports.gstr13b.gstr1CsvDone", {
          directory: result.directory,
          count: result.files.length,
        }),
      );
    } catch (err: unknown) {
      setError(
        err instanceof IpcError ? err.message : t("reports.gstr13b.csvExportError"),
      );
    }
  }

  async function onExportGstr3b() {
    setError(null);
    setCsvStatus(null);
    try {
      const path = await exportGstr3b.mutateAsync(input);
      setCsvStatus(t("reports.gstr13b.gstr3bCsvDone", { path }));
    } catch (err: unknown) {
      setError(
        err instanceof IpcError ? err.message : t("reports.gstr13b.csvExportError"),
      );
    }
  }

  return (
    <div className="space-y-4">
      <p role="note" className="m-0 rounded border p-2 text-xs">
        {t("reports.gstr13b.workingNotice")}
      </p>
      <div className="flex flex-wrap items-end gap-2">
        <label htmlFor={`${ids}-period`} className="flex flex-col text-xs font-medium">
          {t("reports.gstr13b.period")}
          <input
            id={`${ids}-period`}
            value={period}
            placeholder="YYYY-MM"
            onChange={(e) => setPeriod(e.target.value)}
            className="min-h-11 rounded-md border border-input bg-background px-2 font-mono"
          />
        </label>
      </div>

      {!valid ? (
        <p role="status">{t("reports.gstr13b.needScope")}</p>
      ) : (
        <>
          {error && (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          )}

          <section aria-label={t("reports.gstr13b.preflight")} className="space-y-2">
            <h3 className="m-0 text-sm font-semibold">{t("reports.gstr13b.preflight")}</h3>
            {preflight.isPending && <p role="status">{t("reports.gstr13b.loading")}</p>}
            {preflight.isError && (
              <p role="alert" className="text-sm text-destructive">
                {t("reports.gstr13b.loadError")}
              </p>
            )}
            {preflight.data && (
              <>
                <p
                  role={preflight.data.blocking_error_count > 0 ? "alert" : "status"}
                  className={
                    preflight.data.blocking_error_count > 0
                      ? "text-sm text-destructive"
                      : "text-sm"
                  }
                >
                  {t("reports.gstr13b.preflightSummary", {
                    errors: preflight.data.blocking_error_count,
                    warnings: preflight.data.warning_count,
                  })}
                </p>
                <ul className="space-y-1">
                  {preflight.data.checks.map((check) => {
                    const key = check.code;
                    const open = expanded === key;
                    return (
                      <li key={key} className="rounded border p-2">
                        <div className="flex flex-wrap items-center gap-2 text-xs">
                          <span
                            className={
                              check.severity === "error"
                                ? "rounded border border-destructive px-1 text-destructive"
                                : "rounded border px-1"
                            }
                          >
                            {check.severity === "error"
                              ? t("reports.gstr13b.blocking")
                              : t("reports.gstr13b.warning")}
                          </span>
                          <span className="font-mono">{check.code}</span>
                          <span>{check.message}</span>
                          <span className="font-mono">{check.count}</span>
                          {check.count > 0 && (
                            <Button
                              type="button"
                              size="sm"
                              variant="outline"
                              onClick={() => setExpanded(open ? null : key)}
                            >
                              {open
                                ? t("reports.gstr13b.hideDocuments")
                                : t("reports.gstr13b.viewDocuments")}
                            </Button>
                          )}
                        </div>
                        {open && (
                          <div className="mt-1">
                            <Ticket
                              documents={check.documents}
                              emptyLabel={t("reports.gstr13b.noDocuments")}
                            />
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </>
            )}
          </section>

          <section aria-label={t("reports.gstr13b.exportTitle")} className="space-y-2 rounded border p-2">
            <h3 className="m-0 text-sm font-semibold">{t("reports.gstr13b.exportTitle")}</h3>
            <p role="status" className="m-0 text-xs">
              {exportStatus.data?.message ?? t("reports.gstr13b.loading")}
            </p>
            <p className="m-0 text-xs">{t("reports.gstr13b.directJsonBlocked")}</p>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                disabled={requestExport.isPending}
                onClick={() => void onRequestExport()}
              >
                {t("reports.gstr13b.requestExport")}
              </Button>
              <Button
                type="button"
                variant="outline"
                disabled={exportGstr1Sections.isPending}
                onClick={() => void onExportGstr1Sections()}
              >
                {t("reports.gstr13b.exportGstr1Csv")}
              </Button>
              <Button
                type="button"
                variant="outline"
                disabled={exportGstr3b.isPending}
                onClick={() => void onExportGstr3b()}
              >
                {t("reports.gstr13b.exportGstr3bCsv")}
              </Button>
            </div>
            {csvStatus && (
              <p role="status" className="m-0 break-all text-xs">
                {csvStatus}
              </p>
            )}
          </section>

          <section aria-label={t("reports.gstr13b.gstr1Sections")} className="space-y-2">
            <h3 className="m-0 text-sm font-semibold">{t("reports.gstr13b.gstr1Sections")}</h3>
            {sections.data && (
              <div className="overflow-x-auto rounded border">
                <table data-slot="table" className="w-full text-xs">
                  <thead>
                    <tr className="border-b text-left">
                      <th className="p-2">{t("reports.gstr13b.section")}</th>
                      <th className="p-2 text-right">{t("reports.gstr13b.documents")}</th>
                      <th className="p-2 text-right">{t("reports.gstr13b.taxable")}</th>
                      <th className="p-2 text-right">CGST</th>
                      <th className="p-2 text-right">SGST</th>
                      <th className="p-2 text-right">IGST</th>
                      <th className="p-2 text-right">Cess</th>
                      <th className="p-2 text-right">{t("reports.gstr13b.total")}</th>
                      <th className="p-2" />
                    </tr>
                  </thead>
                  <tbody>
                    {sections.data.map((section) => (
                      <Fragment key={section.section}>
                        <tr className="border-b">
                          <td className="p-2">{section.label}</td>
                          <td className="p-2 text-right font-mono">{section.document_count}</td>
                          <td className="p-2 text-right font-mono">{formatINR(section.taxable_value)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(section.cgst)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(section.sgst)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(section.igst)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(section.cess)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(section.total)}</td>
                          <td className="p-2">
                            <Button
                              type="button"
                              size="sm"
                              variant="outline"
                              disabled={section.document_count === 0}
                              onClick={() =>
                                setExpanded(
                                  expanded === `s:${section.section}` ? null : `s:${section.section}`,
                                )
                              }
                            >
                              {t("reports.gstr13b.viewDocuments")}
                            </Button>
                          </td>
                        </tr>
                        {expanded === `s:${section.section}` && (
                          <tr className="border-b">
                            <td colSpan={9} className="p-2">
                              <Ticket
                                documents={section.documents}
                                emptyLabel={t("reports.gstr13b.noDocuments")}
                              />
                            </td>
                          </tr>
                        )}
                      </Fragment>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          <section aria-label={t("reports.gstr13b.gstr3b")} className="space-y-2">
            <h3 className="m-0 text-sm font-semibold">{t("reports.gstr13b.gstr3b")}</h3>
            {summary.data && (
              <>
                <p className="m-0 text-xs">
                  {t("reports.gstr13b.itcLine", {
                    books: formatINR(summary.data.books_eligible_itc),
                    twoB: formatINR(summary.data.itc_2b_available),
                  })}{" "}
                  {summary.data.itc_source === "gstr_2b_b12a"
                    ? t("reports.gstr13b.itcFromB12a")
                    : t("reports.gstr13b.itcBooksOnly")}
                </p>
                <div className="overflow-x-auto rounded border">
                  <table data-slot="table" className="w-full text-xs">
                    <thead>
                      <tr className="border-b text-left">
                        <th className="p-2">{t("reports.gstr13b.section")}</th>
                        <th className="p-2">{t("reports.gstr13b.bucket")}</th>
                        <th className="p-2 text-right">{t("reports.gstr13b.taxable")}</th>
                        <th className="p-2 text-right">CGST</th>
                        <th className="p-2 text-right">SGST</th>
                        <th className="p-2 text-right">IGST</th>
                        <th className="p-2 text-right">Cess</th>
                        <th className="p-2" />
                      </tr>
                    </thead>
                    <tbody>
                      {summary.data.buckets.map((bucket) => {
                        const key = `${bucket.section}:${bucket.bucket}`;
                        return (
                          <Fragment key={key}>
                            <tr className="border-b">
                              <td className="p-2 font-mono">{bucket.section}</td>
                              <td className="p-2">{bucket.bucket}</td>
                              <td className="p-2 text-right font-mono">{formatINR(bucket.taxable_value)}</td>
                              <td className="p-2 text-right font-mono">{formatINR(bucket.cgst)}</td>
                              <td className="p-2 text-right font-mono">{formatINR(bucket.sgst)}</td>
                              <td className="p-2 text-right font-mono">{formatINR(bucket.igst)}</td>
                              <td className="p-2 text-right font-mono">{formatINR(bucket.cess)}</td>
                              <td className="p-2">
                                <Button
                                  type="button"
                                  size="sm"
                                  variant="outline"
                                  disabled={bucket.documents.length === 0}
                                  onClick={() => setExpanded(expanded === key ? null : key)}
                                >
                                  {t("reports.gstr13b.viewDocuments")}
                                </Button>
                              </td>
                            </tr>
                            {expanded === key && (
                              <tr className="border-b">
                                <td colSpan={8} className="p-2">
                                  <Ticket
                                    documents={bucket.documents}
                                    emptyLabel={t("reports.gstr13b.noDocuments")}
                                  />
                                </td>
                              </tr>
                            )}
                          </Fragment>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
                <h4 className="m-0 text-xs font-semibold">{t("reports.gstr13b.differences")}</h4>
                <div className="overflow-x-auto rounded border">
                  <table data-slot="table" className="w-full text-xs">
                    <thead>
                      <tr className="border-b text-left">
                        <th className="p-2">{t("reports.gstr13b.differenceLine")}</th>
                        <th className="p-2 text-right">{t("reports.gstr13b.books")}</th>
                        <th className="p-2 text-right">{t("reports.gstr13b.preparedReturn")}</th>
                        <th className="p-2 text-right">{t("reports.gstr13b.difference")}</th>
                        <th className="p-2">{t("reports.gstr13b.note")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {summary.data.differences.map((row, index) => (
                        <tr key={index} className="border-b align-top">
                          <td className="p-2">{row.line}</td>
                          <td className="p-2 text-right font-mono">{formatINR(row.books)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(row.prepared_return)}</td>
                          <td className="p-2 text-right font-mono">{formatINR(row.difference)}</td>
                          <td className="p-2">{row.note}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </>
            )}
          </section>

          <section aria-label={t("reports.gstr13b.gstr3bTables")} className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="m-0 text-sm font-semibold">{t("reports.gstr13b.gstr3bTables")}</h3>
              <Button type="button" variant="outline" size="sm" onClick={() => window.print()}>
                {t("reports.gstr13b.printReport")}
              </Button>
            </div>
            {tables.isError && (
              <p role="alert" className="text-sm text-destructive">
                {t("reports.gstr13b.loadError")}
              </p>
            )}
            {tables.data && (
              <div className="space-y-4">
                <p className="m-0 text-xs">{tables.data.direct_json_message}</p>
                {tables.data.tables.map((table) => (
                  <div key={table.table} className="overflow-x-auto rounded border">
                    <h4 className="m-0 border-b p-2 text-xs font-semibold">{table.title}</h4>
                    <table data-slot="table" className="w-full text-xs">
                      <thead>
                        <tr className="border-b text-left">
                          <th className="p-2">{t("reports.gstr13b.row")}</th>
                          {table.columns.map((column) => (
                            <th key={column} className="p-2 text-right">
                              {column}
                            </th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {table.rows.map((row) => (
                          <tr key={row.row_key} className="border-b align-top">
                            <td className={row.values.length === 0 ? "p-2 font-semibold" : "p-2"}>
                              {row.label}
                            </td>
                            {row.values.length === 0 ? (
                              <td colSpan={table.columns.length} />
                            ) : (
                              row.values.map((value, index) => (
                                <td key={index} className="p-2 text-right font-mono">
                                  {formatINR(value)}
                                </td>
                              ))
                            )}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                ))}
                <ul className="m-0 list-disc pl-4 text-xs">
                  {tables.data.notes.map((note, index) => (
                    <li key={index}>{note}</li>
                  ))}
                </ul>
              </div>
            )}
          </section>
        </>
      )}
    </div>
  );
}
