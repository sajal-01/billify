// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { Trash2 } from "lucide-react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { SelectWithAddNew } from "@/components";
import { Button } from "@/components/ui/button";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useCreateItem,
  useTaxRatesList,
  useUnitsList,
  useUpdateItem,
} from "@/features/catalog/api/catalog-api";
import { useUpdateItemTrackingFlags } from "@/features/inventory/api/inventory-api";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import { useTranslation } from "react-i18next";
import { HsnPicker } from "@/features/catalog/components/HsnPicker";
import { UnitManagerDialog } from "@/features/catalog/components/UnitManagerDialog";
import {
  itemFormSchema,
  type ItemFormValues,
} from "@/features/catalog/schemas/item-schema";
import type { ItemDto, ItemInput } from "@/types/generated/bindings";

/** Converts a decimal rupee input to whole paise without floats. */
function toItemInputBarcodes(values: ItemFormValues): string[] {
  return (values.barcodes ?? [])
    .map((entry) => entry.barcode.trim())
    .filter(Boolean);
}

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
    category: data.category?.trim() ? data.category.trim() : null,
    brand: data.brand?.trim() ? data.brand.trim() : null,
    mrp: (data.mrp ?? "").trim() || "0.00",
    mrp_inclusive: data.mrp_inclusive ?? false,
    alternate_units: (data.alternate_units ?? [])
      .filter((alt) => alt.unit_code.trim())
      .map((alt) => ({
        unit_code: alt.unit_code.trim().toUpperCase(),
        conversion_ratio_thousandths: alt.conversion_ratio_thousandths,
      })),
    barcodes: toItemInputBarcodes(data),
    parent_item_id: data.parent_item_id?.trim() || null,
    variant_attributes: (data.variant_attributes ?? [])
      .filter((a) => a.attribute_name.trim() && a.attribute_value.trim())
      .map((a) => ({
        attribute_name: a.attribute_name.trim(),
        attribute_value: a.attribute_value.trim(),
      })),
  };
}

export function ItemForm({ initialItem, onSuccess, onCancel }: ItemFormProps) {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const unitsQuery = useUnitsList(true);
  const taxRatesQuery = useTaxRatesList();
  const parentQuery = useItemsList(scope, {
    search: "",
    itemType: "goods",
    activeFilter: "active",
    lowStockOnly: false,
    sortBy: "name",
    sortDir: "asc",
    limit: 500,
    offset: 0,
  });
  const createItem = useCreateItem(scope);
  const updateItem = useUpdateItem(scope);
  const updateTracking = useUpdateItemTrackingFlags(scope);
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
          category: initialItem.category ?? "",
          brand: initialItem.brand ?? "",
          mrp: initialItem.mrp,
          mrp_inclusive: initialItem.mrp_inclusive,
          track_batch: initialItem.track_batch,
          track_serial: initialItem.track_serial,
          has_expiry: initialItem.has_expiry,
          parent_item_id: initialItem.parent_item_id ?? "",
          variant_attributes: initialItem.variant_attributes.map((a) => ({
            attribute_name: a.attribute_name,
            attribute_value: a.attribute_value,
          })),
          alternate_units: initialItem.alternate_units.map((alt) => ({
            unit_code: alt.unit_code,
            conversion_ratio_thousandths: alt.conversion_ratio_thousandths,
          })),
          barcodes: initialItem.barcodes
            .filter((b) => b.is_active)
            .map((b) => ({ barcode: b.barcode })),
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
          category: "",
          brand: "",
          mrp: "0.00",
          mrp_inclusive: false,
          track_batch: false,
          track_serial: false,
          has_expiry: false,
          parent_item_id: "",
          variant_attributes: [],
          alternate_units: [],
          barcodes: [],
        },
  });

  const {
    fields: alternateFields,
    append: appendAlternate,
    remove: removeAlternate,
  } = useFieldArray({ control, name: "alternate_units" });
  const {
    fields: barcodeFields,
    append: appendBarcode,
    remove: removeBarcode,
  } = useFieldArray({ control, name: "barcodes" });
  const {
    fields: variantAttributeFields,
    append: appendVariantAttribute,
    remove: removeVariantAttribute,
  } = useFieldArray({ control, name: "variant_attributes" });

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

      // Tracking flags live outside the item master payload. Saving an item
      // never turns them off; it only turns on what the user ticked, so the
      // Rust "assign existing stock first" guard runs before any change.
      const anyTracking = data.track_batch || data.track_serial || data.has_expiry;
      if (anyTracking) {
        const saved_flags = await updateTracking.mutateAsync({
          item_id: saved.id,
          track_batch: data.track_batch ?? false,
          track_serial: data.track_serial ?? false,
          has_expiry: data.has_expiry ?? false,
        });
        onSuccess({
          ...saved,
          track_batch: saved_flags.track_batch,
          track_serial: saved_flags.track_serial,
          has_expiry: saved_flags.has_expiry,
        });
      } else {
        onSuccess(saved);
      }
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

      <fieldset className="grid gap-3 rounded-md border border-border p-3 sm:grid-cols-3">
        <legend className="px-1 text-sm font-medium">Batch &amp; serial tracking</legend>
        <label className="flex min-h-11 items-center gap-2 text-sm">
          <input
            type="checkbox"
            disabled={isService || !trackStock}
            {...register("track_batch")}
          />
          Track batches
        </label>
        <label className="flex min-h-11 items-center gap-2 text-sm">
          <input
            type="checkbox"
            disabled={isService || !trackStock}
            {...register("track_serial")}
          />
          Track serial numbers
        </label>
        <label className="flex min-h-11 items-center gap-2 text-sm">
          <input
            type="checkbox"
            disabled={isService || !trackStock}
            {...register("has_expiry")}
          />
          Track expiry dates
        </label>
        <p className="text-xs text-muted-foreground sm:col-span-3">
          Turning a flag on for an item that already holds stock requires
          assigning that stock to a batch or serial first.
        </p>
      </fieldset>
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


      <div className="grid gap-4 sm:grid-cols-2">
        <div>
          <label htmlFor="item_category" className="block text-sm font-medium">
            Category
          </label>
          <input
            id="item_category"
            type="text"
            maxLength={80}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("category")}
          />
          {errors.category && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.category.message}
            </p>
          )}
        </div>
        <div>
          <label htmlFor="item_brand" className="block text-sm font-medium">
            Brand
          </label>
          <input
            id="item_brand"
            type="text"
            maxLength={80}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("brand")}
          />
          {errors.brand && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.brand.message}
            </p>
          )}
        </div>
        <div>
          <label htmlFor="item_mrp" className="block text-sm font-medium">
            MRP (₹)
          </label>
          <input
            id="item_mrp"
            type="text"
            inputMode="decimal"
            placeholder="0.00"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("mrp")}
          />
          {errors.mrp && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.mrp.message}
            </p>
          )}
        </div>
        <label className="flex min-h-11 items-end gap-2 pb-2 text-sm font-medium">
          <input type="checkbox" {...register("mrp_inclusive")} />
          Bill at MRP inclusive of GST
        </label>
      </div>

      <fieldset className="space-y-2 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-semibold">
          {t("catalog.variantsTitle")}
        </legend>
        <p className="m-0 text-xs text-muted-foreground">
          {t("catalog.variantsHint")}
        </p>
        {initialItem?.is_variant_parent ? (
          <p className="m-0 text-xs text-muted-foreground">
            This item is a variant parent. Edit its children from the catalog.
          </p>
        ) : null}
        <div>
          <label
            htmlFor="item_parent"
            className="block text-xs font-medium"
          >
            {t("catalog.parentItem")}
          </label>
          <select
            id="item_parent"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            disabled={Boolean(initialItem?.parent_item_id) || isService}
            {...register("parent_item_id")}
          >
            <option value="">{t("catalog.parentNone")}</option>
            {(parentQuery.data?.items ?? [])
              .filter(
                (candidate) =>
                  !candidate.is_variant_parent && candidate.id !== initialItem?.id,
              )
              .map((candidate) => (
                <option key={candidate.id} value={candidate.id}>
                  {candidate.name}
                  {candidate.sku ? ` (${candidate.sku})` : ""}
                </option>
              ))}
          </select>
          {initialItem?.parent_item_id && (
            <p className="mt-1 text-xs text-muted-foreground">
              A variant&apos;s parent is fixed once saved.
            </p>
          )}
        </div>
        {variantAttributeFields.map((field, index) => (
          <div key={field.id} className="grid gap-2 sm:grid-cols-12">
            <div className="sm:col-span-5">
              <label
                htmlFor={`variant_attr_name_${index}`}
                className="block text-xs font-medium"
              >
                {t("catalog.attributeName")}
              </label>
              <input
                id={`variant_attr_name_${index}`}
                type="text"
                placeholder="Size"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register(`variant_attributes.${index}.attribute_name`)}
              />
              {errors.variant_attributes?.[index]?.attribute_name && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {errors.variant_attributes[index]?.attribute_name?.message}
                </p>
              )}
            </div>
            <div className="sm:col-span-5">
              <label
                htmlFor={`variant_attr_value_${index}`}
                className="block text-xs font-medium"
              >
                {t("catalog.attributeValue")}
              </label>
              <input
                id={`variant_attr_value_${index}`}
                type="text"
                placeholder="M"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register(`variant_attributes.${index}.attribute_value`)}
              />
              {errors.variant_attributes?.[index]?.attribute_value && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {errors.variant_attributes[index]?.attribute_value?.message}
                </p>
              )}
            </div>
            <div className="flex items-end sm:col-span-2">
              <Button
                type="button"
                variant="ghost"
                className="min-h-11"
                onClick={() => removeVariantAttribute(index)}
              >
                <Trash2 aria-hidden="true" className="size-4" />
                Remove
              </Button>
            </div>
          </div>
        ))}
        {errors.variant_attributes?.message && (
          <p role="alert" className="text-xs text-destructive">
            {errors.variant_attributes.message}
          </p>
        )}
        {errors.parent_item_id && (
          <p role="alert" className="text-xs text-destructive">
            {errors.parent_item_id.message}
          </p>
        )}
        <Button
          type="button"
          variant="secondary"
          className="min-h-11"
          disabled={isService}
          onClick={() =>
            appendVariantAttribute({
              attribute_name: "",
              attribute_value: "",
            })
          }
        >
          {t("catalog.addAttribute")}
        </Button>
      </fieldset>

      <fieldset className="space-y-2 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-semibold">
          Alternate units (base {unitCode} = 1)
        </legend>
        <p className="m-0 text-xs text-muted-foreground">
          Up to two. Store the exact base-unit quantity in one alternate, e.g.
          1 CTN = 24 {unitCode} → ratio 24000.
        </p>
        {alternateFields.map((field, index) => (
          <div key={field.id} className="grid gap-2 sm:grid-cols-12">
            <div className="sm:col-span-5">
              <label
                htmlFor={`alt_unit_${index}`}
                className="block text-xs font-medium"
              >
                Alternate unit {index + 1}
              </label>
              <SelectWithAddNew
                id={`alt_unit_${index}`}
                value={alternateFields[index]?.unit_code ?? ""}
                onChange={(next) =>
                  setValue(`alternate_units.${index}.unit_code`, next, {
                    shouldDirty: true,
                    shouldValidate: true,
                  })
                }
                addNewLabel="+ Add custom unit"
                onAddNew={() => setUnitManagerOpen(true)}
              >
                <option value="">Select unit…</option>
                {units
                  .filter((u) => u.code !== unitCode)
                  .map((u) => (
                    <option key={u.code} value={u.code}>
                      {u.code} — {u.description}
                    </option>
                  ))}
              </SelectWithAddNew>
            </div>
            <div className="sm:col-span-5">
              <label
                htmlFor={`alt_ratio_${index}`}
                className="block text-xs font-medium"
              >
                Ratio (× 1000)
              </label>
              <input
                id={`alt_ratio_${index}`}
                type="number"
                min={1}
                step={1}
                placeholder="24000"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register(`alternate_units.${index}.conversion_ratio_thousandths`, {
                  valueAsNumber: true,
                })}
              />
            </div>
            <div className="flex items-end sm:col-span-2">
              <button
                type="button"
                onClick={() => removeAlternate(index)}
                className="min-h-11 min-w-11"
                aria-label={`Remove alternate unit ${index + 1}`}
              >
                <Trash2 size={18} aria-hidden="true" />
              </button>
            </div>
          </div>
        ))}
        <Button
          type="button"
          variant="outline"
          className="min-h-11"
          disabled={alternateFields.length >= 2}
          onClick={() =>
            appendAlternate({
              unit_code: "",
              conversion_ratio_thousandths: 0,
            })
          }
        >
          Add alternate unit
        </Button>
      </fieldset>

      <fieldset className="space-y-2 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-semibold">Barcodes</legend>
        <p className="m-0 text-xs text-muted-foreground">
          One per physical barcode. Active barcodes must be unique across items.
        </p>
        {barcodeFields.map((field, index) => (
          <div key={field.id} className="flex items-end gap-2">
            <div className="flex-1">
              <label
                htmlFor={`barcode_${index}`}
                className="block text-xs font-medium"
              >
                Barcode {index + 1}
              </label>
              <input
                id={`barcode_${index}`}
                type="text"
                maxLength={64}
                placeholder="8901234567890"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 font-mono"
                {...register(`barcodes.${index}.barcode`)}
              />
            </div>
            <button
              type="button"
              onClick={() => removeBarcode(index)}
              className="min-h-11 min-w-11"
              aria-label={`Remove barcode ${index + 1}`}
            >
              <Trash2 size={18} aria-hidden="true" />
            </button>
          </div>
        ))}
        <Button
          type="button"
          variant="outline"
          className="min-h-11"
          onClick={() => appendBarcode({ barcode: "" })}
        >
          Add barcode
        </Button>
      </fieldset>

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
