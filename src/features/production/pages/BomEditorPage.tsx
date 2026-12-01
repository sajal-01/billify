// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { Link, useNavigate, useParams } from "react-router";
import { ItemPicker } from "@/components/common/ItemPicker";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import {
  useBomDetail,
  useCreateBom,
  useUpdateBom,
} from "@/features/production/api/production-api";
import {
  bomFormSchema,
  bpsToPercentString,
  percentStringToBps,
  type BomFormValues,
} from "@/features/production/schemas/production-schema";
import type { ItemDto } from "@/types/generated/bindings";

export function BomEditorPage() {
  const { bomId } = useParams<{ bomId: string }>();
  const isEditing = Boolean(bomId);
  const navigate = useNavigate();

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const bomQuery = useBomDetail(scope, bomId);
  const itemsQuery = useItemsList(scope, {
    search: "",
    itemType: "goods",
    activeFilter: "active",
    lowStockOnly: false,
    sortBy: "name",
    sortDir: "asc",
    limit: 500,
    offset: 0,
  });
  const createBom = useCreateBom(scope);
  const updateBom = useUpdateBom(scope);

  const [pickingFinished, setPickingFinished] = useState(false);
  const [pickingCompIdx, setPickingCompIdx] = useState<number | null>(null);
  const [pickedNames, setPickedNames] = useState<Record<string, string>>({});
  const [submitError, setSubmitError] = useState<string | null>(null);

  const {
    register,
    control,
    handleSubmit,
    reset,
    getValues,
    setValue,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<BomFormValues>({
    resolver: zodResolver(bomFormSchema),
    defaultValues: {
      finished_item_id: "",
      notes: "",
      components: [{ component_item_id: "", qty: "", scrap_pct: "" }],
    },
  });

  const { fields, append, remove } = useFieldArray({
    control,
    name: "components",
  });

  const finishedItemId = useWatch({ control, name: "finished_item_id" }) ?? "";
  const watchedComponents = useWatch({ control, name: "components" }) ?? [];

  useEffect(() => {
    if (!bomQuery.data) return;
    const b = bomQuery.data;
    reset({
      finished_item_id: b.finished_item_id,
      notes: b.notes ?? "",
      components: b.components.map((c) => ({
        component_item_id: c.component_item_id,
        qty: c.qty,
        scrap_pct: bpsToPercentString(c.scrap_bp),
      })),
    });
  }, [bomQuery.data, reset]);

  const itemLookup = new Map<string, ItemDto>();
  for (const it of itemsQuery.data?.items ?? []) {
    itemLookup.set(it.id, it);
  }

  function resolveItemName(id: string): string {
    if (!id) return "Select item…";
    if (pickedNames[id]) return pickedNames[id];
    const fromCatalog = itemLookup.get(id);
    if (fromCatalog) return `${fromCatalog.name} (${fromCatalog.unit_code})`;
    if (bomQuery.data?.finished_item_id === id) {
      return `${bomQuery.data.finished_item_name} (${bomQuery.data.finished_unit_code})`;
    }
    const fromBomComp = bomQuery.data?.components.find(
      (c) => c.component_item_id === id,
    );
    if (fromBomComp) {
      return `${fromBomComp.component_item_name} (${fromBomComp.unit_code})`;
    }
    return id;
  }

  async function onSubmit(values: BomFormValues) {
    setSubmitError(null);
    const payload = {
      finished_item_id: values.finished_item_id.trim(),
      notes: values.notes?.trim() ? values.notes.trim() : null,
      components: values.components.map((c) => ({
        component_item_id: c.component_item_id.trim(),
        qty: c.qty.trim(),
        scrap_bp: percentStringToBps(c.scrap_pct),
      })),
    };

    try {
      if (isEditing && bomId) {
        await updateBom.mutateAsync({ id: bomId, input: payload });
      } else {
        await createBom.mutateAsync(payload);
      }
      void navigate("/production");
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [k, msg] of Object.entries(err.fields)) {
            setError(k as keyof BomFormValues, {
              type: "server",
              message: msg,
            });
          }
        }
      } else {
        setSubmitError("Unable to save BOM. Please try again.");
      }
    }
  }

  return (
    <section aria-label="BOM Editor" className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <Link to="/production" className="text-sm text-primary underline">
            ← Back to Production
          </Link>
          <h1 className="mt-1 mb-0">
            {isEditing
              ? `Edit BOM ${bomQuery.data ? `(v${bomQuery.data.version})` : ""}`
              : "New Bill of Materials"}
          </h1>
          <p className="m-0 text-sm text-muted-foreground">
            Single-level BOM mapping a finished item to raw components and
            scrap percentages.
          </p>
        </div>
      </div>

      {isEditing && bomQuery.data?.is_used && (
        <div
          role="status"
          className="rounded-md border border-amber-500 p-3 text-sm text-amber-600 dark:text-amber-400"
        >
          This BOM is referenced by existing production orders. Saving changes
          will create a new active version (v{bomQuery.data.version + 1}) while
          preserving v{bomQuery.data.version}.
        </div>
      )}

      {submitError && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {submitError}
        </div>
      )}

      {isEditing && bomQuery.isPending ? (
        <p role="status">Loading BOM details…</p>
      ) : isEditing && bomQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load BOM.</p>
          <button
            type="button"
            onClick={() => {
              void bomQuery.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : (
        <form
          noValidate
          onSubmit={(e) => {
            void handleSubmit(onSubmit)(e);
          }}
          className="space-y-4"
        >
          <div className="diagnostic space-y-4">
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label className="block text-sm font-medium">
                  Finished good *
                </label>
                <div className="mt-1 flex items-center gap-2">
                  <button
                    type="button"
                    disabled={isEditing}
                    onClick={() => {
                      setPickingCompIdx(null);
                      setPickingFinished((p) => !p);
                    }}
                    className="min-h-11 flex-1 rounded-md border border-input bg-background px-3 py-2 text-left text-sm"
                  >
                    {resolveItemName(finishedItemId)}
                  </button>
                </div>
                {errors.finished_item_id && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.finished_item_id.message}
                  </p>
                )}
              </div>

              <div>
                <label htmlFor="bom_notes" className="block text-sm font-medium">
                  BOM notes
                </label>
                <input
                  id="bom_notes"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("notes")}
                />
              </div>
            </div>

            {pickingFinished && (
              <div>
                <ItemPicker
                  selectedItemId={finishedItemId}
                  onSelect={(item) => {
                    if (item.is_service || !item.track_stock) {
                      setSubmitError(
                        "Finished good must be a stock-tracked non-service item.",
                      );
                      return;
                    }
                    setSubmitError(null);
                    setPickedNames((prev) => ({
                      ...prev,
                      [item.id]: `${item.name} (${item.unit_code})`,
                    }));
                    setValue("finished_item_id", item.id, {
                      shouldValidate: true,
                    });
                    setPickingFinished(false);
                  }}
                />
              </div>
            )}
          </div>

          <div className="diagnostic space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="m-0 text-base font-semibold">
                Raw Components (per 1 finished unit)
              </h2>
              <button
                type="button"
                onClick={() =>
                  append({ component_item_id: "", qty: "", scrap_pct: "" })
                }
                className="min-h-11 min-w-11 rounded-md border border-border px-3 text-sm font-medium"
              >
                + Add component
              </button>
            </div>

            {errors.components?.root && (
              <p role="alert" className="text-sm text-destructive">
                {errors.components.root.message}
              </p>
            )}

            <div className="space-y-3">
              {fields.map((field, idx) => {
                const compId = watchedComponents[idx]?.component_item_id ?? "";
                const lineErr = errors.components?.[idx];
                return (
                  <div
                    key={field.id}
                    className="space-y-2 rounded-md border border-border p-3"
                  >
                    <div className="grid gap-3 sm:grid-cols-12">
                      <div className="sm:col-span-6">
                        <label className="block text-xs font-medium">
                          Component #{idx + 1} *
                        </label>
                        <button
                          type="button"
                          onClick={() => {
                            setPickingFinished(false);
                            setPickingCompIdx((prev) =>
                              prev === idx ? null : idx,
                            );
                          }}
                          className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-left text-sm"
                        >
                          {resolveItemName(compId)}
                        </button>
                        {lineErr?.component_item_id && (
                          <p role="alert" className="mt-1 text-xs text-destructive">
                            {lineErr.component_item_id.message}
                          </p>
                        )}
                      </div>

                      <div className="sm:col-span-3">
                        <label
                          htmlFor={`comp_qty_${idx}`}
                          className="block text-xs font-medium"
                        >
                          Qty per unit *
                        </label>
                        <input
                          id={`comp_qty_${idx}`}
                          type="text"
                          inputMode="decimal"
                          placeholder="1"
                          className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                          {...register(`components.${idx}.qty`)}
                        />
                        {lineErr?.qty && (
                          <p role="alert" className="mt-1 text-xs text-destructive">
                            {lineErr.qty.message}
                          </p>
                        )}
                      </div>

                      <div className="sm:col-span-2">
                        <label
                          htmlFor={`comp_scrap_${idx}`}
                          className="block text-xs font-medium"
                        >
                          Scrap %
                        </label>
                        <input
                          id={`comp_scrap_${idx}`}
                          type="text"
                          inputMode="decimal"
                          placeholder="0"
                          className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                          {...register(`components.${idx}.scrap_pct`)}
                        />
                        {lineErr?.scrap_pct && (
                          <p role="alert" className="mt-1 text-xs text-destructive">
                            {lineErr.scrap_pct.message}
                          </p>
                        )}
                      </div>

                      <div className="flex items-end sm:col-span-1">
                        <button
                          type="button"
                          disabled={fields.length <= 1}
                          onClick={() => remove(idx)}
                          aria-label={`Remove component ${idx + 1}`}
                          className="min-h-11 w-full rounded-md border border-border px-2 text-xs text-destructive disabled:opacity-40"
                        >
                          Remove
                        </button>
                      </div>
                    </div>

                    {pickingCompIdx === idx && (
                      <ItemPicker
                        selectedItemId={compId}
                        onSelect={(item) => {
                          if (item.is_service || !item.track_stock) {
                            setSubmitError(
                              "Component must be a stock-tracked non-service item.",
                            );
                            return;
                          }
                          setSubmitError(null);
                          setPickedNames((prev) => ({
                            ...prev,
                            [item.id]: `${item.name} (${item.unit_code})`,
                          }));
                          setValue(
                            `components.${idx}.component_item_id`,
                            item.id,
                            { shouldValidate: true },
                          );
                          if (!getValues(`components.${idx}.qty`)?.trim()) {
                            setValue(`components.${idx}.qty`, "1", {
                              shouldValidate: true,
                            });
                          }
                          setPickingCompIdx(null);
                        }}
                      />
                    )}
                  </div>
                );
              })}
            </div>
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
                isSubmitting || createBom.isPending || updateBom.isPending
              }
              className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground"
            >
              {createBom.isPending || updateBom.isPending
                ? "Saving…"
                : isEditing
                  ? "Save BOM"
                  : "Create BOM"}
            </button>
          </div>
        </form>
      )}
    </section>
  );
}
