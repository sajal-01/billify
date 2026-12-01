// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { SelectWithAddNew } from "@/components";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useCreateItem,
  useTaxRatesList,
  useUnitsList,
  useUpdateItem,
} from "@/features/catalog/api/catalog-api";
import { HsnPicker } from "@/features/catalog/components/HsnPicker";
import { UnitManagerDialog } from "@/features/catalog/components/UnitManagerDialog";
import {
  itemFormSchema,
  type ItemFormValues,
} from "@/features/catalog/schemas/item-schema";
import type { ItemDto, ItemInput } from "@/types/generated/bindings";

export type ItemFormProps = {
  initialItem?: ItemDto;
  onSuccess: (item: ItemDto) => void;
  onCancel?: () => void;
};

function toItemInput(data: ItemFormValues): ItemInput {
  return {
    name: data.name.trim(),
    sku: data.sku?.trim() ? data.sku.trim() : null,
    hsn_sac_id: data.hsn_sac_id?.trim() ? data.hsn_sac_id.trim() : null,
    unit_code: data.unit_code.trim().toUpperCase(),
    tax_rate_id: data.tax_rate_id?.trim() ? data.tax_rate_id.trim() : null,
    sale_price: data.sale_price.trim() || "0.00",
    purchase_price: data.purchase_price.trim() || "0.00",
    is_service: data.is_service,
    track_stock: data.is_service ? false : data.track_stock,
    reorder_level: data.reorder_level ?? 0,
    tax_inclusive: data.tax_inclusive,
  };
}

export function ItemForm({ initialItem, onSuccess, onCancel }: ItemFormProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const unitsQuery = useUnitsList(true);
  const taxRatesQuery = useTaxRatesList();
  const createItem = useCreateItem(scope);
  const updateItem = useUpdateItem(scope);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [unitManagerOpen, setUnitManagerOpen] = useState(false);

  const {
    register,
    handleSubmit,
    control,
    getValues,
    setValue,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<ItemFormValues>({
    resolver: zodResolver(itemFormSchema),
    defaultValues: initialItem
      ? {
          name: initialItem.name,
          sku: initialItem.sku ?? "",
          hsn_sac_id: initialItem.hsn_sac_id ?? "",
          unit_code: initialItem.unit_code,
          tax_rate_id: initialItem.tax_rate_id ?? "",
          sale_price: initialItem.sale_price,
          purchase_price: initialItem.purchase_price,
          is_service: initialItem.is_service,
          track_stock: initialItem.track_stock,
          reorder_level: initialItem.reorder_level,
          tax_inclusive: initialItem.tax_inclusive,
        }
      : {
          name: "",
          sku: "",
          hsn_sac_id: "",
          unit_code: "NOS",
          tax_rate_id: "tr-18",
          sale_price: "",
          purchase_price: "",
          is_service: false,
          track_stock: true,
          reorder_level: undefined,
          tax_inclusive: false,
        },
  });

  const isService = useWatch({ control, name: "is_service" }) ?? false;
  const trackStock = useWatch({ control, name: "track_stock" }) ?? true;
  const hsnSacId = useWatch({ control, name: "hsn_sac_id" }) ?? "";
  const unitCode = useWatch({ control, name: "unit_code" }) ?? "NOS";

  const taxRates = taxRatesQuery.data ?? [];
  const units = unitsQuery.data ?? [];

  async function onSubmit(data: ItemFormValues) {
    setSubmitError(null);
    const chosenRate = taxRates.find((t) => t.id === data.tax_rate_id);
    if (chosenRate && chosenRate.rate_bps > 0 && !data.hsn_sac_id?.trim()) {
      setError("hsn_sac_id", {
        type: "manual",
        message: "HSN/SAC code is required for taxable items.",
      });
      return;
    }

    const input = toItemInput(data);
    try {
      const saved = initialItem
        ? await updateItem.mutateAsync({ id: initialItem.id, input })
        : await createItem.mutateAsync(input);
      onSuccess(saved);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [field, message] of Object.entries(err.fields)) {
            setError(field as keyof ItemFormValues, {
              type: "server",
              message,
            });
          }
        }
      } else {
        setSubmitError("Unable to save item. Please try again.");
      }
    }
  }

  return (
    <form
      onSubmit={(e) => {
        void handleSubmit(onSubmit)(e);
      }}
      noValidate
      className="space-y-4"
    >
      {submitError && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {submitError}
        </div>
      )}

      <div className="grid gap-4 sm:grid-cols-2">
        <div>
          <label htmlFor="item_name" className="block text-sm font-medium">
            Item name *
          </label>
          <input
            id="item_name"
            type="text"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("name")}
          />
          {errors.name && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.name.message}
            </p>
          )}
        </div>

        <div>
          <label htmlFor="item_sku" className="block text-sm font-medium">
            SKU / Item code
          </label>
          <input
            id="item_sku"
            type="text"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("sku")}
          />
          {errors.sku && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.sku.message}
            </p>
          )}
        </div>
      </div>

      <div className="flex flex-wrap gap-6">
        <label className="flex min-h-11 items-center gap-2 text-sm font-medium">
          <input
            type="checkbox"
            {...register("is_service", {
              onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
                if (e.target.checked) {
                  setValue("track_stock", false, { shouldValidate: true });
                }
              },
            })}
          />
          Service (non-inventory)
        </label>

        <label className="flex min-h-11 items-center gap-2 text-sm font-medium">
          <input
            type="checkbox"
            disabled={isService}
            {...register("track_stock")}
          />
          Track stock
        </label>

        <label className="flex min-h-11 items-center gap-2 text-sm font-medium">
          <input type="checkbox" {...register("tax_inclusive")} />
          Tax inclusive pricing
        </label>
      </div>
      {errors.track_stock && (
        <p role="alert" className="text-sm text-destructive">
          {errors.track_stock.message}
        </p>
      )}

      <HsnPicker
        value={hsnSacId}
        itemType={isService ? "services" : "goods"}
        taxRates={taxRates}
        error={errors.hsn_sac_id?.message}
        onSelect={(hsn) => {
          setValue("hsn_sac_id", hsn.id, { shouldValidate: true });
          if (hsn.default_rate_id && !getValues("tax_rate_id")) {
            setValue("tax_rate_id", hsn.default_rate_id, {
              shouldValidate: true,
            });
          }
        }}
      />

      <div className="grid gap-4 sm:grid-cols-2">
        <div>
          <label htmlFor="item_unit" className="block text-sm font-medium">
            Unit (UQC) *
          </label>
          <SelectWithAddNew
            id="item_unit"
            value={unitCode}
            onChange={(next) =>
              setValue("unit_code", next, {
                shouldDirty: true,
                shouldValidate: true,
              })
            }
            addNewLabel="+ Add custom unit"
            onAddNew={() => setUnitManagerOpen(true)}
            aria-invalid={errors.unit_code ? true : undefined}
          >
            {units.length > 0 ? (
              <>
                {!units.some((u) => u.code === unitCode) && unitCode && (
                  <option value={unitCode}>{unitCode}</option>
                )}
                {units.map((u) => (
                  <option key={u.code} value={u.code}>
                    {u.code} — {u.description}
                  </option>
                ))}
              </>
            ) : (
              <option value="NOS">NOS — Numbers</option>
            )}
          </SelectWithAddNew>
          {errors.unit_code && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.unit_code.message}
            </p>
          )}
        </div>

        <div>
          <label htmlFor="item_tax_rate" className="block text-sm font-medium">
            GST Tax rate
          </label>
          <select
            id="item_tax_rate"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("tax_rate_id")}
          >
            <option value="">None / Non-GST</option>
            {taxRates.map((tr) => (
              <option key={tr.id} value={tr.id}>
                {tr.description}
              </option>
            ))}
          </select>
          {errors.tax_rate_id && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.tax_rate_id.message}
            </p>
          )}
        </div>

        <div>
          <label
            htmlFor="item_sale_price"
            className="block text-sm font-medium"
          >
            Sale price (₹) *
          </label>
          <input
            id="item_sale_price"
            type="text"
            inputMode="decimal"
            placeholder="0.00"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("sale_price")}
          />
          {errors.sale_price && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.sale_price.message}
            </p>
          )}
        </div>

        <div>
          <label
            htmlFor="item_purchase_price"
            className="block text-sm font-medium"
          >
            Purchase price (₹) *
          </label>
          <input
            id="item_purchase_price"
            type="text"
            inputMode="decimal"
            placeholder="0.00"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("purchase_price")}
          />
          {errors.purchase_price && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.purchase_price.message}
            </p>
          )}
        </div>

        {trackStock && !isService && (
          <div>
            <label
              htmlFor="item_reorder_level"
              className="block text-sm font-medium"
            >
              Reorder level
            </label>
            <input
              id="item_reorder_level"
              aria-describedby="item_reorder_level_hint"
              type="number"
              min={0}
              placeholder="0"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("reorder_level", {
                setValueAs: (v: unknown) => {
                  const s = String(v ?? "").trim();
                  if (s === "") return undefined;
                  return /^\d+$/.test(s) ? parseInt(s, 10) : -1;
                },
              })}
            />
            <p
              id="item_reorder_level_hint"
              className="mt-1.5 mb-0 text-xs text-muted-foreground"
            >
              Flags low stock at or below this quantity. Set to 0 to turn off
              the reminder.
            </p>
            {errors.reorder_level && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.reorder_level.message}
              </p>
            )}
          </div>
        )}
      </div>

      <div className="flex justify-end gap-2 pt-2">
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="min-h-11 min-w-11"
          >
            Cancel
          </button>
        )}
        <button
          type="submit"
          disabled={
            isSubmitting || createItem.isPending || updateItem.isPending
          }
          className="min-h-11 min-w-11 bg-primary text-primary-foreground"
        >
          {isSubmitting || createItem.isPending || updateItem.isPending
            ? "Saving…"
            : initialItem
              ? "Save changes"
              : "Save item"}
        </button>
      </div>

      <UnitManagerDialog
        open={unitManagerOpen}
        onOpenChange={setUnitManagerOpen}
        onUnitCreated={(unit) => {
          setValue("unit_code", unit.code, {
            shouldDirty: true,
            shouldValidate: true,
          });
          setUnitManagerOpen(false);
        }}
      />
    </form>
  );
}
