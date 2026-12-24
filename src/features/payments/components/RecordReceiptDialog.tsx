// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { useEffect, useMemo, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useFieldArray, useForm, useWatch } from "react-hook-form";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import { exactPaymentAmount, usePaymentTableSort } from "@/features/payments/hooks/use-payment-table-sort";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { usePartiesList } from "@/features/parties/api/parties-api";
import { useBankAccounts } from "@/features/banking/api/banking-api";
import {
  useEditPaymentAllocations,
  usePartyOpenInvoices,
  usePartyOpenPurchaseBills,
  useRecordPayment,
} from "@/features/payments/api/payments-api";
import {
  decimalRupeesToPaise,
  paiseToDecimalRupees,
  paymentModes,
  paymentTypes,
  recordPaymentFormSchema,
  type PaymentAllocationRowValues,
  type RecordPaymentFormValues,
} from "@/features/payments/schemas/payment-schema";
import type { PaymentDto } from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

interface RecordReceiptDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  scope: QueryScope | null;
  defaultPartyId?: string;
  defaultInvoiceId?: string;
  defaultAmount?: string;
  defaultPaymentType?: "receipt" | "payment";
  onRecorded?: (payment: PaymentDto) => void;
}

export function RecordReceiptDialog({
  open,
  onOpenChange,
  scope,
  defaultPartyId = "",
  defaultInvoiceId,
  defaultAmount = "",
  defaultPaymentType = "receipt",
  onRecorded,
}: RecordReceiptDialogProps) {
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [manualCashState, setManualCashState] = useState<{
    sessionKey: string;
    ids: string[];
  }>({ sessionKey: "", ids: [] });
  const partiesQuery = usePartiesList(scope, {
    search: "",
    partyType: "all",
    activeFilter: "active",
    sortBy: "name",
    sortDir: "asc",
    limit: 200,
    offset: 0,
  });

  const recordMutation = useRecordPayment(scope);
  const bankAccountsQuery = useBankAccounts(true);

  const form = useForm<RecordPaymentFormValues>({
    resolver: zodResolver(recordPaymentFormSchema),
    defaultValues: {
      payment_type: defaultPaymentType,
      party_id: defaultPartyId,
      payment_date: todayISO(),
      mode: "upi",
      amount: defaultAmount,
      reference: "",
      bank_account: "",
      cheque_number: "",
      cheque_date: "",
      notes: "",
      allocations: [],
    },
  });

  const allocationSort = usePaymentTableSort<"doc_number" | "doc_date" | "outstanding_amount">();
  const { fields, replace } = useFieldArray({
    control: form.control,
    name: "allocations",
  });

  const watchedPartyId = useWatch({ control: form.control, name: "party_id" });
  const watchedPaymentType = useWatch({
    control: form.control,
    name: "payment_type",
  });
  const watchedMode = useWatch({ control: form.control, name: "mode" });
  const watchedAmount = useWatch({ control: form.control, name: "amount" });
  const watchedAllocs = useWatch({
    control: form.control,
    name: "allocations",
  });

  const openInvoicesQuery = usePartyOpenInvoices(
    scope,
    open && watchedPaymentType === "receipt" && watchedPartyId
      ? watchedPartyId
      : undefined,
  );
  const openBillsQuery = usePartyOpenPurchaseBills(
    scope,
    open && watchedPaymentType === "payment" && watchedPartyId
      ? watchedPartyId
      : undefined,
  );
  const activeOpenDocsQuery =
    watchedPaymentType === "payment" ? openBillsQuery : openInvoicesQuery;

  const manualSessionKey = `${open ? "1" : "0"}:${watchedPaymentType}:${watchedPartyId ?? ""}`;
  const activeManualIds = useMemo(
    () =>
      new Set(
        manualCashState.sessionKey === manualSessionKey
          ? manualCashState.ids
          : [],
      ),
    [manualCashState, manualSessionKey],
  );

  function setRowManual(invoiceId: string, isManual: boolean) {
    setManualCashState((prev) => {
      const existing =
        prev.sessionKey === manualSessionKey ? prev.ids : [];
      const next = isManual
        ? existing.includes(invoiceId)
          ? existing
          : [...existing, invoiceId]
        : existing.filter((id) => id !== invoiceId);
      return { sessionKey: manualSessionKey, ids: next };
    });
  }

  // Keep field-array indices tied to the form, not the visual order.
  const displayFields = allocationSort.rows(
    fields.map((field, index) => ({ field, index })),
    ({ field }, key) => key === "outstanding_amount" ? exactPaymentAmount(field[key]) : field[key],
  );

  // Table selection is independent from the form's Apply checkboxes.
  const rowSelection = useTableSelection(displayFields, ({ field }) => field.id);

  // Reset form defaults when dialog opens
  useEffect(() => {
    if (!open) return;
    form.reset({
      payment_type: defaultPaymentType,
      party_id: defaultPartyId,
      payment_date: todayISO(),
      mode: "upi",
      amount: defaultAmount,
      reference: "",
      bank_account: "",
      cheque_number: "",
      cheque_date: "",
      notes: "",
      allocations: [],
    });
  }, [open, defaultPartyId, defaultAmount, defaultPaymentType, form]);

  // Synchronize open invoices or open purchase bills into allocations table cleanly
  useEffect(() => {
    if (!open) return;
    if (!watchedPartyId) {
      replace([]);
      return;
    }
    const list = activeOpenDocsQuery.data;
    if (!list) return;
    const initialPaymentPaise =
      decimalRupeesToPaise(form.getValues("amount") || "0") ?? 0;
    const rows: PaymentAllocationRowValues[] = list.map((inv) => {
      const preselect = defaultInvoiceId === inv.id;
      const duePaise = decimalRupeesToPaise(inv.outstanding_amount) ?? 0;
      const initialCash =
        preselect && initialPaymentPaise > 0
          ? paiseToDecimalRupees(Math.min(duePaise, initialPaymentPaise))
          : preselect
            ? inv.outstanding_amount
            : "";
      return {
        invoice_id: inv.id,
        doc_number: inv.doc_number ?? inv.id,
        doc_date: inv.doc_date,
        outstanding_amount: inv.outstanding_amount,
        selected: preselect,
        cash_amount: initialCash,
        tds_amount: "",
        discount_allowed: "",
      };
    });
    replace(rows);
  }, [
    open,
    watchedPaymentType,
    watchedPartyId,
    activeOpenDocsQuery.data,
    defaultInvoiceId,
    form,
    replace,
  ]);

  function syncAutoAllocatedCash(nextAmountRaw: string) {
    const nextPaymentPaise = decimalRupeesToPaise(nextAmountRaw || "0");
    if (nextPaymentPaise === null || nextPaymentPaise <= 0) return;

    const currentAllocs = form.getValues("allocations") ?? [];
    let manualCashPaise = 0;
    for (const row of currentAllocs) {
      if (!row.selected) continue;
      if (activeManualIds.has(row.invoice_id)) {
        manualCashPaise += decimalRupeesToPaise(row.cash_amount || "0") ?? 0;
      }
    }

    let remainingPaise = Math.max(0, nextPaymentPaise - manualCashPaise);
    currentAllocs.forEach((row, idx) => {
      if (!row.selected || activeManualIds.has(row.invoice_id)) {
        return;
      }
      const duePaise = decimalRupeesToPaise(row.outstanding_amount) ?? 0;
      const assignedPaise = Math.min(duePaise, remainingPaise);
      remainingPaise -= assignedPaise;
      form.setValue(
        `allocations.${idx}.cash_amount`,
        assignedPaise > 0 ? paiseToDecimalRupees(assignedPaise) : "",
        { shouldDirty: true, shouldValidate: true },
      );
    });
  }

  const liveSummary = useMemo(() => {
    const paymentPaise = decimalRupeesToPaise(watchedAmount || "0") ?? 0;
    let allocatedCashPaise = 0;
    let totalTdsPaise = 0;
    let totalDiscPaise = 0;
    for (const row of watchedAllocs ?? []) {
      if (!row.selected) continue;
      allocatedCashPaise += decimalRupeesToPaise(row.cash_amount || "0") ?? 0;
      totalTdsPaise += decimalRupeesToPaise(row.tds_amount || "0") ?? 0;
      totalDiscPaise += decimalRupeesToPaise(row.discount_allowed || "0") ?? 0;
    }
    return {
      paymentPaise,
      allocatedCashPaise,
      totalTdsPaise,
      totalDiscPaise,
      unallocatedPaise: Math.max(0, paymentPaise - allocatedCashPaise),
    };
  }, [watchedAmount, watchedAllocs]);

  async function onSubmit(values: RecordPaymentFormValues) {
    if (!scope) return;
    setSubmitError(null);

    const activeAllocs = values.allocations
      .filter((r) => r.selected)
      .map((r) => ({
        invoice_id: r.invoice_id,
        cash_amount: r.cash_amount || "0.00",
        tds_amount: r.tds_amount || "0.00",
        discount_allowed: r.discount_allowed || "0.00",
      }));

    try {
      const saved = await recordMutation.mutateAsync({
        payment_type: values.payment_type,
        party_id: values.party_id,
        financial_year_id: scope.financialYearId,
        series_id: null,
        payment_date: values.payment_date,
        mode: values.mode,
        reference: values.reference?.trim() || null,
        bank_account: values.bank_account?.trim() || null,
        cheque_number:
          values.mode === "cheque" ? values.cheque_number?.trim() || null : null,
        cheque_date:
          values.mode === "cheque" ? values.cheque_date?.trim() || null : null,
        amount: values.amount.trim(),
        notes: values.notes?.trim() || null,
        idempotency_key: null,
        allocations: activeAllocs,
      });
      onRecorded?.(saved);
      onOpenChange(false);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        if (err.fields) {
          for (const [k, v] of Object.entries(err.fields)) {
            if (k in values) {
              form.setError(k as keyof RecordPaymentFormValues, { message: v });
            }
          }
        }
        setSubmitError(err.message);
      } else {
        setSubmitError("Unable to record payment.");
      }
    }
  }

  const amountField = form.register("amount");

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>Record Receipt / Payment</DialogTitle>
          <DialogDescription>
            Record customer receipts, outgoing payments/refunds, cheque details,
            and invoice allocations with optional TDS or discount adjustments.
          </DialogDescription>
        </DialogHeader>

        <form
          onSubmit={(e) => {
            void form.handleSubmit(onSubmit)(e);
          }}
          className="space-y-4"
        >
          {submitError && (
            <p
              role="alert"
              className="rounded border border-destructive p-2 text-sm text-destructive"
            >
              {submitError}
            </p>
          )}

          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label
                htmlFor="pay_type"
                className="block text-sm font-medium"
              >
                Entry type *
              </label>
              <select
                id="pay_type"
                {...form.register("payment_type")}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                {paymentTypes.map((pt) => (
                  <option key={pt} value={pt}>
                    {pt === "receipt" ? "Receipt (Money In)" : "Payment / Refund (Money Out)"}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label
                htmlFor="pay_party_id"
                className="block text-sm font-medium"
              >
                Party *
              </label>
              <select
                id="pay_party_id"
                disabled={Boolean(defaultPartyId)}
                {...form.register("party_id")}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                <option value="">Select party…</option>
                {(partiesQuery.data?.items ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.party_type})
                  </option>
                ))}
              </select>
              {form.formState.errors.party_id && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {form.formState.errors.party_id.message}
                </p>
              )}
            </div>

            <div>
              <label
                htmlFor="pay_date"
                className="block text-sm font-medium"
              >
                Date *
              </label>
              <FormDatePickerInput
                id="pay_date"
                control={form.control}
                name="payment_date"
                className="mt-1 w-full"
              />
              {form.formState.errors.payment_date && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {form.formState.errors.payment_date.message}
                </p>
              )}
            </div>

            <div>
              <label
                htmlFor="pay_mode"
                className="block text-sm font-medium"
              >
                Payment mode *
              </label>
              <select
                id="pay_mode"
                {...form.register("mode")}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                {paymentModes.map((m) => (
                  <option key={m} value={m}>
                    {m.toUpperCase()}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label
                htmlFor="pay_amount"
                className="block text-sm font-medium"
              >
                Amount received / paid (₹) *
              </label>
              <input
                id="pay_amount"
                type="text"
                inputMode="decimal"
                placeholder="0.00"
                {...amountField}
                onChange={(e) => {
                  void amountField.onChange(e);
                  syncAutoAllocatedCash(e.target.value);
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
              {form.formState.errors.amount && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {form.formState.errors.amount.message}
                </p>
              )}
            </div>

            <div>
              <label
                htmlFor="pay_reference"
                className="block text-sm font-medium"
              >
                Reference / UTR / Ref No.
              </label>
              <input
                id="pay_reference"
                type="text"
                {...form.register("reference")}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
            </div>

            <div>
              <label
                htmlFor="pay_bank_account"
                className="block text-sm font-medium"
              >
                Bank / Cash account (optional)
              </label>
              <select
                id="pay_bank_account"
                {...form.register("bank_account")}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                <option value="">Default bank account</option>
                {(Array.isArray(bankAccountsQuery.data)
                  ? bankAccountsQuery.data
                  : []
                ).map((account) => (
                  <option key={account.id} value={account.name}>
                    {account.name}
                    {account.bank_name ? ` (${account.bank_name})` : ""}
                  </option>
                ))}
              </select>
            </div>

            {watchedMode === "cheque" && (
              <>
                <div>
                  <label
                    htmlFor="pay_cheque_number"
                    className="block text-sm font-medium"
                  >
                    Cheque number
                  </label>
                  <input
                    id="pay_cheque_number"
                    type="text"
                    {...form.register("cheque_number")}
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  />
                </div>
                <div>
                  <label
                    htmlFor="pay_cheque_date"
                    className="block text-sm font-medium"
                  >
                    Cheque date
                  </label>
                  <FormDatePickerInput
                    id="pay_cheque_date"
                    control={form.control}
                    name="cheque_date"
                    className="mt-1 w-full"
                  />
                </div>
              </>
            )}
          </div>

          {watchedPartyId && (
            <div className="space-y-2 rounded-lg border border-border p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="m-0 text-sm font-semibold">
                  {watchedPaymentType === "payment"
                    ? "Allocate to Open Purchase Bills (optional — unallocated becomes advance)"
                    : "Allocate to Open Invoices (optional — unallocated becomes advance)"}
                </h3>
                <span className="text-xs text-muted-foreground">
                  Unallocated advance:{" "}
                  <strong>
                    {formatINR(paiseToDecimalRupees(liveSummary.unallocatedPaise))}
                  </strong>
                </span>
              </div>

              {activeOpenDocsQuery.isPending ? (
                <p role="status" className="text-xs">
                  Loading open documents…
                </p>
              ) : fields.length === 0 ? (
                <p className="m-0 text-xs text-muted-foreground">
                  No open issued invoices for this party. Full amount will be saved
                  as unallocated advance.
                </p>
              ) : (
                <div tabIndex={0} className="table-scroll overflow-x-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="border-b bg-muted">
                      <tr>
                        <TableSelectAll selection={rowSelection} />
                        <th className="p-2">Apply</th>
                        <SortableTableHeading {...allocationSort.header("doc_number")}>Invoice</SortableTableHeading>
                        <SortableTableHeading {...allocationSort.header("doc_date")}>Date</SortableTableHeading>
                        <SortableTableHeading className="text-right" {...allocationSort.header("outstanding_amount")}>Due</SortableTableHeading>
                        <th className="p-2">Cash/Bank (₹)</th>
                        <th className="p-2">TDS (₹)</th>
                        <th className="p-2">Disc. Allowed (₹)</th>
                      </tr>
                    </thead>
                    <tbody>
                      {displayFields.map(({ field, index }) => {
                        const cashField = form.register(
                          `allocations.${index}.cash_amount`,
                        );
                        return (
                        <tr key={field.id} className="border-b">
                          <TableSelectRow
                            selection={rowSelection}
                            rowId={field.id}
                            label={`Allocation row ${field.doc_number}`}
                          />
                          <td className="p-2">
                            <input
                              type="checkbox"
                              aria-label={`Apply ${field.doc_number}`}
                              {...form.register(`allocations.${index}.selected`)}
                              onChange={(e) => {
                                const checked = e.target.checked;
                                form.setValue(
                                  `allocations.${index}.selected`,
                                  checked,
                                  { shouldValidate: true },
                                );
                                if (!checked) {
                                  setRowManual(field.invoice_id, false);
                                  form.setValue(
                                    `allocations.${index}.cash_amount`,
                                    "",
                                    { shouldValidate: true },
                                  );
                                  return;
                                }
                                setRowManual(field.invoice_id, false);
                                const curAllocs =
                                  form.getValues("allocations") ?? [];
                                let otherCashPaise = 0;
                                curAllocs.forEach((row, rIdx) => {
                                  if (rIdx === index || !row.selected) return;
                                  otherCashPaise +=
                                    decimalRupeesToPaise(
                                      row.cash_amount || "0",
                                    ) ?? 0;
                                });
                                const duePaise =
                                  decimalRupeesToPaise(
                                    field.outstanding_amount,
                                  ) ?? 0;
                                const curAmountRaw =
                                  form.getValues("amount") || "";
                                const paymentPaise =
                                  decimalRupeesToPaise(curAmountRaw) ?? 0;
                                if (paymentPaise > 0) {
                                  const remainingPaise = Math.max(
                                    0,
                                    paymentPaise - otherCashPaise,
                                  );
                                  const nextCash = Math.min(
                                    duePaise,
                                    remainingPaise,
                                  );
                                  form.setValue(
                                    `allocations.${index}.cash_amount`,
                                    nextCash > 0
                                      ? paiseToDecimalRupees(nextCash)
                                      : "",
                                    { shouldValidate: true },
                                  );
                                } else {
                                  form.setValue(
                                    `allocations.${index}.cash_amount`,
                                    field.outstanding_amount,
                                    { shouldValidate: true },
                                  );
                                  form.setValue(
                                    "amount",
                                    paiseToDecimalRupees(
                                      otherCashPaise + duePaise,
                                    ),
                                    { shouldDirty: true, shouldValidate: true },
                                  );
                                }
                              }}
                              className="h-5 w-5"
                            />
                          </td>
                          <td className="p-2 font-medium">{field.doc_number}</td>
                          <td className="p-2 text-muted-foreground">{formatDate(field.doc_date)}</td>
                          <td className="p-2 text-right font-mono">
                            {formatINR(field.outstanding_amount)}
                          </td>
                          <td className="p-2">
                            <input
                              type="text"
                              inputMode="decimal"
                              placeholder="0.00"
                              aria-label={`Cash for ${field.doc_number}`}
                              {...cashField}
                              onChange={(e) => {
                                void cashField.onChange(e);
                                setRowManual(field.invoice_id, true);
                              }}
                              className="min-h-11 w-24 rounded border border-input px-2 py-1"
                            />
                          </td>
                          <td className="p-2">
                            <input
                              type="text"
                              inputMode="decimal"
                              placeholder="0.00"
                              aria-label={`TDS for ${field.doc_number}`}
                              {...form.register(
                                `allocations.${index}.tds_amount`,
                              )}
                              className="min-h-11 w-20 rounded border border-input px-2 py-1"
                            />
                          </td>
                          <td className="p-2">
                            <input
                              type="text"
                              inputMode="decimal"
                              placeholder="0.00"
                              aria-label={`Discount for ${field.doc_number}`}
                              {...form.register(
                                `allocations.${index}.discount_allowed`,
                              )}
                              className="min-h-11 w-20 rounded border border-input px-2 py-1"
                            />
                          </td>
                        </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          )}

          <div>
            <label htmlFor="pay_notes" className="block text-sm font-medium">
              Notes
            </label>
            <input
              id="pay_notes"
              type="text"
              {...form.register("notes")}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            />
          </div>

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => onOpenChange(false)}
              className="min-h-11 min-w-11"
            >
              Cancel
            </button>
            <button
              aria-busy={recordMutation.isPending}
              type="submit"
              disabled={recordMutation.isPending}
              className="min-h-11 min-w-11 bg-primary text-primary-foreground"
            >
              {recordMutation.isPending ? "Saving…" : "Save payment"}
            </button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}

interface EditPaymentAllocationsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  scope: QueryScope | null;
  payment: PaymentDto | null;
}

export function EditPaymentAllocationsDialog({
  open,
  onOpenChange,
  scope,
  payment,
}: EditPaymentAllocationsDialogProps) {
  const allocationSort = usePaymentTableSort<"doc_number" | "doc_date" | "outstanding_amount">();
  const [error, setError] = useState<string | null>(null);
  const [editsState, setEditsState] = useState<{
    sessionKey: string;
    overrides: Record<string, Partial<PaymentAllocationRowValues>>;
  }>({ sessionKey: "", overrides: {} });
  const editMutation = useEditPaymentAllocations(scope);
  const openInvoicesQuery = usePartyOpenInvoices(
    scope,
    open && payment && payment.payment_type === "receipt"
      ? payment.party_id
      : undefined,
  );
  const openBillsQuery = usePartyOpenPurchaseBills(
    scope,
    open && payment && payment.payment_type === "payment"
      ? payment.party_id
      : undefined,
  );
  const openDocsData =
    payment?.payment_type === "payment"
      ? openBillsQuery.data
      : openInvoicesQuery.data;

  const sessionKey = `${open ? "1" : "0"}:${payment?.id ?? ""}`;
  const activeOverrides = useMemo(
    () => (editsState.sessionKey === sessionKey ? editsState.overrides : {}),
    [editsState, sessionKey],
  );

  const rows = useMemo<PaymentAllocationRowValues[]>(() => {
    if (!open || !payment) return [];
    const existingMap = new Map(
      payment.allocations.map((a) => [a.invoice_id, a]),
    );
    const merged: PaymentAllocationRowValues[] = [];
    for (const a of payment.allocations) {
      const openInv = openDocsData?.find((o) => o.id === a.invoice_id);
      const currentDuePaise =
        decimalRupeesToPaise(openInv?.outstanding_amount ?? "0.00") ?? 0;
      const alreadySettledPaise = decimalRupeesToPaise(a.total_settled) ?? 0;
      const base: PaymentAllocationRowValues = {
        invoice_id: a.invoice_id,
        doc_number: a.invoice_doc_number ?? a.invoice_id,
        doc_date: a.invoice_doc_date,
        outstanding_amount: paiseToDecimalRupees(
          currentDuePaise + alreadySettledPaise,
        ),
        selected: true,
        cash_amount: a.cash_amount,
        tds_amount: a.tds_amount,
        discount_allowed: a.discount_allowed,
      };
      merged.push({ ...base, ...(activeOverrides[a.invoice_id] ?? {}) });
    }
    for (const o of openDocsData ?? []) {
      if (!existingMap.has(o.id)) {
        const base: PaymentAllocationRowValues = {
          invoice_id: o.id,
          doc_number: o.doc_number ?? o.id,
          doc_date: o.doc_date,
          outstanding_amount: o.outstanding_amount,
          selected: false,
          cash_amount: "",
          tds_amount: "",
          discount_allowed: "",
        };
        merged.push({ ...base, ...(activeOverrides[o.id] ?? {}) });
      }
    }
    return merged;
  }, [open, payment, openDocsData, activeOverrides]);

  const displayRows = allocationSort.rows(rows, (row, key) =>
    key === "outstanding_amount" ? exactPaymentAmount(row[key]) : row[key],
  );

  const rowSelection = useTableSelection(open ? displayRows : [], (row) => row.invoice_id);

  function updateRowOverride(
    invoiceId: string,
    patch: Partial<PaymentAllocationRowValues>,
  ) {
    setEditsState((prev) => {
      const prevMap = prev.sessionKey === sessionKey ? prev.overrides : {};
      return {
        sessionKey,
        overrides: {
          ...prevMap,
          [invoiceId]: { ...(prevMap[invoiceId] ?? {}), ...patch },
        },
      };
    });
  }

  async function handleSave() {
    if (!payment) return;
    setError(null);
    const allocations = rows
      .filter((r) => r.selected)
      .map((r) => ({
        invoice_id: r.invoice_id,
        cash_amount: r.cash_amount || "0.00",
        tds_amount: r.tds_amount || "0.00",
        discount_allowed: r.discount_allowed || "0.00",
      }));
    try {
      await editMutation.mutateAsync({
        paymentId: payment.id,
        allocations,
      });
      onOpenChange(false);
    } catch (err: unknown) {
      setError(
        err instanceof IpcError
          ? err.message
          : "Unable to update allocations.",
      );
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            Edit Allocations ({payment?.doc_number ?? ""})
          </DialogTitle>
          <DialogDescription>
            Payment total: {payment ? formatINR(payment.amount) : "—"} —
            reallocate across open invoices for this party.
          </DialogDescription>
        </DialogHeader>

        {error && (
          <p
            role="alert"
            className="rounded border border-destructive p-2 text-sm text-destructive"
          >
            {error}
          </p>
        )}

        <div className="space-y-3">
          {rows.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              No eligible invoices available for allocation.
            </p>
          ) : (
            <div tabIndex={0} className="table-scroll overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead className="border-b bg-muted">
                  <tr>
                    <TableSelectAll selection={rowSelection} />
                    <th className="p-2">Apply</th>
                    <SortableTableHeading {...allocationSort.header("doc_number")}>Invoice</SortableTableHeading>
                    <SortableTableHeading {...allocationSort.header("doc_date")}>Date</SortableTableHeading>
                    <SortableTableHeading className="text-right" {...allocationSort.header("outstanding_amount")}>Available Due</SortableTableHeading>
                    <th className="p-2">Cash (₹)</th>
                    <th className="p-2">TDS (₹)</th>
                  </tr>
                </thead>
                <tbody>
                  {displayRows.map((r) => (
                    <tr key={r.invoice_id} className="border-b">
                      <TableSelectRow
                        selection={rowSelection}
                        rowId={r.invoice_id}
                        label={`Allocation row ${r.doc_number}`}
                      />
                      <td className="p-2">
                        <input
                          type="checkbox"
                          checked={r.selected}
                          aria-label={`Select ${r.doc_number}`}
                          onChange={(e) => {
                            const checked = e.target.checked;
                            updateRowOverride(r.invoice_id, {
                              selected: checked,
                              cash_amount:
                                checked &&
                                (!r.cash_amount || r.cash_amount === "0.00")
                                  ? r.outstanding_amount
                                  : r.cash_amount,
                            });
                          }}
                          className="h-5 w-5"
                        />
                      </td>
                      <td className="p-2 font-medium">{r.doc_number}</td>
                      <td className="p-2 text-muted-foreground">{formatDate(r.doc_date)}</td>
                      <td className="p-2 text-right">{formatINR(r.outstanding_amount)}</td>
                      <td className="p-2">
                        <input
                          type="text"
                          inputMode="decimal"
                          placeholder="0.00"
                          aria-label={`Allocated cash for ${r.doc_number}`}
                          value={r.cash_amount}
                          onChange={(e) => {
                            updateRowOverride(r.invoice_id, {
                              cash_amount: e.target.value,
                            });
                          }}
                          className="min-h-11 w-24 rounded border border-input px-2 py-1"
                        />
                      </td>
                      <td className="p-2">
                        <input
                          type="text"
                          inputMode="decimal"
                          placeholder="0.00"
                          aria-label={`Allocated TDS for ${r.doc_number}`}
                          value={r.tds_amount}
                          onChange={(e) => {
                            updateRowOverride(r.invoice_id, {
                              tds_amount: e.target.value,
                            });
                          }}
                          className="min-h-11 w-20 rounded border border-input px-2 py-1"
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => onOpenChange(false)}
              className="min-h-11"
            >
              Cancel
            </button>
            <button
              aria-busy={editMutation.isPending}
              type="button"
              disabled={editMutation.isPending}
              onClick={() => {
                void handleSave();
              }}
              className="min-h-11 bg-primary text-primary-foreground"
            >
              {editMutation.isPending ? "Saving…" : "Update allocations"}
            </button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
