// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { Link, useNavigate, useParams } from "react-router";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useBomsList,
  useCreateProductionOrderDraft,
  useProductionOrderDetail,
  useUpdateProductionOrderDraft,
} from "@/features/production/api/production-api";
import { FeasibilityCalculatorPanel } from "@/features/production/components/FeasibilityCalculatorPanel";
import {
  productionOrderSchema,
  type ProductionOrderFormValues,
} from "@/features/production/schemas/production-schema";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function ProductionOrderEditorPage() {
  const { orderId } = useParams<{ orderId: string }>();
  const isEditing = Boolean(orderId);
  const navigate = useNavigate();

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const orderQuery = useProductionOrderDetail(scope, orderId);
  const bomsQuery = useBomsList(scope, {
    search: "",
    activeOnly: true,
    finishedItemId: "",
    limit: 200,
    offset: 0,
  });
  const createDraft = useCreateProductionOrderDraft(scope);
  const updateDraft = useUpdateProductionOrderDraft(scope);
  const [submitError, setSubmitError] = useState<string | null>(null);

  const activeBoms = bomsQuery.data?.items ?? [];

  const {
    register,
    control,
    handleSubmit,
    reset,
    setValue,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<ProductionOrderFormValues>({
    resolver: zodResolver(productionOrderSchema),
    defaultValues: {
      finished_item_id: "",
      bom_id: "",
      start_date: todayISO(),
      planned_qty: "",
      labour_cost: "",
      overhead_cost: "",
      notes: "",
    },
  });

  useEffect(() => {
    if (!orderQuery.data) return;
    const o = orderQuery.data;
    reset({
      finished_item_id: o.finished_item_id,
      bom_id: o.bom_id,
      start_date: o.start_date,
      planned_qty: o.planned_qty,
      labour_cost: o.labour_cost,
      overhead_cost: o.overhead_cost,
      notes: o.notes ?? "",
    });
  }, [orderQuery.data, reset]);

  const watchedFinishedId =
    useWatch({ control, name: "finished_item_id" }) ?? "";
  const watchedQty = (useWatch({ control, name: "planned_qty" }) ?? "").trim() || "1";

  const selectedFinishedId =
    watchedFinishedId || activeBoms[0]?.finished_item_id || "";
  const matchedBom = activeBoms.find(
    (b) => b.finished_item_id === selectedFinishedId,
  );

  async function onSubmit(values: ProductionOrderFormValues) {
    if (!financialYearId) return;
    setSubmitError(null);
    const finId = values.finished_item_id.trim() || selectedFinishedId;
    const bomId = values.bom_id?.trim() || matchedBom?.id || null;

    const payload = {
      finished_item_id: finId,
      bom_id: bomId,
      series_id: null,
      financial_year_id: financialYearId,
      planned_qty: values.planned_qty.trim(),
      start_date: values.start_date.trim(),
      labour_cost: values.labour_cost.trim() || "0.00",
      overhead_cost: values.overhead_cost.trim() || "0.00",
      notes: values.notes?.trim() ? values.notes.trim() : null,
      idempotency_key: null,
    };

    try {
      const saved =
        isEditing && orderId
          ? await updateDraft.mutateAsync({ id: orderId, input: payload })
          : await createDraft.mutateAsync(payload);
      void navigate(`/production/orders/${saved.id}`);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [k, msg] of Object.entries(err.fields)) {
            setError(k as keyof ProductionOrderFormValues, {
              type: "server",
              message: msg,
            });
          }
        }
      } else {
        setSubmitError("Unable to save production order.");
      }
    }
  }

  return (
    <section aria-label="Production Order Editor" className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <Link to="/production" className="text-sm text-primary underline">
            ← Back to Production
          </Link>
          <h1 className="mt-1 mb-0">
            {isEditing ? "Edit Production Order Draft" : "New Production Order"}
          </h1>
          <p className="m-0 text-sm text-muted-foreground">
            Plan finished goods manufacturing using an active single-level BOM.
          </p>
        </div>
      </div>

      {submitError && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {submitError}
        </div>
      )}

      {isEditing && orderQuery.isPending ? (
        <p role="status">Loading order…</p>
      ) : (
        <div className="grid gap-4 xl:grid-cols-12">
          <form
            noValidate
            onSubmit={(e) => {
              void handleSubmit(onSubmit)(e);
            }}
            className="diagnostic min-w-0 space-y-4 xl:col-span-5"
          >
            <div>
              <label
                htmlFor="po_finished_item"
                className="block text-sm font-medium"
              >
                Finished item (active BOM) *
              </label>
              <select
                id="po_finished_item"
                value={selectedFinishedId}
                onChange={(e) => {
                  const nextId = e.target.value;
                  const bom = activeBoms.find(
                    (b) => b.finished_item_id === nextId,
                  );
                  setValue("finished_item_id", nextId, {
                    shouldValidate: true,
                  });
                  setValue("bom_id", bom?.id ?? "");
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                {activeBoms.length === 0 ? (
                  <option value="">No active BOMs — create one first</option>
                ) : (
                  activeBoms.map((b) => (
                    <option key={b.id} value={b.finished_item_id}>
                      {b.finished_item_name} (v{b.version})
                    </option>
                  ))
                )}
              </select>
              {errors.finished_item_id && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.finished_item_id.message}
                </p>
              )}
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="po_planned_qty"
                  className="block text-sm font-medium"
                >
                  Planned quantity{" "}
                  {matchedBom ? `(${matchedBom.finished_unit_code})` : ""} *
                </label>
                <input
                  id="po_planned_qty"
                  type="text"
                  inputMode="decimal"
                  placeholder="1"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("planned_qty")}
                />
                {errors.planned_qty && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.planned_qty.message}
                  </p>
                )}
              </div>

              <div>
                <label
                  htmlFor="po_start_date"
                  className="block text-sm font-medium"
                >
                  Start date *
                </label>
                <input
                  id="po_start_date"
                  type="date"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("start_date")}
                />
                {errors.start_date && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.start_date.message}
                  </p>
                )}
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="po_labour_cost"
                  className="block text-sm font-medium"
                >
                  Labour cost (INR)
                </label>
                <input
                  id="po_labour_cost"
                  type="text"
                  inputMode="decimal"
                  placeholder="0.00"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("labour_cost")}
                />
                {errors.labour_cost && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.labour_cost.message}
                  </p>
                )}
              </div>

              <div>
                <label
                  htmlFor="po_overhead_cost"
                  className="block text-sm font-medium"
                >
                  Overhead cost (INR)
                </label>
                <input
                  id="po_overhead_cost"
                  type="text"
                  inputMode="decimal"
                  placeholder="0.00"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("overhead_cost")}
                />
                {errors.overhead_cost && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.overhead_cost.message}
                  </p>
                )}
              </div>
            </div>

            <div>
              <label htmlFor="po_notes" className="block text-sm font-medium">
                Notes
              </label>
              <textarea
                id="po_notes"
                rows={2}
                className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("notes")}
              />
            </div>

            <div className="flex flex-wrap justify-end gap-2">
              <Link
                to="/production"
                className="inline-flex min-h-11 min-w-11 items-center rounded-md border border-border px-4 text-sm"
              >
                Cancel
              </Link>
              <button
                type="submit"
                disabled={
                  isSubmitting ||
                  createDraft.isPending ||
                  updateDraft.isPending ||
                  !selectedFinishedId
                }
                className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground"
              >
                {createDraft.isPending || updateDraft.isPending
                  ? "Saving…"
                  : "Save draft order"}
              </button>
            </div>
          </form>

          <div className="min-w-0 xl:col-span-7">
            <FeasibilityCalculatorPanel
              fixedFinishedItemId={selectedFinishedId}
              fixedQty={watchedQty}
            />
          </div>
        </div>
      )}
    </section>
  );
}
