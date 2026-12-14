// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { Link } from "react-router";
import { BackLink } from "@/components/common/PageActions";
import { formatDate, formatINR } from "@/lib/format";
import { useUIStore } from "@/stores/ui-store";
import { usePendingIrnInvoices } from "@/features/sales/api/einvoice-api";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function daysLeftLabel(daysLeft: number | null, deadlineApplies: boolean) {
  if (!deadlineApplies || daysLeft === null) return "No 30-day limit";
  if (daysLeft === 0) return "Last day";
  if (daysLeft < 0) {
    const late = Math.abs(daysLeft);
    return `Late by ${late} ${late === 1 ? "day" : "days"}`;
  }
  return `${daysLeft} ${daysLeft === 1 ? "day" : "days"} left`;
}

export function PendingIrnPage() {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const [asOf, setAsOf] = useState(todayISO);
  const pendingQuery = usePendingIrnInvoices(scope, asOf);

  return (
    <section aria-labelledby="pending-irn-title" className="min-w-0 space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 id="pending-irn-title" className="m-0">
            IRN pending
          </h1>
          <p className="mt-1 max-w-3xl text-sm text-muted-foreground">
            Issued tax invoices, credit notes and debit notes in this financial
            year that have no imported IRP response. This list only appears when
            Settings marks e-invoicing applicable for the business. Billify does
            not determine applicability or contact the portal.
          </p>
        </div>
        <BackLink to="/sales" />
      </div>

      {!scope ? (
        <p className="text-sm text-muted-foreground">
          Choose a business and financial year to view pending IRNs.
        </p>
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <div>
              <label
                htmlFor="pending_irn_as_of"
                className="block text-sm font-medium"
              >
                As of date
              </label>
              <input
                id="pending_irn_as_of"
                type="date"
                value={asOf}
                onChange={(event) => setAsOf(event.target.value)}
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2"
              />
            </div>
          </div>

          <p className="max-w-3xl text-sm text-muted-foreground">
            The 30-day reporting limit is shown only when the business also
            declares annual turnover of ₹10 crore or more. A document dated
            30 days before the as-of date is on its last day; the next day is
            late.
          </p>

          {pendingQuery.isPending ? (
            <p role="status" aria-live="polite">
              Loading pending IRNs…
            </p>
          ) : pendingQuery.isError ? (
            <div className="space-y-2">
              <p role="alert" className="text-sm text-destructive">
                Unable to load pending IRN invoices.
              </p>
              <button
                type="button"
                className="min-h-11"
                onClick={() => {
                  void pendingQuery.refetch();
                }}
              >
                Retry
              </button>
            </div>
          ) : (pendingQuery.data?.length ?? 0) === 0 ? (
            <p role="status" className="rounded-lg border border-border p-4 text-sm">
              No pending IRNs for this date. Every in-scope issued document has
              an imported registration, or e-invoicing is not marked applicable
              in Settings.
            </p>
          ) : (
            <div className="overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <caption className="sr-only">
                  Issued documents without an imported IRN, with days left
                  against the 30-day reporting limit where it applies.
                </caption>
                <thead className="border-b bg-muted">
                  <tr>
                    <th scope="col" className="p-3">
                      Document
                    </th>
                    <th scope="col" className="p-3">
                      Date
                    </th>
                    <th scope="col" className="p-3">
                      Party
                    </th>
                    <th scope="col" className="p-3 text-right">
                      Grand total
                    </th>
                    <th scope="col" className="p-3">
                      Days left
                    </th>
                    <th scope="col" className="p-3">
                      Reportable until
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {(pendingQuery.data ?? []).map((invoice) => {
                    const daysLeft =
                      typeof invoice.days_left === "number"
                        ? invoice.days_left
                        : null;
                    const late = daysLeft !== null && daysLeft < 0;
                    return (
                      <tr key={invoice.id} className="border-b last:border-b-0">
                        <td className="p-3">
                          <Link
                            to={`/sales/${invoice.id}`}
                            className="text-primary underline underline-offset-2"
                          >
                            {invoice.doc_number ?? "Draft document"}
                          </Link>
                        </td>
                        <td className="p-3">{formatDate(invoice.doc_date)}</td>
                        <td className="p-3">{invoice.party_name}</td>
                        <td className="p-3 text-right">
                          {formatINR(invoice.grand_total)}
                        </td>
                        <td
                          className={`p-3 font-medium ${
                            late
                              ? "text-destructive"
                              : daysLeft === 0
                                ? "text-warning"
                                : ""
                          }`}
                        >
                          {daysLeftLabel(daysLeft, invoice.deadline_applies)}
                        </td>
                        <td className="p-3">
                          {invoice.reportable_until
                            ? formatDate(invoice.reportable_until)
                            : "—"}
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
    </section>
  );
}
