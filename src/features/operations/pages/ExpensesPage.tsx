// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { Button } from "@/components/ui/button";
import { PageHeader } from "@/components/common/PageHeader";
import { useAccountsList } from "@/features/reports/api/reports-api";
import {
  useCancelExpenseVoucher,
  useCostCentres,
  useCostCentreSummary,
  useCreateCostCentre,
  useCreateExpenseVoucher,
  useCreateRecurringInvoice,
  useCreateSalesman,
  useExpenseVouchers,
  useGenerateDueRecurringInvoices,
  usePendingSalesOrders,
  usePostExpenseVoucher,
  usePreviewExpenseVoucher,
  useRecurringInvoices,
  useSalesmanCommissionReport,
  useSalesmen,
  useSetRecurringInvoiceActive,
} from "@/features/operations/api/operations-api";
import type { ExpenseVoucherInput } from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function monthStart(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-01`;
}

export function ExpensesPage() {
  const { t } = useTranslation();
  const ids = useId();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const accounts = useAccountsList(scope, true);
  const assetAccounts = (accounts.data ?? []).filter(
    (a) => a.account_type === "asset" && a.is_active,
  );
  const expenseAccounts = (accounts.data ?? []).filter(
    (a) => a.account_type === "expense" && a.is_active,
  );
  const costCentres = useCostCentres(true);
  const vouchers = useExpenseVouchers({
    financial_year_id: financialYearId ?? null,
    status: null,
    category: null,
    cost_centre_id: null,
    date_from: null,
    date_to: null,
  });
  const preview = usePreviewExpenseVoucher();
  const create = useCreateExpenseVoucher();
  const post = usePostExpenseVoucher();
  const cancel = useCancelExpenseVoucher();

  const [voucherDate, setVoucherDate] = useState(todayISO());
  const [category, setCategory] = useState("");
  const [costCentreId, setCostCentreId] = useState("");
  const [paymentAccountId, setPaymentAccountId] = useState("");
  const [expenseAccountId, setExpenseAccountId] = useState("");
  const [taxable, setTaxable] = useState("");
  const [taxRateId, setTaxRateId] = useState("");
  const [itc, setItc] = useState("eligible");
  const [itcReason, setItcReason] = useState("");
  const [taxRegime, setTaxRegime] = useState("intra_state_sgst");
  const [notes, setNotes] = useState("");
  const [attachmentName, setAttachmentName] = useState<string | null>(null);
  const [attachmentDataUrl, setAttachmentDataUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [cancelReason, setCancelReason] = useState("");

  const effectivePayment = assetAccounts.some((a) => a.id === paymentAccountId)
    ? paymentAccountId
    : assetAccounts[0]?.id ?? "";
  const effectiveExpense = expenseAccounts.some((a) => a.id === expenseAccountId)
    ? expenseAccountId
    : expenseAccounts[0]?.id ?? "";

  function buildInput(): ExpenseVoucherInput {
    return {
      voucher_date: voucherDate,
      financial_year_id: financialYearId ?? "",
      category,
      cost_centre_id: costCentreId || null,
      payment_account_id: effectivePayment,
      expense_account_id: effectiveExpense,
      vendor_name: null,
      vendor_gstin: null,
      taxable_value: taxable,
      tax_rate_id: taxRateId || null,
      itc_eligibility: itc,
      itc_reason: itcReason || null,
      tax_regime: taxRegime,
      notes: notes || null,
      attachment_name: attachmentName,
      attachment_data_url: attachmentDataUrl,
    };
  }

  async function onPreview() {
    setError(null);
    try {
      await preview.mutateAsync(buildInput());
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  async function onCreate() {
    setError(null);
    setStatus(null);
    try {
      await create.mutateAsync(buildInput());
      setStatus(t("operations.expenseSaved"));
      setCategory("");
      setTaxable("");
      setNotes("");
      setItcReason("");
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  async function onPost(id: string) {
    setError(null);
    try {
      await post.mutateAsync(id);
      setStatus(t("operations.expensePosted"));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  async function onCancel(id: string) {
    setError(null);
    if (!cancelReason.trim()) {
      setError(t("operations.cancelReasonRequired"));
      return;
    }
    try {
      await cancel.mutateAsync({ id, reason: cancelReason });
      setStatus(t("operations.expenseCancelled"));
      setCancelReason("");
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  async function onFile(file: File | undefined) {
    if (!file) return;
    setError(null);
    if (file.size > 700 * 1024) {
      setError(t("operations.attachmentTooLarge"));
      return;
    }
    const allowed = ["image/png", "image/jpeg", "application/pdf"];
    if (!allowed.includes(file.type)) {
      setError(t("operations.attachmentType"));
      return;
    }
    const reader = new FileReader();
    const dataUrl = await new Promise<string>((resolve, reject) => {
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = () => reject(new Error("read failed"));
      reader.readAsDataURL(file);
    });
    setAttachmentName(file.name);
    setAttachmentDataUrl(dataUrl);
  }

  return (
    <section aria-label={t("operations.expensesTitle")} className="space-y-4">
      <PageHeader title={t("operations.expensesTitle")} description={t("operations.expensesSubtitle")} />
      {status && (
        <p role="status" className="text-sm text-success">
          {status}
        </p>
      )}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      <div className="grid gap-3 rounded border p-3 sm:grid-cols-2 lg:grid-cols-3">
        <label htmlFor={`${ids}-date`} className="flex flex-col text-xs font-medium">
          {t("operations.expenseDate")}
          <input
            id={`${ids}-date`}
            type="date"
            value={voucherDate}
            onChange={(e) => setVoucherDate(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <label htmlFor={`${ids}-cat`} className="flex flex-col text-xs font-medium">
          {t("operations.expenseCategory")}
          <input
            id={`${ids}-cat`}
            value={category}
            onChange={(e) => setCategory(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <label htmlFor={`${ids}-cc`} className="flex flex-col text-xs font-medium">
          {t("operations.costCentre")}
          <select
            id={`${ids}-cc`}
            value={costCentreId}
            onChange={(e) => setCostCentreId(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            <option value="">{t("operations.none")}</option>
            {(Array.isArray(costCentres.data) ? costCentres.data : []).map((cc) => (
              <option key={cc.id} value={cc.id}>
                {cc.name}
              </option>
            ))}
          </select>
        </label>
        <label htmlFor={`${ids}-pay`} className="flex flex-col text-xs font-medium">
          {t("operations.paymentAccount")}
          <select
            id={`${ids}-pay`}
            value={effectivePayment}
            onChange={(e) => setPaymentAccountId(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            {assetAccounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.code} {a.name}
              </option>
            ))}
          </select>
        </label>
        <label htmlFor={`${ids}-exp`} className="flex flex-col text-xs font-medium">
          {t("operations.expenseAccount")}
          <select
            id={`${ids}-exp`}
            value={effectiveExpense}
            onChange={(e) => setExpenseAccountId(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            {expenseAccounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.code} {a.name}
              </option>
            ))}
          </select>
        </label>
        <label htmlFor={`${ids}-taxable`} className="flex flex-col text-xs font-medium">
          {t("operations.taxableValue")}
          <input
            id={`${ids}-taxable`}
            inputMode="decimal"
            value={taxable}
            onChange={(e) => setTaxable(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2 font-mono"
          />
        </label>
        <label htmlFor={`${ids}-rate`} className="flex flex-col text-xs font-medium">
          {t("operations.gstRate")}
          <select
            id={`${ids}-rate`}
            value={taxRateId}
            onChange={(e) => setTaxRateId(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            <option value="">{t("operations.noGst")}</option>
            <option value="tr-5">5%</option>
            <option value="tr-12">12%</option>
            <option value="tr-18">18%</option>
            <option value="tr-28">28%</option>
          </select>
        </label>
        <label htmlFor={`${ids}-regime`} className="flex flex-col text-xs font-medium">
          {t("operations.taxRegime")}
          <select
            id={`${ids}-regime`}
            value={taxRegime}
            onChange={(e) => setTaxRegime(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            <option value="intra_state_sgst">{t("operations.intraState")}</option>
            <option value="inter_state_igst">{t("operations.interState")}</option>
          </select>
        </label>
        <label htmlFor={`${ids}-itc`} className="flex flex-col text-xs font-medium">
          {t("operations.itcEligibility")}
          <select
            id={`${ids}-itc`}
            value={itc}
            onChange={(e) => setItc(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            <option value="eligible">{t("operations.itcEligible")}</option>
            <option value="ineligible">{t("operations.itcIneligible")}</option>
            <option value="blocked_17_5">{t("operations.itcBlocked")}</option>
          </select>
        </label>
        {itc !== "eligible" && (
          <label htmlFor={`${ids}-reason`} className="flex flex-col text-xs font-medium">
            {t("operations.itcReason")}
            <input
              id={`${ids}-reason`}
              value={itcReason}
              onChange={(e) => setItcReason(e.target.value)}
              className="min-h-11 rounded border border-input bg-background px-2"
            />
          </label>
        )}
        <label htmlFor={`${ids}-notes`} className="flex flex-col text-xs font-medium">
          {t("operations.notes")}
          <input
            id={`${ids}-notes`}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <label htmlFor={`${ids}-att`} className="flex flex-col text-xs font-medium">
          {t("operations.attachment")}
          <input
            id={`${ids}-att`}
            type="file"
            accept="image/png,image/jpeg,application/pdf"
            onChange={(e) => void onFile(e.target.files?.[0])}
            className="min-h-11 max-w-full"
          />
          {attachmentName && <span className="text-xs">{attachmentName}</span>}
        </label>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Button type="button" variant="outline" onClick={() => void onPreview()}>
          {t("operations.preview")}
        </Button>
        <Button type="button" onClick={() => void onCreate()}>
          {t("operations.saveDraft")}
        </Button>
        {preview.data && (
          <span role="status" className="text-xs">
            {t("operations.previewLine", {
              total: formatINR(preview.data.total),
              itc: formatINR(preview.data.itc_eligible_tax),
              expense: formatINR(preview.data.expense_charge),
            })}
          </span>
        )}
      </div>
      <p className="m-0 text-xs text-muted-foreground">{t("operations.draftHint")}</p>

      <div className="overflow-x-auto rounded border">
        <table className="w-full text-xs">
          <thead>
            <tr className="border-b text-left">
              <th className="p-2">{t("operations.voucher")}</th>
              <th className="p-2">{t("operations.expenseDate")}</th>
              <th className="p-2">{t("operations.expenseCategory")}</th>
              <th className="p-2">{t("operations.costCentre")}</th>
              <th className="p-2 text-right">{t("operations.total")}</th>
              <th className="p-2">{t("operations.itcEligibility")}</th>
              <th className="p-2">{t("operations.status")}</th>
              <th className="p-2">{t("operations.actions")}</th>
            </tr>
          </thead>
          <tbody>
            {(Array.isArray(vouchers.data) ? vouchers.data : []).map((v) => (
              <tr key={v.id} className="border-b">
                <td className="p-2 font-mono">{v.doc_number ?? "—"}</td>
                <td className="p-2 font-mono">{v.voucher_date}</td>
                <td className="p-2">{v.category}</td>
                <td className="p-2">{v.cost_centre_name ?? "—"}</td>
                <td className="p-2 text-right font-mono">{formatINR(v.total)}</td>
                <td className="p-2">{v.itc_eligibility}</td>
                <td className="p-2">{v.status}</td>
                <td className="p-2">
                  {v.status === "draft" && (
                    <Button type="button" size="sm" onClick={() => void onPost(v.id)}>
                      {t("operations.post")}
                    </Button>
                  )}
                  {v.status === "posted" && (
                    <div className="flex flex-col gap-1">
                      <input
                        aria-label={t("operations.cancelReason")}
                        placeholder={t("operations.cancelReason")}
                        value={cancelReason}
                        onChange={(e) => setCancelReason(e.target.value)}
                        className="min-h-9 rounded border border-input bg-background px-1"
                      />
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => void onCancel(v.id)}
                      >
                        {t("operations.cancel")}
                      </Button>
                    </div>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <CostCentreSummaryPanel />
    </section>
  );
}

function CostCentreSummaryPanel() {
  const { t } = useTranslation();
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const [from, setFrom] = useState(monthStart());
  const [to, setTo] = useState(todayISO());
  const summary = useCostCentreSummary({
    financial_year_id: financialYearId ?? null,
    date_from: from,
    date_to: to,
  });
  const createCostCentre = useCreateCostCentre();
  const [name, setName] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);

  async function add() {
    setError(null);
    try {
      await createCostCentre.mutateAsync({
        name,
        code: code || null,
        project_id: null,
      });
      setName("");
      setCode("");
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  return (
    <section aria-label={t("operations.costCentreSummary")} className="space-y-2">
      <h2 className="m-0 text-sm font-semibold">{t("operations.costCentreSummary")}</h2>
      <div className="flex flex-wrap items-end gap-2">
        <label className="flex flex-col text-xs font-medium">
          {t("operations.from")}
          <input
            type="date"
            value={from}
            onChange={(e) => setFrom(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <label className="flex flex-col text-xs font-medium">
          {t("operations.to")}
          <input
            type="date"
            value={to}
            onChange={(e) => setTo(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
      </div>
      <div className="overflow-x-auto rounded border">
        <table className="w-full text-xs">
          <thead>
            <tr className="border-b text-left">
              <th className="p-2">{t("operations.costCentre")}</th>
              <th className="p-2 text-right">{t("operations.salesTaxable")}</th>
              <th className="p-2 text-right">{t("operations.purchasesTaxable")}</th>
              <th className="p-2 text-right">{t("operations.expenses")}</th>
            </tr>
          </thead>
          <tbody>
            {(Array.isArray(summary.data) ? summary.data : []).map((row) => (
              <tr key={row.cost_centre_id ?? "none"} className="border-b">
                <td className="p-2">{row.cost_centre_name}</td>
                <td className="p-2 text-right font-mono">{formatINR(row.sales_taxable)}</td>
                <td className="p-2 text-right font-mono">{formatINR(row.purchases_taxable)}</td>
                <td className="p-2 text-right font-mono">{formatINR(row.expenses)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="flex flex-wrap items-end gap-2">
        <label className="flex flex-col text-xs font-medium">
          {t("operations.newCostCentre")}
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <label className="flex flex-col text-xs font-medium">
          {t("operations.code")}
          <input
            value={code}
            onChange={(e) => setCode(e.target.value)}
            className="min-h-11 w-28 rounded border border-input bg-background px-2"
          />
        </label>
        <Button type="button" onClick={() => void add()}>
          {t("operations.addCostCentre")}
        </Button>
      </div>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </section>
  );
}

export function OperationsReportsPanel() {
  const { t } = useTranslation();
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const [from, setFrom] = useState(monthStart());
  const [to, setTo] = useState(todayISO());
  const pending = usePendingSalesOrders({
    financial_year_id: financialYearId ?? null,
    party_id: null,
  });
  const salesmen = useSalesmen(false);
  const commission = useSalesmanCommissionReport({
    financial_year_id: financialYearId ?? null,
    date_from: from,
    date_to: to,
    salesman_id: null,
  });
  const createSalesman = useCreateSalesman();
  const [name, setName] = useState("");
  const [rate, setRate] = useState("");
  const [error, setError] = useState<string | null>(null);

  async function addSalesman() {
    setError(null);
    try {
      await createSalesman.mutateAsync({
        name,
        phone: null,
        email: null,
        commission_rate_bps: Math.round(Number(rate || "0") * 100),
      });
      setName("");
      setRate("");
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  return (
    <div className="space-y-4">
      <section aria-label={t("operations.pendingOrders")} className="space-y-2">
        <h2 className="m-0 text-sm font-semibold">{t("operations.pendingOrders")}</h2>
        <div className="overflow-x-auto rounded border">
          <table className="w-full text-xs">
            <thead>
              <tr className="border-b text-left">
                <th className="p-2">{t("operations.order")}</th>
                <th className="p-2">{t("operations.date")}</th>
                <th className="p-2">{t("operations.party")}</th>
                <th className="p-2">{t("operations.item")}</th>
                <th className="p-2 text-right">{t("operations.ordered")}</th>
                <th className="p-2 text-right">{t("operations.fulfilled")}</th>
                <th className="p-2 text-right">{t("operations.pending")}</th>
                <th className="p-2">{t("operations.status")}</th>
              </tr>
            </thead>
            <tbody>
              {(Array.isArray(pending.data) ? pending.data : []).flatMap((order) =>
                order.lines.length === 0
                  ? [
                      <tr key={order.id} className="border-b">
                        <td className="p-2 font-mono">{order.doc_number}</td>
                        <td className="p-2 font-mono">{order.doc_date}</td>
                        <td className="p-2">{order.party_name}</td>
                        <td className="p-2" colSpan={5}>
                          —
                        </td>
                      </tr>,
                    ]
                  : order.lines.map((line) => (
                      <tr key={`${order.id}-${line.line_no}`} className="border-b">
                        <td className="p-2 font-mono">{order.doc_number}</td>
                        <td className="p-2 font-mono">{order.doc_date}</td>
                        <td className="p-2">{order.party_name}</td>
                        <td className="p-2">{line.item_name}</td>
                        <td className="p-2 text-right font-mono">{line.ordered_qty}</td>
                        <td className="p-2 text-right font-mono">{line.fulfilled_qty}</td>
                        <td className="p-2 text-right font-mono">{line.pending_qty}</td>
                        <td className="p-2">{order.workflow_status}</td>
                      </tr>
                    )),
              )}
            </tbody>
          </table>
        </div>
        <p className="m-0 text-xs text-muted-foreground">{t("operations.ordersExcluded")}</p>
      </section>

      <section aria-label={t("operations.commissionReport")} className="space-y-2">
        <h2 className="m-0 text-sm font-semibold">{t("operations.commissionReport")}</h2>
        <div className="flex flex-wrap items-end gap-2">
          <label className="flex flex-col text-xs font-medium">
            {t("operations.from")}
            <input
              type="date"
              value={from}
              onChange={(e) => setFrom(e.target.value)}
              className="min-h-11 rounded border border-input bg-background px-2"
            />
          </label>
          <label className="flex flex-col text-xs font-medium">
            {t("operations.to")}
            <input
              type="date"
              value={to}
              onChange={(e) => setTo(e.target.value)}
              className="min-h-11 rounded border border-input bg-background px-2"
            />
          </label>
        </div>
        <div className="overflow-x-auto rounded border">
          <table className="w-full text-xs">
            <thead>
              <tr className="border-b text-left">
                <th className="p-2">{t("operations.salesman")}</th>
                <th className="p-2 text-right">{t("operations.rate")}</th>
                <th className="p-2 text-right">{t("operations.documents")}</th>
                <th className="p-2 text-right">{t("operations.salesTaxable")}</th>
                <th className="p-2 text-right">{t("operations.commission")}</th>
              </tr>
            </thead>
            <tbody>
              {(Array.isArray(commission.data?.rows) ? commission.data.rows : []).map((row) => (
                <tr key={row.salesman_id} className="border-b">
                  <td className="p-2">{row.salesman_name}</td>
                  <td className="p-2 text-right font-mono">
                    {(row.commission_rate_bps / 100).toFixed(2)}%
                  </td>
                  <td className="p-2 text-right font-mono">{row.document_count}</td>
                  <td className="p-2 text-right font-mono">{formatINR(row.taxable_value)}</td>
                  <td className="p-2 text-right font-mono">{formatINR(row.commission)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {commission.data && (
          <p className="m-0 text-xs text-muted-foreground">{commission.data.note}</p>
        )}
        <div className="flex flex-wrap items-end gap-2">
          <label className="flex flex-col text-xs font-medium">
            {t("operations.newSalesman")}
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="min-h-11 rounded border border-input bg-background px-2"
            />
          </label>
          <label className="flex flex-col text-xs font-medium">
            {t("operations.ratePercent")}
            <input
              inputMode="decimal"
              value={rate}
              onChange={(e) => setRate(e.target.value)}
              className="min-h-11 w-24 rounded border border-input bg-background px-2"
            />
          </label>
          <Button type="button" onClick={() => void addSalesman()}>
            {t("operations.addSalesman")}
          </Button>
        </div>
        <p className="m-0 text-xs text-muted-foreground">
          {t("operations.salesmenCount", { count: (Array.isArray(salesmen.data) ? salesmen.data : []).length })}
        </p>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
      </section>

      <RecurringPanel />
    </div>
  );
}

function RecurringPanel() {
  const { t } = useTranslation();
  const schedules = useRecurringInvoices();
  const generate = useGenerateDueRecurringInvoices();
  const toggle = useSetRecurringInvoiceActive();
  const create = useCreateRecurringInvoice();
  const [sourceId, setSourceId] = useState("");
  const [name, setName] = useState("");
  const [frequency, setFrequency] = useState("monthly");
  const [nextRun, setNextRun] = useState(todayISO());
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  async function run() {
    setError(null);
    setStatus(null);
    try {
      const result = await generate.mutateAsync(todayISO());
      setStatus(
        t("operations.recurringGenerated", { count: result.generated_count }),
      );
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  async function add() {
    setError(null);
    try {
      await create.mutateAsync({
        name,
        source_invoice_id: sourceId,
        frequency,
        interval_count: 1,
        next_run_date: nextRun,
        end_date: null,
      });
      setName("");
      setSourceId("");
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : t("operations.saveFailed"));
    }
  }

  return (
    <section aria-label={t("operations.recurring")} className="space-y-2">
      <h2 className="m-0 text-sm font-semibold">{t("operations.recurring")}</h2>
      <p className="m-0 text-xs text-muted-foreground">{t("operations.recurringHint")}</p>
      <div className="flex flex-wrap items-end gap-2">
        <Button type="button" variant="outline" onClick={() => void run()}>
          {t("operations.generateDue")}
        </Button>
        {status && (
          <span role="status" className="text-xs">
            {status}
          </span>
        )}
      </div>
      <div className="overflow-x-auto rounded border">
        <table className="w-full text-xs">
          <thead>
            <tr className="border-b text-left">
              <th className="p-2">{t("operations.name")}</th>
              <th className="p-2">{t("operations.frequency")}</th>
              <th className="p-2">{t("operations.nextRun")}</th>
              <th className="p-2">{t("operations.lastRun")}</th>
              <th className="p-2">{t("operations.status")}</th>
              <th className="p-2">{t("operations.actions")}</th>
            </tr>
          </thead>
          <tbody>
            {(Array.isArray(schedules.data) ? schedules.data : []).map((s) => (
              <tr key={s.id} className="border-b">
                <td className="p-2">{s.name}</td>
                <td className="p-2">{s.frequency}</td>
                <td className="p-2 font-mono">{s.next_run_date}</td>
                <td className="p-2 font-mono">{s.last_generated_date ?? "—"}</td>
                <td className="p-2">{s.is_active ? t("operations.active") : t("operations.inactive")}</td>
                <td className="p-2">
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => void toggle.mutateAsync({ id: s.id, isActive: !s.is_active })}
                  >
                    {s.is_active ? t("operations.deactivate") : t("operations.activate")}
                  </Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="flex flex-wrap items-end gap-2">
        <label className="flex flex-col text-xs font-medium">
          {t("operations.name")}
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <label className="flex flex-col text-xs font-medium">
          {t("operations.sourceInvoiceId")}
          <input
            value={sourceId}
            onChange={(e) => setSourceId(e.target.value)}
            className="min-h-11 w-64 rounded border border-input bg-background px-2 font-mono"
          />
        </label>
        <label className="flex flex-col text-xs font-medium">
          {t("operations.frequency")}
          <select
            value={frequency}
            onChange={(e) => setFrequency(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          >
            <option value="daily">daily</option>
            <option value="weekly">weekly</option>
            <option value="monthly">monthly</option>
            <option value="quarterly">quarterly</option>
            <option value="yearly">yearly</option>
          </select>
        </label>
        <label className="flex flex-col text-xs font-medium">
          {t("operations.nextRun")}
          <input
            type="date"
            value={nextRun}
            onChange={(e) => setNextRun(e.target.value)}
            className="min-h-11 rounded border border-input bg-background px-2"
          />
        </label>
        <Button type="button" onClick={() => void add()}>
          {t("operations.addRecurring")}
        </Button>
      </div>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </section>
  );
}
