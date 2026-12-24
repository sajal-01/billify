// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useCreateStockAdjustment,
  useItemBatches,
  useSetOpeningStock,
} from "@/features/inventory/api/inventory-api";
import {
  ADJUSTMENT_REASON_PRESETS,
  openingStockSchema,
  stockAdjustmentSchema,
  type OpeningStockFormValues,
  type StockAdjustmentFormValues,
} from "@/features/inventory/schemas/inventory-schema";
import type {
  StockMutationResult,
  StockSummaryItemDto,
} from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export type StockAdjustmentDialogProps = {
  open: boolean;
  mode: "adjustment" | "opening";
  item: StockSummaryItemDto | null;
  onOpenChange: (open: boolean) => void;
  onSuccess: (result: StockMutationResult) => void;
};

export function StockAdjustmentDialog({
  open,
  mode,
  item,
  onOpenChange,
  onSuccess,
}: StockAdjustmentDialogProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const adjustMutation = useCreateStockAdjustment(scope);
  const openingMutation = useSetOpeningStock(scope);
  const [submitError, setSubmitError] = useState<string | null>(null);

  const adjustForm = useForm<StockAdjustmentFormValues>({
    resolver: zodResolver(stockAdjustmentSchema),
    defaultValues: {
      item_id: item?.item_id ?? "",
      warehouse_id: item?.warehouse_id ?? "",
      movement_date: todayISO(),
      direction: "in",
      quantity: "",
      unit_cost: "",
      reason: "Count correction",
      batch_no: "",
      serial_no: "",
      expiry_date: "",
    },
  });

  const openingForm = useForm<OpeningStockFormValues>({
    resolver: zodResolver(openingStockSchema),
    defaultValues: {
      item_id: item?.item_id ?? "",
      warehouse_id: item?.warehouse_id ?? "",
      as_of_date: todayISO(),
      quantity: "",
      unit_cost: "",
      notes: "Opening stock balance",
      batch_no: "",
      serial_no: "",
      expiry_date: "",
    },
  });

  const adjustDirection = useWatch({
    control: adjustForm.control,
    name: "direction",
  });

  useEffect(() => {
    if (!open || !item) return;
    adjustForm.reset({
      item_id: item.item_id,
      warehouse_id: item.warehouse_id,
      movement_date: todayISO(),
      direction: "in",
      quantity: "",
      unit_cost: item.wac_cost !== "0.00" ? item.wac_cost : "",
      reason: "Count correction",
      batch_no: "",
      serial_no: "",
      expiry_date: "",
    });
    openingForm.reset({
      item_id: item.item_id,
      warehouse_id: item.warehouse_id,
      as_of_date: todayISO(),
      quantity: "",
      unit_cost: "",
      notes: "Opening stock balance",
      batch_no: "",
      serial_no: "",
      expiry_date: "",
    });
  }, [open, item, adjustForm, openingForm]);

  function handleOpenChange(nextOpen: boolean) {
    if (!nextOpen) {
      setSubmitError(null);
    }
    onOpenChange(nextOpen);
  }

  async function onSubmitAdjustment(values: StockAdjustmentFormValues) {
    setSubmitError(null);
    try {
      const res = await adjustMutation.mutateAsync({
        item_id: values.item_id,
        warehouse_id: values.warehouse_id || null,
        movement_date: values.movement_date,
        direction: values.direction,
        quantity: values.quantity.trim(),
        unit_cost: values.unit_cost?.trim() ? values.unit_cost.trim() : null,
        reason: values.reason.trim(),
        batch_no: values.batch_no?.trim() ? values.batch_no.trim() : null,
        serial_no: values.serial_no?.trim() ? values.serial_no.trim() : null,
        expiry_date: values.expiry_date?.trim()
          ? values.expiry_date.trim()
          : null,
        idempotency_key: null,
      });
      onSuccess(res);
      onOpenChange(false);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [k, v] of Object.entries(err.fields)) {
            adjustForm.setError(k as keyof StockAdjustmentFormValues, {
              type: "server",
              message: v,
            });
          }
        }
      } else {
        setSubmitError("Unable to record stock adjustment.");
      }
    }
  }

  async function onSubmitOpening(values: OpeningStockFormValues) {
    setSubmitError(null);
    try {
      const res = await openingMutation.mutateAsync({
        item_id: values.item_id,
        warehouse_id: values.warehouse_id || null,
        as_of_date: values.as_of_date,
        quantity: values.quantity.trim(),
        unit_cost: values.unit_cost?.trim() ? values.unit_cost.trim() : null,
        notes: values.notes?.trim() ? values.notes.trim() : null,
        batch_no: values.batch_no?.trim() ? values.batch_no.trim() : null,
        serial_no: values.serial_no?.trim() ? values.serial_no.trim() : null,
        expiry_date: values.expiry_date?.trim()
          ? values.expiry_date.trim()
          : null,
        idempotency_key: null,
      });
      onSuccess(res);
      onOpenChange(false);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [k, v] of Object.entries(err.fields)) {
            openingForm.setError(k as keyof OpeningStockFormValues, {
              type: "server",
              message: v,
            });
          }
        }
      } else {
        setSubmitError("Unable to set opening stock.");
      }
    }
  }

  const showBatch = item?.track_batch ?? false;
  const showSerial = item?.track_serial ?? false;
  const showExpiry = item?.has_expiry ?? false;

  // Known batches for this item, so an adjustment can reuse one instead of
  // retyping its number.
  const batchesQuery = useItemBatches(
    scope,
    {
      item_id: item?.item_id ?? null,
      warehouse_id: item?.warehouse_id ?? null,
      search: null,
      include_empty: true,
      limit: 100,
      offset: 0,
    },
  );
  const knownBatches = showBatch ? (batchesQuery.data?.batches ?? []) : [];

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {mode === "opening" ? "Set Opening Stock" : "Adjust Stock"}
          </DialogTitle>
          <DialogDescription>
            {item
              ? `${item.item_name} (${item.unit_code}) · Current on-hand: ${item.current_stock} ${item.unit_code}`
              : "Record an append-only inventory movement."}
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

        {mode === "adjustment" ? (
          <form
            noValidate
            onSubmit={(e) => {
              void adjustForm.handleSubmit(onSubmitAdjustment)(e);
            }}
            className="space-y-4"
          >
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="adj_direction"
                  className="block text-sm font-medium"
                >
                  Direction *
                </label>
                <select
                  id="adj_direction"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...adjustForm.register("direction")}
                >
                  <option value="in">Stock In (+ Add)</option>
                  <option value="out">Stock Out (- Reduce)</option>
                </select>
              </div>
              <div>
                <label htmlFor="adj_date" className="block text-sm font-medium">
                  Date *
                </label>
                <FormDatePickerInput
                  id="adj_date"
                  className="mt-1 w-full"
                  control={adjustForm.control}
                  name="movement_date"
                />
                {adjustForm.formState.errors.movement_date && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {adjustForm.formState.errors.movement_date.message}
                  </p>
                )}
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="adj_qty" className="block text-sm font-medium">
                  Quantity ({item?.unit_code ?? "Units"}) *
                </label>
                <input
                  id="adj_qty"
                  type="text"
                  inputMode="decimal"
                  placeholder="e.g. 5 or 2.5"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...adjustForm.register("quantity")}
                />
                {adjustForm.formState.errors.quantity && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {adjustForm.formState.errors.quantity.message}
                  </p>
                )}
              </div>

              {adjustDirection === "in" && (
                <div>
                  <label
                    htmlFor="adj_cost"
                    className="block text-sm font-medium"
                  >
                    Unit cost (INR, optional)
                  </label>
                  <input
                    id="adj_cost"
                    type="text"
                    inputMode="decimal"
                    placeholder={item?.wac_cost ?? "0.00"}
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                    {...adjustForm.register("unit_cost")}
                  />
                  {adjustForm.formState.errors.unit_cost && (
                    <p role="alert" className="mt-1 text-sm text-destructive">
                      {adjustForm.formState.errors.unit_cost.message}
                    </p>
                  )}
                </div>
              )}
            </div>

            <div>
              <label htmlFor="adj_reason" className="block text-sm font-medium">
                Reason *
              </label>
              <div className="mt-1 flex flex-wrap gap-2">
                {ADJUSTMENT_REASON_PRESETS.map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    onClick={() =>
                      adjustForm.setValue("reason", preset, {
                        shouldValidate: true,
                      })
                    }
                    className="min-h-9 rounded-md border border-border px-2.5 text-xs hover:bg-muted"
                  >
                    {preset}
                  </button>
                ))}
              </div>
              <input
                id="adj_reason"
                type="text"
                className="mt-2 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...adjustForm.register("reason")}
              />
              {adjustForm.formState.errors.reason && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {adjustForm.formState.errors.reason.message}
                </p>
              )}
            </div>

            {(showBatch || showSerial || showExpiry) && (
              <div className="grid gap-4 sm:grid-cols-3">
                {showBatch && (
                  <div>
                    <label
                      htmlFor="adj_batch"
                      className="block text-sm font-medium"
                    >
                      Batch no.
                    </label>
                    <input
                      id="adj_batch"
                      type="text"
                      list="adj_batch_options"
                      className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      {...adjustForm.register("batch_no")}
                    />
                    <datalist id="adj_batch_options">
                      {knownBatches.map((batch) => (
                        <option key={batch.id} value={batch.batch_no}>
                          {batch.quantity} in stock
                          {batch.expiry_date
                            ? ` · expires ${batch.expiry_date}`
                            : ""}
                        </option>
                      ))}
                    </datalist>
                  </div>
                )}
                {showSerial && (
                  <div>
                    <label
                      htmlFor="adj_serial"
                      className="block text-sm font-medium"
                    >
                      Serial no.
                    </label>
                    <input
                      id="adj_serial"
                      type="text"
                      className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      {...adjustForm.register("serial_no")}
                    />
                  </div>
                )}
                {showExpiry && (
                  <div>
                    <label
                      htmlFor="adj_expiry"
                      className="block text-sm font-medium"
                    >
                      Expiry date
                    </label>
                    <FormDatePickerInput
                      id="adj_expiry"
                      className="mt-1 w-full"
                      control={adjustForm.control}
                      name="expiry_date"
                    />
                  </div>
                )}
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => handleOpenChange(false)}
                className="min-h-11 min-w-11 rounded-md border border-border px-4"
              >
                Cancel
              </button>
              <button
                aria-busy={adjustMutation.isPending}
                type="submit"
                disabled={
                  adjustForm.formState.isSubmitting || adjustMutation.isPending
                }
                className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-primary-foreground"
              >
                {adjustMutation.isPending ? "Saving…" : "Save adjustment"}
              </button>
            </div>
          </form>
        ) : (
          <form
            noValidate
            onSubmit={(e) => {
              void openingForm.handleSubmit(onSubmitOpening)(e);
            }}
            className="space-y-4"
          >
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="op_date" className="block text-sm font-medium">
                  As-of date *
                </label>
                <FormDatePickerInput
                  id="op_date"
                  className="mt-1 w-full"
                  control={openingForm.control}
                  name="as_of_date"
                />
                {openingForm.formState.errors.as_of_date && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {openingForm.formState.errors.as_of_date.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="op_qty" className="block text-sm font-medium">
                  Opening quantity ({item?.unit_code ?? "Units"}) *
                </label>
                <input
                  id="op_qty"
                  type="text"
                  inputMode="decimal"
                  placeholder="e.g. 25"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...openingForm.register("quantity")}
                />
                {openingForm.formState.errors.quantity && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {openingForm.formState.errors.quantity.message}
                  </p>
                )}
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="op_cost" className="block text-sm font-medium">
                  Unit cost (INR, defaults to purchase price)
                </label>
                <input
                  id="op_cost"
                  type="text"
                  inputMode="decimal"
                  placeholder="0.00"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...openingForm.register("unit_cost")}
                />
                {openingForm.formState.errors.unit_cost && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {openingForm.formState.errors.unit_cost.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="op_notes" className="block text-sm font-medium">
                  Notes
                </label>
                <input
                  id="op_notes"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...openingForm.register("notes")}
                />
              </div>
            </div>

            {(showBatch || showSerial || showExpiry) && (
              <div className="grid gap-4 sm:grid-cols-3">
                {showBatch && (
                  <div>
                    <label
                      htmlFor="op_batch"
                      className="block text-sm font-medium"
                    >
                      Batch no.
                    </label>
                    <input
                      id="op_batch"
                      type="text"
                      className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      {...openingForm.register("batch_no")}
                    />
                  </div>
                )}
                {showSerial && (
                  <div>
                    <label
                      htmlFor="op_serial"
                      className="block text-sm font-medium"
                    >
                      Serial no.
                    </label>
                    <input
                      id="op_serial"
                      type="text"
                      className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      {...openingForm.register("serial_no")}
                    />
                  </div>
                )}
                {showExpiry && (
                  <div>
                    <label
                      htmlFor="op_expiry"
                      className="block text-sm font-medium"
                    >
                      Expiry date
                    </label>
                    <FormDatePickerInput
                      id="op_expiry"
                      className="mt-1 w-full"
                      control={openingForm.control}
                      name="expiry_date"
                    />
                  </div>
                )}
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => handleOpenChange(false)}
                className="min-h-11 min-w-11 rounded-md border border-border px-4"
              >
                Cancel
              </button>
              <button
                aria-busy={openingMutation.isPending}
                type="submit"
                disabled={
                  openingForm.formState.isSubmitting ||
                  openingMutation.isPending
                }
                className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-primary-foreground"
              >
                {openingMutation.isPending ? "Saving…" : "Save opening stock"}
              </button>
            </div>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
