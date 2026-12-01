// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatINR } from "@/lib/format";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { useAccountingReconciliation } from "@/features/reports/api/reports-api";

export function ReconciliationTab({ scope }: { scope: QueryScope | null }) {
  const query = useAccountingReconciliation(scope);

  if (query.isPending) {
    return <p role="status">Running accounting reconciliations…</p>;
  }
  if (query.isError) {
    return (
      <div role="alert" className="diagnostic">
        <p>Unable to run accounting reconciliations.</p>
        <button
          type="button"
          onClick={() => {
            void query.refetch();
          }}
        >
          Retry
        </button>
      </div>
    );
  }

  const d = query.data;

  return (
    <div className="space-y-4">
      <div className="diagnostic flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="m-0 text-base font-semibold">
            General Ledger vs. Operational Subledgers
          </h2>
          <p className="m-0 text-xs text-muted-foreground">
            Live cumulative verification across Receivables, Stock Valuation, and
            GST Input/Output control accounts.
          </p>
        </div>
        <span
          className={`rounded-md border px-2.5 py-1 text-xs font-semibold ${
            d.all_reconciled
              ? "border-success text-success"
              : "border-destructive text-destructive"
          }`}
        >
          {d.all_reconciled ? "All 3 Reconciliations Passed" : "Discrepancy"}
        </span>
      </div>

      <div className="grid gap-4 md:grid-cols-3">
        <section
          aria-label="Receivables reconciliation"
          className="diagnostic space-y-2"
        >
          <div className="flex items-center justify-between">
            <h3 className="m-0 text-sm font-semibold">
              1. Accounts Receivable
            </h3>
            <span
              className={`rounded border px-1.5 py-0.5 text-xs ${
                d.receivables.matched
                  ? "border-success text-success"
                  : "border-destructive text-destructive"
              }`}
            >
              {d.receivables.matched ? "Matched" : "Mismatch"}
            </span>
          </div>
          <dl className="m-0 grid grid-cols-2 gap-1 text-xs">
            <dt className="text-muted-foreground">GL 1110 Balance</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.receivables.gl_receivables)}
            </dd>
            <dt className="text-muted-foreground">Party Net Subledger</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.receivables.subledger_receivables)}
            </dd>
            <dt className="text-muted-foreground">Open Invoices Due</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.receivables.open_invoices_outstanding)}
            </dd>
            <dt className="text-muted-foreground">Less Advances</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.receivables.unallocated_customer_advances)}
            </dd>
            <dt className="font-semibold">Difference</dt>
            <dd className="m-0 text-right font-mono font-semibold">
              {formatINR(d.receivables.difference)}
            </dd>
          </dl>
        </section>

        <section
          aria-label="Inventory reconciliation"
          className="diagnostic space-y-2"
        >
          <div className="flex items-center justify-between">
            <h3 className="m-0 text-sm font-semibold">2. Inventory Valuation</h3>
            <span
              className={`rounded border px-1.5 py-0.5 text-xs ${
                d.inventory.matched
                  ? "border-success text-success"
                  : "border-destructive text-destructive"
              }`}
            >
              {d.inventory.matched ? "Matched" : "Mismatch"}
            </span>
          </div>
          <dl className="m-0 grid grid-cols-2 gap-1 text-xs">
            <dt className="text-muted-foreground">GL 1130 Balance</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.inventory.gl_inventory)}
            </dd>
            <dt className="text-muted-foreground">Stock Summary Valuation</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.inventory.stock_valuation)}
            </dd>
            <dt className="text-muted-foreground">Prod. Remainder Rule</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.inventory.production_rounding_remainder)}
            </dd>
            <dt className="text-muted-foreground">GL 5520 Variance</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.inventory.gl_production_variance)}
            </dd>
            <dt className="font-semibold">Difference</dt>
            <dd className="m-0 text-right font-mono font-semibold">
              {formatINR(d.inventory.difference)}
            </dd>
          </dl>
        </section>

        <section aria-label="GST reconciliation" className="diagnostic space-y-2">
          <div className="flex items-center justify-between">
            <h3 className="m-0 text-sm font-semibold">3. GST Tax Accounts</h3>
            <span
              className={`rounded border px-1.5 py-0.5 text-xs ${
                d.gst.matched
                  ? "border-success text-success"
                  : "border-destructive text-destructive"
              }`}
            >
              {d.gst.matched ? "Matched" : "Mismatch"}
            </span>
          </div>
          <dl className="m-0 grid grid-cols-2 gap-1 text-xs">
            <dt className="text-muted-foreground">Output Tax Diff</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.gst.output_difference)}
            </dd>
            <dt className="text-muted-foreground">RCM Output Diff</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.gst.rcm_difference)}
            </dd>
            <dt className="text-muted-foreground">Eligible Input ITC Diff</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.gst.input_difference)}
            </dd>
            <dt className="text-muted-foreground">GL Output CGST/SGST</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.gst.gl_output_cgst)} /{" "}
              {formatINR(d.gst.gl_output_sgst)}
            </dd>
            <dt className="text-muted-foreground">GL Eligible Input IGST</dt>
            <dd className="m-0 text-right font-mono">
              {formatINR(d.gst.gl_input_igst)}
            </dd>
          </dl>
        </section>
      </div>
    </div>
  );
}
