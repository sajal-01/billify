// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { CircleCheck, CircleX, Pencil, Play } from "lucide-react";
import { Link, useParams } from "react-router";
import { PageActions } from "@/components/common/PageActions";
import { Button, buttonVariants } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useCancelProductionOrder,
  useCompleteProductionOrder,
  useProductionOrderDetail,
  useStartProductionOrder,
} from "@/features/production/api/production-api";
import {
  completeProductionSchema,
  type CompleteProductionFormValues,
} from "@/features/production/schemas/production-schema";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function statusChipClass(status: string): string {
  switch (status) {
    case "completed":
      return "border-success text-success";
    case "in_progress":
      return "border-primary text-primary";
    case "cancelled":
      return "border-destructive text-destructive";
    default:
      return "border-border text-muted-foreground";
  }
}

export function ProductionOrderDetailPage() {
  const { orderId } = useParams<{ orderId: string }>();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".po-detail-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const orderQuery = useProductionOrderDetail(scope, orderId);
  const startMutation = useStartProductionOrder(scope);
  const completeMutation = useCompleteProductionOrder(scope);
  const cancelMutation = useCancelProductionOrder(scope);

  const [lineCostSort, setLineCostSort] = useState<SortDirection>();
  const [completeOpen, setCompleteOpen] = useState(false);
  const [cancelOpen, setCancelOpen] = useState(false);
  const [cancelReason, setCancelReason] = useState("");
  const [pendingWarnAction, setPendingWarnAction] = useState<
    | { kind: "start" }
    | { kind: "complete"; values: CompleteProductionFormValues }
    | { kind: "cancel"; reason: string }
    | null
  >(null);
  const [warnMessage, setWarnMessage] = useState<string | null>(null);
  const [banner, setBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const completeForm = useForm<CompleteProductionFormValues>({
    resolver: zodResolver(completeProductionSchema),
    defaultValues: {
      produced_qty: "",
      completion_date: todayISO(),
      labour_cost: "",
      overhead_cost: "",
      wastage_qty: "",
      wastage_notes: "",
    },
  });

  const order = orderQuery.data;
  const components = order?.components ?? [];
  const componentSelection = useTableSelection(components, (row) => row.id);
  const sortedComponents = lineCostSort
    ? [...components].sort((a, b) => {
        const difference = Number(a.line_cost) - Number(b.line_cost);
        return lineCostSort === "asc" ? difference : -difference;
      })
    : components;

  function openCompleteDialog() {
    if (!order) return;
    completeForm.reset({
      produced_qty: order.planned_qty,
      completion_date: todayISO(),
      labour_cost: order.labour_cost === "0.00" ? "" : order.labour_cost,
      overhead_cost: order.overhead_cost === "0.00" ? "" : order.overhead_cost,
      wastage_qty: "",
      wastage_notes: "",
    });
    setCompleteOpen(true);
  }

  async function runStart(allowWarning: boolean) {
    if (!order) return;
    setErrorBanner(null);
    setBanner(null);
    try {
      const started = await startMutation.mutateAsync({
        id: order.id,
        allow_negative_stock_warning: allowWarning,
      });
      setPendingWarnAction(null);
      setBanner(
        `Production order ${started.doc_number ?? ""} started (in progress).`,
      );
    } catch (err: unknown) {
      if (err instanceof IpcError && err.code === "NEGATIVE_STOCK_WARNING") {
        setWarnMessage(err.message);
        setPendingWarnAction({ kind: "start" });
      } else {
        setErrorBanner(
          err instanceof IpcError ? err.message : "Unable to start order.",
        );
      }
    }
  }

  async function runComplete(
    values: CompleteProductionFormValues,
    allowWarning: boolean,
  ) {
    if (!order) return;
    setErrorBanner(null);
    setBanner(null);
    try {
      const done = await completeMutation.mutateAsync({
        id: order.id,
        produced_qty: values.produced_qty.trim(),
        completion_date: values.completion_date.trim(),
        labour_cost: values.labour_cost.trim() || "0.00",
        overhead_cost: values.overhead_cost.trim() || "0.00",
        wastage_qty: values.wastage_qty?.trim()
          ? values.wastage_qty.trim()
          : null,
        wastage_notes: values.wastage_notes?.trim()
          ? values.wastage_notes.trim()
          : null,
        allow_negative_stock_warning: allowWarning,
      });
      setCompleteOpen(false);
      setPendingWarnAction(null);
      setBanner(
        `Production completed: +${done.produced_qty ?? ""} ${done.finished_unit_code} @ ${formatINR(done.unit_cost)} / unit.`,
      );
    } catch (err: unknown) {
      if (err instanceof IpcError && err.code === "NEGATIVE_STOCK_WARNING") {
        setCompleteOpen(false);
        setWarnMessage(err.message);
        setPendingWarnAction({ kind: "complete", values });
      } else if (err instanceof IpcError) {
        setErrorBanner(err.message);
        if (err.fields) {
          for (const [k, msg] of Object.entries(err.fields)) {
            completeForm.setError(k as keyof CompleteProductionFormValues, {
              type: "server",
              message: msg,
            });
          }
        }
      } else {
        setErrorBanner("Unable to complete production order.");
      }
    }
  }

  async function runCancel(reason: string, allowWarning: boolean) {
    if (!order) return;
    setErrorBanner(null);
    setBanner(null);
    try {
      const cancelled = await cancelMutation.mutateAsync({
        id: order.id,
        reason: reason.trim(),
        cancellation_date: null,
        allow_negative_stock_warning: allowWarning,
      });
      setCancelOpen(false);
      setPendingWarnAction(null);
      setCancelReason("");
      setBanner(
        `Order ${cancelled.doc_number ?? cancelled.id} cancelled cleanly.`,
      );
    } catch (err: unknown) {
      if (err instanceof IpcError && err.code === "NEGATIVE_STOCK_WARNING") {
        setCancelOpen(false);
        setWarnMessage(err.message);
        setPendingWarnAction({ kind: "cancel", reason });
      } else {
        setErrorBanner(
          err instanceof IpcError ? err.message : "Unable to cancel order.",
        );
      }
    }
  }

  function confirmWarningAndRetry() {
    if (!pendingWarnAction) return;
    if (pendingWarnAction.kind === "start") {
      void runStart(true);
    } else if (pendingWarnAction.kind === "complete") {
      void runComplete(pendingWarnAction.values, true);
    } else {
      void runCancel(pendingWarnAction.reason, true);
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label="Production order detail"
      className="po-detail-reveal space-y-4"
    >
      <PageActions backTo="/production">
        {order && (
          <>
            {order.status !== "cancelled" && (
              <Button
                type="button"
                variant="destructive"
                onClick={() => setCancelOpen(true)}
              >
                <CircleX className="size-4" aria-hidden="true" />
                {order.status === "completed"
                  ? "Cancel & reverse stock"
                  : "Cancel order"}
              </Button>
            )}
            {order.status === "draft" && (
              <>
                <Link
                  to={`/production/orders/${order.id}/edit`}
                  className={buttonVariants({ variant: "outline" })}
                >
                  <Pencil className="size-4" aria-hidden="true" />
                  Edit draft
                </Link>
                <Button
                  type="button"
                  disabled={startMutation.isPending}
                  onClick={() => void runStart(false)}
                >
                  <Play className="size-4" aria-hidden="true" />
                  Start production
                </Button>
              </>
            )}
            {order.status === "in_progress" && (
              <Button type="button" onClick={openCompleteDialog}>
                <CircleCheck className="size-4" aria-hidden="true" />
                Complete production
              </Button>
            )}
          </>
        )}
      </PageActions>

      <div>
        <div className="flex flex-wrap items-center gap-2">
          <h1 className="m-0">
            {order
              ? `${order.doc_number ?? "Draft Order"} — ${order.finished_item_name}`
              : "Production Order"}
          </h1>
          {order && (
            <span
              className={`rounded-md border px-2 py-0.5 text-xs font-semibold uppercase ${statusChipClass(order.status)}`}
            >
              {order.status.replace("_", " ")}
            </span>
          )}
          {order?.cost_estimated && (
            <span className="rounded-md border border-amber-500 px-2 py-0.5 text-xs font-semibold text-amber-600 dark:text-amber-400">
              Cost estimated (fallback)
            </span>
          )}
        </div>
        {order && (
          <p className="m-0 text-sm text-muted-foreground">
            BOM v{order.bom_version} · Start date {formatDate(order.start_date)}
            {order.completion_date
              ? ` · Completed ${formatDate(order.completion_date)}`
              : ""}
          </p>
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
      {errorBanner && (
        <p
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {errorBanner}
        </p>
      )}

      {orderQuery.isPending ? (
        <p role="status">Loading production order…</p>
      ) : orderQuery.isError || !order ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load production order.</p>
          <button
            type="button"
            onClick={() => {
              void orderQuery.refetch();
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
                Planned / Produced
              </div>
              <div className="mt-1 text-xl font-semibold">
                {order.planned_qty}{" "}
                {order.produced_qty ? `/ ${order.produced_qty}` : ""}{" "}
                {order.finished_unit_code}
              </div>
            </div>
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Labour + Overhead
              </div>
              <div className="mt-1 text-xl font-semibold">
                {formatINR(order.labour_cost)} +{" "}
                {formatINR(order.overhead_cost)}
              </div>
            </div>
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Total Production Cost
              </div>
              <div className="mt-1 text-xl font-semibold">
                {formatINR(order.total_cost)}
              </div>
            </div>
            <div className="diagnostic">
              <div className="text-xs uppercase text-muted-foreground">
                Finished Unit Cost
              </div>
              <div className="mt-1 text-xl font-semibold">
                {formatINR(order.unit_cost)}
              </div>
              {order.rounding_remainder !== "0.00" && (
                <div className="text-xs text-muted-foreground">
                  Remainder: {formatINR(order.rounding_remainder)}
                </div>
              )}
            </div>
          </div>

          {order.cancel_reason && (
            <div className="rounded-md border border-destructive p-3 text-sm text-destructive">
              <strong>Cancelled:</strong> {order.cancel_reason}
            </div>
          )}

          {(order.wastage_qty || order.wastage_notes) && (
            <div className="diagnostic text-sm">
              <strong>Wastage recorded:</strong>{" "}
              {order.wastage_qty
                ? `${order.wastage_qty} ${order.finished_unit_code}`
                : "—"}{" "}
              {order.wastage_notes ? `· ${order.wastage_notes}` : ""}
            </div>
          )}

          <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
            <table className="w-full text-left text-sm">
              <thead className="border-b bg-muted">
                <tr>
                  <TableSelectAll selection={componentSelection} />
                  <th className="p-2">Component</th>
                  <th className="p-2 text-right">BOM Qty</th>
                  <th className="p-2 text-right">Scrap %</th>
                  <th className="p-2 text-right">
                    {order.status === "completed" ||
                    order.status === "cancelled"
                      ? "Consumed"
                      : "Expected Req."}
                  </th>
                  <th className="p-2 text-right">Unit Cost</th>
                  <SortableTableHeading
                    className="text-right"
                    direction={lineCostSort}
                    onSort={() =>
                      setLineCostSort((dir) => (dir === "asc" ? "desc" : "asc"))
                    }
                  >
                    Line Cost
                  </SortableTableHeading>
                </tr>
              </thead>
              <tbody>
                {sortedComponents.map((c) => (
                  <tr key={c.id} className="border-b">
                    <TableSelectRow
                      selection={componentSelection}
                      rowId={c.id}
                      label={c.item_name_snapshot}
                    />
                    <td className="p-2 font-medium">
                      {c.item_name_snapshot}
                      {c.is_cost_estimated && (
                        <span className="ml-2 rounded border border-amber-500 px-1.5 text-xs text-amber-600 dark:text-amber-400">
                          Est. purchase price
                        </span>
                      )}
                    </td>
                    <td className="p-2 text-right font-mono">
                      {c.bom_qty} {c.unit_code_snapshot}
                    </td>
                    <td className="p-2 text-right font-mono">
                      {(c.scrap_bp / 100).toFixed(2)}%
                    </td>
                    <td className="p-2 text-right font-mono font-medium">
                      {c.consumed_qty} {c.unit_code_snapshot}
                    </td>
                    <td className="p-2 text-right font-mono">
                      {formatINR(c.unit_cost)}
                    </td>
                    <td className="p-2 text-right font-semibold">
                      {formatINR(c.line_cost)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}

      {/* Complete Production Dialog */}
      <Dialog open={completeOpen} onOpenChange={setCompleteOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>Complete Production</DialogTitle>
            <DialogDescription>
              Consumes BOM components based on actual produced quantity and adds
              finished goods in one atomic transaction.
            </DialogDescription>
          </DialogHeader>
          <form
            noValidate
            onSubmit={(e) => {
              void completeForm.handleSubmit((vals) => runComplete(vals, false))(
                e,
              );
            }}
            className="space-y-4"
          >
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="comp_produced_qty"
                  className="block text-sm font-medium"
                >
                  Actual produced qty *
                </label>
                <input
                  id="comp_produced_qty"
                  type="text"
                  inputMode="decimal"
                  placeholder="1"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...completeForm.register("produced_qty")}
                />
                {completeForm.formState.errors.produced_qty && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {completeForm.formState.errors.produced_qty.message}
                  </p>
                )}
              </div>
              <div>
                <label
                  htmlFor="comp_date"
                  className="block text-sm font-medium"
                >
                  Completion date *
                </label>
                <FormDatePickerInput
                  id="comp_date"
                  className="mt-1 w-full"
                  control={completeForm.control}
                  name="completion_date"
                />
                {completeForm.formState.errors.completion_date && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {completeForm.formState.errors.completion_date.message}
                  </p>
                )}
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="comp_labour"
                  className="block text-sm font-medium"
                >
                  Labour cost (INR)
                </label>
                <input
                  id="comp_labour"
                  type="text"
                  inputMode="decimal"
                  placeholder="0.00"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...completeForm.register("labour_cost")}
                />
              </div>
              <div>
                <label
                  htmlFor="comp_overhead"
                  className="block text-sm font-medium"
                >
                  Overhead cost (INR)
                </label>
                <input
                  id="comp_overhead"
                  type="text"
                  inputMode="decimal"
                  placeholder="0.00"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...completeForm.register("overhead_cost")}
                />
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="comp_wastage_qty"
                  className="block text-sm font-medium"
                >
                  Wastage qty (note only)
                </label>
                <input
                  id="comp_wastage_qty"
                  type="text"
                  inputMode="decimal"
                  placeholder="0"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...completeForm.register("wastage_qty")}
                />
              </div>
              <div>
                <label
                  htmlFor="comp_wastage_notes"
                  className="block text-sm font-medium"
                >
                  Wastage notes
                </label>
                <input
                  id="comp_wastage_notes"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...completeForm.register("wastage_notes")}
                />
              </div>
            </div>

            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setCompleteOpen(false)}
                className="min-h-11 min-w-11 rounded-md border border-border px-4"
              >
                Close
              </button>
              <button
                type="submit"
                disabled={completeMutation.isPending}
                className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-primary-foreground"
              >
                {completeMutation.isPending
                  ? "Completing…"
                  : "Confirm completion"}
              </button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

      {/* Cancel Order Dialog */}
      <Dialog open={cancelOpen} onOpenChange={setCancelOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>Cancel Production Order</DialogTitle>
            <DialogDescription>
              {order?.status === "completed"
                ? "Cancelling a completed order posts reversing movements in stock_movements while keeping the order number."
                : "Cancelling permanently freezes this order and preserves its number if assigned."}
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div>
              <label
                htmlFor="po_cancel_reason"
                className="block text-sm font-medium"
              >
                Cancellation reason *
              </label>
              <input
                id="po_cancel_reason"
                type="text"
                value={cancelReason}
                onChange={(e) => setCancelReason(e.target.value)}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setCancelOpen(false)}
                className="min-h-11 min-w-11 rounded-md border border-border px-4"
              >
                Back
              </button>
              <button
                type="button"
                disabled={!cancelReason.trim() || cancelMutation.isPending}
                onClick={() => {
                  void runCancel(cancelReason, false);
                }}
                className="min-h-11 min-w-11 rounded-md bg-destructive px-4 text-destructive-foreground"
              >
                Confirm cancel
              </button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      {/* Shortage Warning Confirmation Dialog (for 'warn' negative_stock_policy) */}
      <Dialog
        open={pendingWarnAction !== null}
        onOpenChange={(open) => {
          if (!open) setPendingWarnAction(null);
        }}
      >
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>Shortage Warning — Confirm Negative Stock</DialogTitle>
            <DialogDescription>
              {warnMessage ??
                "Stock will drop below zero under your negative stock policy."}
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setPendingWarnAction(null)}
              className="min-h-11 min-w-11 rounded-md border border-border px-4"
            >
              Abort
            </button>
            <button
              type="button"
              onClick={confirmWarningAndRetry}
              className="min-h-11 min-w-11 rounded-md bg-amber-600 px-4 text-white"
            >
              Proceed with negative stock
            </button>
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}
