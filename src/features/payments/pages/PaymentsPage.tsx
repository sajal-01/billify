// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useOutstandingAgeing,
  usePaymentDetail,
  usePaymentsList,
  useReversePayment,
  useUpdateChequeStatus,
  type PaymentsListFilters,
} from "@/features/payments/api/payments-api";
import {
  EditPaymentAllocationsDialog,
  RecordReceiptDialog,
} from "@/features/payments/components/RecordReceiptDialog";
import { paymentModes } from "@/features/payments/schemas/payment-schema";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function PaymentsPage() {
  const { t } = useTranslation();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".payments-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [searchInput, setSearchInput] = useState("");
  const [filters, setFilters] = useState<PaymentsListFilters>({
    paymentType: "all",
    mode: "all",
    status: "all",
    partyId: "",
    unallocatedOnly: false,
    search: "",
    limit: 100,
    offset: 0,
  });

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setFilters((prev) =>
        prev.search === searchInput ? prev : { ...prev, search: searchInput },
      );
    }, 150);
    return () => window.clearTimeout(timer);
  }, [searchInput]);

  const [asOfDate, setAsOfDate] = useState(todayISO);
  const [recordOpen, setRecordOpen] = useState(false);
  const [recordPartyId, setRecordPartyId] = useState<string | undefined>(
    undefined,
  );
  const [recordAmount, setRecordAmount] = useState<string>("");

  const [editAllocPaymentId, setEditAllocPaymentId] = useState<string | null>(
    null,
  );
  const [reverseTarget, setReverseTarget] = useState<{
    id: string;
    docNumber: string;
    mode: string;
  } | null>(null);
  const [reverseDate, setReverseDate] = useState(todayISO);
  const [reverseReason, setReverseReason] = useState("");
  const [markChequeBounced, setMarkChequeBounced] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionStatus, setActionStatus] = useState<string | null>(null);

  const listQuery = usePaymentsList(scope, filters);
  const ageingQuery = useOutstandingAgeing(scope, {
    as_of_date: asOfDate,
    party_id: null,
    financial_year_id: null,
  });
  const editPaymentQuery = usePaymentDetail(
    scope,
    editAllocPaymentId ?? undefined,
  );
  const chequeMutation = useUpdateChequeStatus(scope);
  const reverseMutation = useReversePayment(scope);

  async function handleClearCheque(paymentId: string) {
    setActionError(null);
    setActionStatus(null);
    try {
      await chequeMutation.mutateAsync({
        paymentId,
        chequeStatus: "cleared",
      });
      setActionStatus("Cheque marked cleared.");
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Unable to update cheque status.",
      );
    }
  }

  async function handleReverse() {
    if (!reverseTarget) return;
    setActionError(null);
    setActionStatus(null);
    if (!reverseReason.trim()) {
      setActionError("Reversal reason is required.");
      return;
    }
    try {
      await reverseMutation.mutateAsync({
        paymentId: reverseTarget.id,
        reversalDate: reverseDate,
        reason: reverseReason.trim(),
        markChequeBounced,
      });
      setReverseTarget(null);
      setReverseReason("");
      setMarkChequeBounced(false);
      setActionStatus("Payment reversed via reversing entry.");
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Unable to reverse payment.",
      );
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.payments")}
      className="payments-reveal space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="mb-1">{t("navigation.payments")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            Record receipts &amp; payments, allocate advances, manage cheques,
            and monitor customer ageing.
          </p>
        </div>

        <button
          type="button"
          onClick={() => {
            setRecordPartyId(undefined);
            setRecordAmount("");
            setRecordOpen(true);
          }}
          className="min-h-11 min-w-11 bg-primary text-primary-foreground"
        >
          Record receipt / payment
        </button>
      </div>

      {actionStatus && (
        <p role="status" className="rounded border border-success p-2 text-sm text-success">
          {actionStatus}
        </p>
      )}
      {actionError && (
        <p role="alert" className="rounded border border-destructive p-2 text-sm text-destructive">
          {actionError}
        </p>
      )}

      <Tabs defaultValue="list">
        <TabsList>
          <TabsTrigger value="list">Payments &amp; Receipts</TabsTrigger>
          <TabsTrigger value="ageing">Outstanding &amp; Ageing</TabsTrigger>
        </TabsList>

        <TabsContent value="list" className="space-y-4 pt-3">
          <div className="flex flex-wrap items-end gap-3">
            <div className="min-w-[200px] flex-1">
              <label htmlFor="payments_search" className="block text-xs font-medium">
                Search
              </label>
              <input
                id="payments_search"
                type="search"
                placeholder="Doc no., party, or UTR/ref…"
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label htmlFor="pay_filter_type" className="block text-xs font-medium">
                Type
              </label>
              <select
                id="pay_filter_type"
                value={filters.paymentType}
                onChange={(e) =>
                  setFilters((p) => ({
                    ...p,
                    paymentType: e.target.value as PaymentsListFilters["paymentType"],
                  }))
                }
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="all">All</option>
                <option value="receipt">Receipts</option>
                <option value="payment">Payments</option>
              </select>
            </div>

            <div>
              <label htmlFor="pay_filter_mode" className="block text-xs font-medium">
                Mode
              </label>
              <select
                id="pay_filter_mode"
                value={filters.mode}
                onChange={(e) =>
                  setFilters((p) => ({
                    ...p,
                    mode: e.target.value as PaymentsListFilters["mode"],
                  }))
                }
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="all">All modes</option>
                {paymentModes.map((m) => (
                  <option key={m} value={m}>
                    {m.toUpperCase()}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="pay_filter_status" className="block text-xs font-medium">
                Status
              </label>
              <select
                id="pay_filter_status"
                value={filters.status}
                onChange={(e) =>
                  setFilters((p) => ({
                    ...p,
                    status: e.target.value as PaymentsListFilters["status"],
                  }))
                }
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="all">All</option>
                <option value="posted">Posted</option>
                <option value="reversed">Reversed</option>
              </select>
            </div>

            <label className="flex min-h-11 items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={filters.unallocatedOnly}
                onChange={(e) =>
                  setFilters((p) => ({
                    ...p,
                    unallocatedOnly: e.target.checked,
                  }))
                }
                className="h-5 w-5"
              />
              Unallocated advance only
            </label>
          </div>

          {listQuery.isPending ? (
            <p role="status">Loading payments…</p>
          ) : listQuery.isError ? (
            <div role="alert" className="diagnostic">
              <p>Unable to load payments list.</p>
              <button
                type="button"
                onClick={() => {
                  void listQuery.refetch();
                }}
              >
                Retry
              </button>
            </div>
          ) : listQuery.data.items.length === 0 ? (
            <div className="diagnostic">
              <p className="m-0 text-muted-foreground">
                No payment or receipt entries match the current filters.
              </p>
            </div>
          ) : (
            <div className="overflow-x-auto rounded-lg border border-border">
              <table className="w-full text-left text-sm">
                <thead className="border-b bg-muted">
                  <tr>
                    <th className="p-2">Doc No.</th>
                    <th className="p-2">Date</th>
                    <th className="p-2">Party</th>
                    <th className="p-2">Mode / Ref</th>
                    <th className="p-2 text-right">Amount</th>
                    <th className="p-2 text-right">Unallocated</th>
                    <th className="p-2">Status</th>
                    <th className="p-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {listQuery.data.items.map((item) => (
                    <tr key={item.id} className="border-b">
                      <td className="p-2 font-mono font-medium">
                        {item.doc_number}
                        <div className="text-xs uppercase text-muted-foreground">
                          {item.is_reversal ? `${item.payment_type} reversal` : item.payment_type}
                        </div>
                      </td>
                      <td className="p-2">{formatDate(item.payment_date)}</td>
                      <td className="p-2">
                        <Link
                          to={`/parties/${item.party_id}`}
                          className="text-primary underline"
                        >
                          {item.party_name}
                        </Link>
                      </td>
                      <td className="p-2 text-xs">
                        <span className="font-semibold uppercase">{item.mode}</span>
                        {item.reference && ` · ${item.reference}`}
                        {item.cheque_status && (
                          <div className="text-muted-foreground">
                            Cheque: {item.cheque_status}
                          </div>
                        )}
                      </td>
                      <td
                        className={`p-2 text-right font-semibold ${
                          item.payment_type === "receipt"
                            ? "text-success"
                            : "text-destructive"
                        }`}
                      >
                        {formatINR(item.amount)}
                      </td>
                      <td className="p-2 text-right">
                        {formatINR(item.unallocated_amount)}
                      </td>
                      <td className="p-2">
                        <span
                          className={`rounded border px-2 py-0.5 text-xs uppercase ${
                            item.status === "reversed"
                              ? "border-destructive text-destructive"
                              : "border-success text-success"
                          }`}
                        >
                          {item.status}
                        </span>
                      </td>
                      <td className="p-2 text-right">
                        <div className="flex justify-end gap-1">
                          {item.status === "posted" && !item.is_reversal && (
                              <button
                                type="button"
                                onClick={() => setEditAllocPaymentId(item.id)}
                                className="min-h-11 px-2 text-xs"
                              >
                                Allocate
                              </button>
                            )}
                          {item.status === "posted" &&
                            !item.is_reversal &&
                            item.cheque_status === "pending" && (
                              <button
                                type="button"
                                disabled={chequeMutation.isPending}
                                onClick={() => {
                                  void handleClearCheque(item.id);
                                }}
                                className="min-h-11 px-2 text-xs"
                              >
                                Clear cheque
                              </button>
                            )}
                          {item.status === "posted" && !item.is_reversal && (
                            <button
                              type="button"
                              onClick={() => {
                                setReverseTarget({
                                  id: item.id,
                                  docNumber: item.doc_number,
                                  mode: item.mode,
                                });
                                setMarkChequeBounced(item.mode === "cheque");
                              }}
                              className="min-h-11 px-2 text-xs text-destructive"
                            >
                              Reverse
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </TabsContent>

        <TabsContent value="ageing" className="space-y-4 pt-3">
          <div className="flex flex-wrap items-end justify-between gap-3">
            <div>
              <label htmlFor="ageing_as_of" className="block text-xs font-medium">
                As-of date
              </label>
              <input
                id="ageing_as_of"
                type="date"
                value={asOfDate}
                onChange={(e) => setAsOfDate(e.target.value)}
                className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>
          </div>

          {ageingQuery.isPending ? (
            <p role="status">Calculating outstanding &amp; ageing…</p>
          ) : ageingQuery.isError || !ageingQuery.data ? (
            <div role="alert" className="diagnostic">
              <p className="m-0">Unable to load outstanding ageing report.</p>
            </div>
          ) : (
            <>
              <div className="grid gap-3 sm:grid-cols-3 lg:grid-cols-6">
                <div className="diagnostic m-0">
                  <div className="text-xs text-muted-foreground">Not due</div>
                  <div className="mt-1 font-semibold">
                    {formatINR(ageingQuery.data.not_due)}
                  </div>
                </div>
                <div className="diagnostic m-0">
                  <div className="text-xs text-muted-foreground">0–30 days</div>
                  <div className="mt-1 font-semibold">
                    {formatINR(ageingQuery.data.days_0_30)}
                  </div>
                </div>
                <div className="diagnostic m-0">
                  <div className="text-xs text-muted-foreground">31–60 days</div>
                  <div className="mt-1 font-semibold">
                    {formatINR(ageingQuery.data.days_31_60)}
                  </div>
                </div>
                <div className="diagnostic m-0">
                  <div className="text-xs text-muted-foreground">61–90 days</div>
                  <div className="mt-1 font-semibold">
                    {formatINR(ageingQuery.data.days_61_90)}
                  </div>
                </div>
                <div className="diagnostic m-0">
                  <div className="text-xs text-muted-foreground">90+ days</div>
                  <div className="mt-1 font-semibold text-destructive">
                    {formatINR(ageingQuery.data.days_90_plus)}
                  </div>
                </div>
                <div className="diagnostic m-0">
                  <div className="text-xs text-muted-foreground">Net outstanding</div>
                  <div
                    className={`mt-1 font-bold ${
                      ageingQuery.data.total_net_outstanding.startsWith("-")
                        ? "text-success"
                        : ageingQuery.data.total_net_outstanding !== "0.00"
                          ? "text-destructive"
                          : ""
                    }`}
                  >
                    {formatINR(ageingQuery.data.total_net_outstanding)}
                  </div>
                </div>
              </div>

              <div className="overflow-x-auto rounded-lg border border-border">
                <table className="w-full text-left text-sm">
                  <thead className="border-b bg-muted">
                    <tr>
                      <th className="p-2">Party</th>
                      <th className="p-2 text-right">Not due</th>
                      <th className="p-2 text-right">0–30</th>
                      <th className="p-2 text-right">31–60</th>
                      <th className="p-2 text-right">61–90</th>
                      <th className="p-2 text-right">90+</th>
                      <th className="p-2 text-right">Advance</th>
                      <th className="p-2 text-right">Net Due</th>
                      <th className="p-2 text-right">Actions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {ageingQuery.data.parties.map((p) => (
                      <tr key={p.party_id} className="border-b">
                        <td className="p-2 font-medium">
                          <Link
                            to={`/parties/${p.party_id}`}
                            className="text-primary underline"
                          >
                            {p.party_name}
                          </Link>
                        </td>
                        <td className="p-2 text-right">{formatINR(p.not_due)}</td>
                        <td className="p-2 text-right">{formatINR(p.days_0_30)}</td>
                        <td className="p-2 text-right">{formatINR(p.days_31_60)}</td>
                        <td className="p-2 text-right">{formatINR(p.days_61_90)}</td>
                        <td className="p-2 text-right text-destructive">
                          {formatINR(p.days_90_plus)}
                        </td>
                        <td
                          className={`p-2 text-right ${
                            p.unallocated_advance !== "0.00"
                              ? "font-medium text-success"
                              : ""
                          }`}
                        >
                          {formatINR(p.unallocated_advance)}
                        </td>
                        <td
                          className={`p-2 text-right font-semibold ${
                            p.net_outstanding.startsWith("-")
                              ? "text-success"
                              : p.net_outstanding !== "0.00"
                                ? "text-destructive"
                                : ""
                          }`}
                        >
                          {formatINR(p.net_outstanding)}
                        </td>
                        <td className="p-2 text-right">
                          <button
                            type="button"
                            onClick={() => {
                              setRecordPartyId(p.party_id);
                              setRecordAmount(p.total_invoiced_outstanding);
                              setRecordOpen(true);
                            }}
                            className="min-h-11 px-2 text-xs"
                          >
                            Collect
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </TabsContent>
      </Tabs>

      <RecordReceiptDialog
        open={recordOpen}
        onOpenChange={setRecordOpen}
        scope={scope}
        defaultPartyId={recordPartyId}
        defaultAmount={recordAmount}
      />

      <EditPaymentAllocationsDialog
        open={Boolean(editAllocPaymentId)}
        onOpenChange={(o) => {
          if (!o) setEditAllocPaymentId(null);
        }}
        scope={scope}
        payment={editPaymentQuery.data ?? null}
      />

      <Dialog
        open={Boolean(reverseTarget)}
        onOpenChange={(o) => {
          if (!o) setReverseTarget(null);
        }}
      >
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              Reverse Payment ({reverseTarget?.docNumber ?? ""})
            </DialogTitle>
            <DialogDescription>
              Reversal posts an immutable reversing entry and restores invoice
              outstanding balances.
            </DialogDescription>
          </DialogHeader>

          <div className="space-y-3">
            <div>
              <label htmlFor="rev_date" className="block text-sm font-medium">
                Reversal date *
              </label>
              <input
                id="rev_date"
                type="date"
                value={reverseDate}
                onChange={(e) => setReverseDate(e.target.value)}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
            </div>

            <div>
              <label htmlFor="rev_reason" className="block text-sm font-medium">
                Reversal reason *
              </label>
              <textarea
                id="rev_reason"
                rows={3}
                value={reverseReason}
                onChange={(e) => setReverseReason(e.target.value)}
                className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              />
            </div>

            {reverseTarget?.mode === "cheque" && (
              <label className="flex min-h-11 items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={markChequeBounced}
                  onChange={(e) => setMarkChequeBounced(e.target.checked)}
                  className="h-5 w-5"
                />
                Mark cheque status as Bounced
              </label>
            )}

            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setReverseTarget(null)}
                className="min-h-11"
              >
                Keep posted
              </button>
              <button
                type="button"
                disabled={reverseMutation.isPending}
                onClick={() => {
                  void handleReverse();
                }}
                className="min-h-11 bg-destructive text-destructive-foreground"
              >
                {reverseMutation.isPending ? "Reversing…" : "Confirm reverse"}
              </button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}
