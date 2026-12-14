// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useRef, useState } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { zodResolver } from "@hookform/resolvers/zod";
import { ArrowRight, Plus, Printer, Trash2 } from "lucide-react";
import { PageHeader } from "@/components/common/PageHeader";
import { TablePagination } from "@/components/common/TablePagination";
import { ItemPicker } from "@/components/common/ItemPicker";
import { Button } from "@/components/ui/button";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useReveal } from "@/lib/animation";
import { formatDate } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { commands } from "@/types/generated/bindings";
import { inventoryKeys } from "@/features/inventory/api/query-keys";
import {
  useCancelStockTransfer,
  useCreateStockTransfer,
  useStockTransfers,
  useWarehouses,
} from "@/features/inventory/api/inventory-api";
import {
  stockTransferSchema,
  type StockTransferFormValues,
} from "@/features/inventory/schemas/inventory-schema";
import type {
  ItemDto,
  StockTransferDto,
  WarehouseDto,
} from "@/types/generated/bindings";

const PAGE_SIZE = 50;

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function emptyLine(): StockTransferFormValues["lines"][number] {
  return { item_id: "", quantity: "" };
}

function statusLabel(status: string): string {
  return status === "cancelled" ? "Cancelled" : "Posted";
}

function statusChipClass(status: string): string {
  return status === "cancelled"
    ? "border-destructive text-destructive"
    : "border-success text-success";
}

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof IpcError ? err.message : fallback;
}

export function StockTransferPage() {
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".transfer-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [offset, setOffset] = useState(0);
  const [createOpen, setCreateOpen] = useState(false);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [banner, setBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const warehousesQuery = useWarehouses(scope);
  const transfersQuery = useStockTransfers(scope, {
    financial_year_id: financialYearId ?? null,
    warehouse_id: null,
    status: null,
    limit: PAGE_SIZE,
    offset,
  });

  const godowns = (warehousesQuery.data ?? []).filter((wh) => wh.is_active);
  const transfers = transfersQuery.data?.transfers ?? [];
  const total = transfersQuery.data?.total ?? 0;
  const needsSecondGodown =
    warehousesQuery.data !== undefined && godowns.length < 2;

  return (
    <section
      ref={pageRef}
      aria-label="Stock transfers"
      className="transfer-reveal min-w-0 space-y-3"
    >
      <PageHeader
        title="Stock transfers"
        description="Move stock between godowns of the same business. Transfers keep valuation and GST unchanged."
        actions={
          <Button
            type="button"
            onClick={() => {
              setErrorBanner(null);
              setBanner(null);
              setCreateOpen(true);
            }}
            disabled={needsSecondGodown}
            className="min-h-11"
          >
            <Plus aria-hidden="true" className="size-4" />
            New transfer
          </Button>
        }
      />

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

      {needsSecondGodown && (
        <p
          role="status"
          className="rounded-md border border-border p-3 text-sm text-muted-foreground"
        >
          Transfers need two godowns. Add a second godown to move stock between
          locations.
        </p>
      )}

      {transfersQuery.isPending ? (
        <p role="status">Loading stock transfers…</p>
      ) : transfersQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load stock transfers.</p>
          <button
            type="button"
            onClick={() => {
              void transfersQuery.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : transfers.length === 0 ? (
        <div className="diagnostic">
          <p className="m-0 text-muted-foreground">
            No stock transfers have been recorded in this financial year.
          </p>
        </div>
      ) : (
        <div
          tabIndex={0}
          className="table-scroll overflow-x-auto rounded-lg border border-border"
        >
          <table className="w-full text-left text-sm">
            <thead className="border-b bg-muted">
              <tr>
                <th className="p-2">Transfer #</th>
                <th className="p-2">Date</th>
                <th className="p-2">From → To</th>
                <th className="p-2 text-right">Lines</th>
                <th className="p-2">Status</th>
                <th className="p-2 text-right">Actions</th>
              </tr>
            </thead>
            <tbody>
              {transfers.map((transfer) => (
                <tr key={transfer.id} className="border-b">
                  <td className="p-2 font-mono font-medium">
                    {transfer.transfer_no}
                  </td>
                  <td className="p-2">{formatDate(transfer.transfer_date)}</td>
                  <td className="p-2">
                    <span className="inline-flex items-center gap-1">
                      <span>{transfer.from_warehouse_name}</span>
                      <ArrowRight aria-hidden="true" className="size-3.5" />
                      <span>{transfer.to_warehouse_name}</span>
                    </span>
                  </td>
                  <td className="p-2 text-right">{transfer.line_count}</td>
                  <td className="p-2">
                    <span
                      className={`rounded-md border px-2 py-0.5 text-xs font-semibold uppercase ${statusChipClass(transfer.status)}`}
                    >
                      {statusLabel(transfer.status)}
                    </span>
                  </td>
                  <td className="p-2 text-right">
                    <button
                      type="button"
                      onClick={() => setDetailId(transfer.id)}
                      aria-label={`View transfer ${transfer.transfer_no}`}
                      className="min-h-11 rounded-md border border-border px-3 text-xs font-medium"
                    >
                      View
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {transfersQuery.data && (
        <TablePagination
          total={total}
          offset={offset}
          pageSize={PAGE_SIZE}
          onPageChange={setOffset}
          disabled={transfersQuery.isPlaceholderData}
        />
      )}

      <CreateTransferDialog
        open={createOpen}
        onOpenChange={setCreateOpen}
        godowns={godowns}
        onCreated={(created) => {
          setCreateOpen(false);
          setBanner(
            `Transfer ${created.transfer_no} posted from ${created.from_warehouse_name} to ${created.to_warehouse_name}.`,
          );
        }}
        onError={setErrorBanner}
      />

      {detailId && (
        <TransferDetailDialog
          transferId={detailId}
          onOpenChange={(open) => {
            if (!open) setDetailId(null);
          }}
          onError={setErrorBanner}
          onCancelled={(message) => {
            setErrorBanner(null);
            setBanner(message);
          }}
        />
      )}
    </section>
  );
}

type CreateTransferDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  godowns: WarehouseDto[];
  onCreated: (transfer: StockTransferDto) => void;
  onError: (message: string | null) => void;
};

function CreateTransferDialog({
  open,
  onOpenChange,
  godowns,
  onCreated,
  onError,
}: CreateTransferDialogProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const createMutation = useCreateStockTransfer(scope);

  const [submitError, setSubmitError] = useState<string | null>(null);
  const [pickingIndex, setPickingIndex] = useState<number | null>(null);
  const [pickedNames, setPickedNames] = useState<Record<string, string>>({});

  const form = useForm<StockTransferFormValues>({
    resolver: zodResolver(stockTransferSchema),
    defaultValues: {
      transfer_date: todayISO(),
      from_warehouse_id: "",
      to_warehouse_id: "",
      notes: "",
      lines: [emptyLine()],
    },
  });
  const {
    register,
    control,
    handleSubmit,
    reset,
    setValue,
    getValues,
    setError,
    formState: { errors, isSubmitting },
  } = form;
  const { fields, append, remove } = useFieldArray({ control, name: "lines" });
  const watchedLines = useWatch({ control, name: "lines" }) ?? [];

  // Seed the two godown selects once the godown list resolves, so the form is
  // ready even when the dialog opens before the warehouses query settles.
  // Seeding stops as soon as the user picks a godown; the selection is never
  // overwritten on a later list refresh.
  const fromGodown = useWatch({ control, name: "from_warehouse_id" });
  const toGodown = useWatch({ control, name: "to_warehouse_id" });
  useEffect(() => {
    if (!open || godowns.length < 2) return;
    if (!fromGodown) setValue("from_warehouse_id", godowns[0]?.id ?? "");
    if (!toGodown) {
      const destination =
        godowns.find((wh) => wh.id !== godowns[0]?.id) ?? godowns[1];
      setValue("to_warehouse_id", destination?.id ?? "");
    }
  }, [open, godowns, fromGodown, toGodown, setValue]);

  function handleOpenChange(nextOpen: boolean) {
    if (nextOpen) {
      setSubmitError(null);
      setPickingIndex(null);
      setPickedNames({});
      reset({
        transfer_date: todayISO(),
        from_warehouse_id: godowns[0]?.id ?? "",
        to_warehouse_id: godowns[1]?.id ?? "",
        notes: "",
        lines: [emptyLine()],
      });
    } else {
      setSubmitError(null);
      setPickingIndex(null);
    }
    onOpenChange(nextOpen);
  }

  async function onSubmit(values: StockTransferFormValues) {
    if (!financialYearId) return;
    setSubmitError(null);
    onError(null);
    try {
      const created = await createMutation.mutateAsync({
        transfer_date: values.transfer_date.trim(),
        financial_year_id: financialYearId,
        from_warehouse_id: values.from_warehouse_id.trim(),
        to_warehouse_id: values.to_warehouse_id.trim(),
        notes: values.notes?.trim() ? values.notes.trim() : null,
        lines: values.lines.map((line) => ({
          item_id: line.item_id.trim(),
          quantity: line.quantity.trim(),
          unit_code: null,
        })),
      });
      onCreated(created);
    } catch (err: unknown) {
      setSubmitError(errorMessage(err, "Unable to create the stock transfer."));
      if (err instanceof IpcError && err.fields) {
        for (const [k, msg] of Object.entries(err.fields)) {
          setError(k as keyof StockTransferFormValues, {
            type: "server",
            message: msg,
          });
        }
      }
    }
  }

  function selectedName(itemId: string): string {
    if (!itemId) return "Select item…";
    return pickedNames[itemId] ?? itemId;
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>New stock transfer</DialogTitle>
          <DialogDescription>
            Stock leaves the source godown and enters the destination godown at
            the same weighted average cost.
          </DialogDescription>
        </DialogHeader>

        {submitError && (
          <div
            role="alert"
            className="rounded-md border border-destructive p-3 text-sm text-destructive"
          >
            {submitError}
          </div>
        )}

        <form
          noValidate
          onSubmit={(e) => {
            void handleSubmit(onSubmit)(e);
          }}
          className="space-y-4"
        >
          <div>
            <label htmlFor="trf_date" className="block text-sm font-medium">
              Transfer date *
            </label>
            <FormDatePickerInput
              id="trf_date"
              className="mt-1 w-full"
              control={control}
              name="transfer_date"
            />
            {errors.transfer_date && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.transfer_date.message}
              </p>
            )}
          </div>

          <div className="grid gap-4 sm:grid-cols-2">
            <div>
              <label
                htmlFor="trf_from"
                className="block text-sm font-medium"
              >
                From godown *
              </label>
              <select
                id="trf_from"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("from_warehouse_id")}
              >
                <option value="">Select source godown</option>
                {godowns.map((wh) => (
                  <option key={wh.id} value={wh.id}>
                    {wh.name}
                  </option>
                ))}
              </select>
              {errors.from_warehouse_id && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.from_warehouse_id.message}
                </p>
              )}
            </div>

            <div>
              <label htmlFor="trf_to" className="block text-sm font-medium">
                To godown *
              </label>
              <select
                id="trf_to"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("to_warehouse_id")}
              >
                <option value="">Select destination godown</option>
                {godowns.map((wh) => (
                  <option key={wh.id} value={wh.id}>
                    {wh.name}
                  </option>
                ))}
              </select>
              {errors.to_warehouse_id && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.to_warehouse_id.message}
                </p>
              )}
            </div>
          </div>

          <div>
            <label htmlFor="trf_notes" className="block text-sm font-medium">
              Notes
            </label>
            <textarea
              id="trf_notes"
              rows={2}
              maxLength={500}
              className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("notes")}
            />
            {errors.notes && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.notes.message}
              </p>
            )}
          </div>

          <div className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="m-0 text-base font-semibold">Items</h2>
              <button
                type="button"
                onClick={() => append(emptyLine())}
                className="min-h-11 min-w-11 rounded-md border border-border px-3 text-sm font-medium"
              >
                + Add line
              </button>
            </div>

            {errors.lines?.root && (
              <p role="alert" className="text-sm text-destructive">
                {errors.lines.root.message}
              </p>
            )}

            {fields.map((field, idx) => {
              const itemId = watchedLines[idx]?.item_id ?? "";
              const lineErrors = errors.lines?.[idx];
              return (
                <div
                  key={field.id}
                  className="space-y-2 rounded-md border border-border p-3"
                >
                  <div className="grid gap-3 sm:grid-cols-12">
                    <div className="sm:col-span-7">
                      <label className="block text-xs font-medium">
                        Item #{idx + 1} *
                      </label>
                      <button
                        type="button"
                        onClick={() =>
                          setPickingIndex((prev) => (prev === idx ? null : idx))
                        }
                        className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-left text-sm"
                      >
                        {selectedName(itemId)}
                      </button>
                      {lineErrors?.item_id && (
                        <p
                          role="alert"
                          className="mt-1 text-xs text-destructive"
                        >
                          {lineErrors.item_id.message}
                        </p>
                      )}
                    </div>

                    <div className="sm:col-span-3">
                      <label
                        htmlFor={`trf_qty_${idx}`}
                        className="block text-xs font-medium"
                      >
                        Quantity *
                      </label>
                      <input
                        id={`trf_qty_${idx}`}
                        type="text"
                        inputMode="decimal"
                        placeholder="1"
                        className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                        {...register(`lines.${idx}.quantity`)}
                      />
                      {lineErrors?.quantity && (
                        <p
                          role="alert"
                          className="mt-1 text-xs text-destructive"
                        >
                          {lineErrors.quantity.message}
                        </p>
                      )}
                    </div>

                    <div className="flex items-end sm:col-span-2">
                      <button
                        type="button"
                        disabled={fields.length <= 1}
                        onClick={() => remove(idx)}
                        aria-label={`Remove item ${idx + 1}`}
                        className="min-h-11 w-full rounded-md border border-border px-2 text-xs text-destructive disabled:opacity-40"
                      >
                        <Trash2 aria-hidden="true" className="mx-auto size-4" />
                      </button>
                    </div>
                  </div>

                  {pickingIndex === idx && (
                    <ItemPicker
                      selectedItemId={itemId}
                      onSelect={(item: ItemDto) => {
                        if (!item.track_stock) {
                          setSubmitError(
                            "Only stock-tracked items can be transferred.",
                          );
                          return;
                        }
                        setSubmitError(null);
                        setPickedNames((prev) => ({
                          ...prev,
                          [item.id]: `${item.name} (${item.unit_code})`,
                        }));
                        setValue(`lines.${idx}.item_id`, item.id, {
                          shouldValidate: true,
                        });
                        if (!getValues(`lines.${idx}.quantity`)?.trim()) {
                          setValue(`lines.${idx}.quantity`, "1", {
                            shouldValidate: true,
                          });
                        }
                        setPickingIndex(null);
                      }}
                    />
                  )}
                </div>
              );
            })}
          </div>

          <div className="flex flex-wrap justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => handleOpenChange(false)}
              className="min-h-11 min-w-11 rounded-md border border-border px-4"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={isSubmitting || createMutation.isPending}
              className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-primary-foreground"
            >
              {createMutation.isPending ? "Posting…" : "Post transfer"}
            </button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}

type TransferDetailDialogProps = {
  transferId: string;
  onOpenChange: (open: boolean) => void;
  onError: (message: string | null) => void;
  onCancelled: (message: string) => void;
};

function TransferDetailDialog({
  transferId,
  onOpenChange,
  onError,
  onCancelled,
}: TransferDetailDialogProps) {
  const qc = useQueryClient();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const cancelMutation = useCancelStockTransfer(scope);

  const [cancelOpen, setCancelOpen] = useState(false);
  const [cancelReason, setCancelReason] = useState("");
  const [submitError, setSubmitError] = useState<string | null>(null);

  const detailQuery = useQuery({
    queryKey: scope
      ? [...inventoryKeys.detail(scope, transferId), "transfer"]
      : ["inventory", "transfer", "disabled"],
    queryFn: () => unwrapCommand(commands.getStockTransfer(transferId)),
    enabled: scope !== null,
  });

  const transfer = detailQuery.data;
  const isCancelled = transfer?.status === "cancelled";

  async function submitCancel() {
    if (!transfer || !cancelReason.trim()) return;
    setSubmitError(null);
    onError(null);
    try {
      const cancelled = await cancelMutation.mutateAsync({
        id: transfer.id,
        reason: cancelReason.trim(),
      });
      setCancelOpen(false);
      setCancelReason("");
      setSubmitError(null);
      onCancelled(`Transfer ${cancelled.transfer_no} cancelled.`);
      void qc.setQueryData(
        scope
          ? [...inventoryKeys.detail(scope, transferId), "transfer"]
          : ["inventory", "transfer", "disabled"],
        cancelled,
      );
    } catch (err: unknown) {
      setSubmitError(
        errorMessage(err, "Unable to cancel the stock transfer."),
      );
    }
  }

  return (
    <Dialog open onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-3xl">
        <DialogHeader className="no-print">
          <DialogTitle>
            {transfer ? `Transfer ${transfer.transfer_no}` : "Stock transfer"}
          </DialogTitle>
          <DialogDescription>
            Review the transfer, print a delivery note, or cancel it with a
            recorded reason.
          </DialogDescription>
        </DialogHeader>

        {detailQuery.isPending ? (
          <p role="status">Loading transfer…</p>
        ) : detailQuery.isError || !transfer ? (
          <div role="alert" className="diagnostic">
            <p>Unable to load this stock transfer.</p>
            <button
              type="button"
              onClick={() => {
                void detailQuery.refetch();
              }}
            >
              Retry
            </button>
          </div>
        ) : (
          <>
            <div className="no-print flex flex-wrap gap-2 border-b border-border pb-3">
              <Button
                type="button"
                variant="outline"
                onClick={() => window.print()}
                className="min-h-11 min-w-11"
              >
                <Printer aria-hidden="true" className="size-4" />
                Print
              </Button>
              {!isCancelled && (
                <Button
                  type="button"
                  variant="destructive"
                  onClick={() => {
                    setSubmitError(null);
                    setCancelOpen(true);
                  }}
                  className="min-h-11 min-w-11"
                >
                  Cancel transfer
                </Button>
              )}
            </div>

            {submitError && (
              <p
                role="alert"
                className="no-print rounded border border-destructive p-2 text-xs text-destructive"
              >
                {submitError}
              </p>
            )}

            {cancelOpen && (
              <div className="no-print space-y-2 rounded-md border border-destructive p-3">
                <label
                  htmlFor="trf_cancel_reason"
                  className="block text-sm font-medium"
                >
                  Cancellation reason *
                </label>
                <input
                  id="trf_cancel_reason"
                  type="text"
                  value={cancelReason}
                  onChange={(e) => setCancelReason(e.target.value)}
                  className="min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                />
                <div className="flex flex-wrap justify-end gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      setCancelOpen(false);
                      setCancelReason("");
                    }}
                    className="min-h-11 min-w-11 rounded-md border border-border px-4"
                  >
                    Keep transfer
                  </button>
                  <button
                    type="button"
                    disabled={!cancelReason.trim() || cancelMutation.isPending}
                    onClick={() => {
                      void submitCancel();
                    }}
                    className="min-h-11 min-w-11 rounded-md bg-destructive px-4 text-destructive-foreground disabled:opacity-50"
                  >
                    {cancelMutation.isPending
                      ? "Cancelling…"
                      : "Confirm cancel"}
                  </button>
                </div>
              </div>
            )}

            <div className="invoice-print-sheet rounded-lg border border-border bg-white p-5 text-slate-900">
              <div className="flex flex-wrap justify-between gap-4 border-b border-slate-200 pb-3">
                <div>
                  <h2 className="m-0 text-base font-bold text-[#0F5E7A]">
                    STOCK TRANSFER NOTE
                  </h2>
                  <p className="m-0 text-xs">
                    Transfer {transfer.transfer_no} ·{" "}
                    {formatDate(transfer.transfer_date)}
                  </p>
                </div>
                <div className="text-right text-xs">
                  <div>
                    From: <strong>{transfer.from_warehouse_name}</strong>
                  </div>
                  <div>
                    To: <strong>{transfer.to_warehouse_name}</strong>
                  </div>
                  <div>Status: {statusLabel(transfer.status)}</div>
                </div>
              </div>

              <table className="mt-3 w-full border-collapse text-left text-xs">
                <thead>
                  <tr className="border-b border-slate-300 bg-slate-100">
                    <th className="p-1.5">#</th>
                    <th className="p-1.5">Item</th>
                    <th className="p-1.5 text-right">Quantity</th>
                  </tr>
                </thead>
                <tbody>
                  {transfer.lines.map((line) => (
                    <tr key={line.id} className="border-b border-slate-200">
                      <td className="p-1.5">{line.line_no}</td>
                      <td className="p-1.5">{line.item_name_snapshot}</td>
                      <td className="p-1.5 text-right font-mono">
                        {line.quantity} {line.unit_code_snapshot}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>

              {transfer.notes && (
                <p className="mt-3 text-xs">
                  <strong>Notes:</strong> {transfer.notes}
                </p>
              )}
              {transfer.cancel_reason && (
                <p className="mt-2 text-xs text-red-700">
                  <strong>Cancelled:</strong> {transfer.cancel_reason}
                  {transfer.cancelled_at
                    ? ` (${formatDate(transfer.cancelled_at.slice(0, 10))})`
                    : ""}
                </p>
              )}
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
