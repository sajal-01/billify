// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { IpcError } from "@/lib/ipc";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useBulkUpdateItems, useTaxRatesList } from "@/features/catalog/api/catalog-api";
import type { QueryScope } from "@/lib/ipc/query-keys";

interface BulkEditItemsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  scope: QueryScope | null;
  itemIds: readonly string[];
  onDone: (message: string) => void;
}

/**
 * Applies one change to many items. Only fields the user fills in are sent, so
 * leaving a box empty means "do not touch this field".
 */
export function BulkEditItemsDialog({
  open,
  onOpenChange,
  scope,
  itemIds,
  onDone,
}: BulkEditItemsDialogProps) {
  const taxRatesQuery = useTaxRatesList();
  const bulkUpdate = useBulkUpdateItems(scope);
  const [salePrice, setSalePrice] = useState("");
  const [purchasePrice, setPurchasePrice] = useState("");
  const [taxRateId, setTaxRateId] = useState("");
  const [category, setCategory] = useState("");
  const [brand, setBrand] = useState("");
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit() {
    setError(null);
    if (
      !salePrice.trim() &&
      !purchasePrice.trim() &&
      !taxRateId &&
      !category.trim() &&
      !brand.trim()
    ) {
      setError("Choose at least one field to update.");
      return;
    }
    try {
      const result = await bulkUpdate.mutateAsync({
        item_ids: [...itemIds],
        sale_price: salePrice.trim() || null,
        purchase_price: purchasePrice.trim() || null,
        tax_rate_id: taxRateId || null,
        category: category.trim() ? category.trim() : null,
        brand: brand.trim() ? brand.trim() : null,
      });
      onDone(`Updated ${result.updated_count} item(s).`);
      onOpenChange(false);
    } catch (err: unknown) {
      setError(
        err instanceof IpcError ? err.message : "Unable to update items.",
      );
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Bulk edit {itemIds.length} item(s)</DialogTitle>
          <DialogDescription>
            Leave a field blank to keep the current value.
          </DialogDescription>
        </DialogHeader>
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="bulk_sale" className="block text-sm font-medium">
              Sale price (₹)
            </label>
            <input
              id="bulk_sale"
              type="text"
              inputMode="decimal"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={salePrice}
              onChange={(event) => setSalePrice(event.target.value)}
            />
          </div>
          <div>
            <label htmlFor="bulk_purchase" className="block text-sm font-medium">
              Purchase price (₹)
            </label>
            <input
              id="bulk_purchase"
              type="text"
              inputMode="decimal"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={purchasePrice}
              onChange={(event) => setPurchasePrice(event.target.value)}
            />
          </div>
          <div>
            <label htmlFor="bulk_rate" className="block text-sm font-medium">
              GST rate
            </label>
            <select
              id="bulk_rate"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={taxRateId}
              onChange={(event) => setTaxRateId(event.target.value)}
            >
              <option value="">Keep current rate</option>
              {(taxRatesQuery.data ?? []).map((rate) => (
                <option key={rate.id} value={rate.id}>
                  {rate.description}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="bulk_category" className="block text-sm font-medium">
              Category
            </label>
            <input
              id="bulk_category"
              type="text"
              maxLength={80}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={category}
              onChange={(event) => setCategory(event.target.value)}
            />
          </div>
          <div className="sm:col-span-2">
            <label htmlFor="bulk_brand" className="block text-sm font-medium">
              Brand
            </label>
            <input
              id="bulk_brand"
              type="text"
              maxLength={80}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={brand}
              onChange={(event) => setBrand(event.target.value)}
            />
          </div>
        </div>
        {error && (
          <p role="alert" aria-live="assertive" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            type="button"
            disabled={bulkUpdate.isPending}
            onClick={() => {
              void handleSubmit();
            }}
          >
            {bulkUpdate.isPending ? "Updating…" : "Apply to selected"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
