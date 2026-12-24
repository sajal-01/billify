// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo } from "react";
import type {
  Control,
  FieldPath,
  UseFormRegister,
  UseFormSetValue,
} from "react-hook-form";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { useUIStore } from "@/stores/ui-store";
import {
  useBatchPickSuggestions,
  useItemSerials,
} from "@/features/inventory/api/inventory-api";

export type BatchTrackingLine = {
  item_id?: string;
  quantity?: string;
  batch_no?: string;
  serial_no?: string;
  expiry_date?: string;
};

export type BatchTrackingFlags = {
  track_batch: boolean;
  track_serial: boolean;
  has_expiry: boolean;
};

type AnyLineForm = {
  lines: BatchTrackingLine[];
};

export type BatchTrackingFieldsProps<T extends AnyLineForm> = {
  index: number;
  line: BatchTrackingLine | undefined;
  flags: BatchTrackingFlags | undefined;
  disabled?: boolean;
  control: Control<T>;
  register: UseFormRegister<T>;
  setValue: UseFormSetValue<T>;
};

/**
 * B05: per-line batch, expiry and serial capture. Only rendered when the item
 * master says the item tracks them, so a small trader never sees the fields.
 * First-expiry-first-out is *suggested*; the line stores what the user picked.
 */
export function BatchTrackingFields<T extends AnyLineForm>({
  index,
  line,
  flags,
  disabled,
  control,
  register,
  setValue,
}: BatchTrackingFieldsProps<T>) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const itemId = line?.item_id ?? "";
  const quantity = line?.quantity?.trim() || null;
  const showBatch = Boolean(flags?.track_batch || flags?.has_expiry);
  const showSerial = Boolean(flags?.track_serial);

  const suggestionsQuery = useBatchPickSuggestions(
    scope,
    showBatch && itemId ? { item_id: itemId, warehouse_id: null, quantity } : null,
  );
  const serialsQuery = useItemSerials(scope, {
    item_id: itemId || null,
    serial_no: null,
    status: showSerial ? "in_stock" : null,
    limit: 200,
    offset: 0,
  });

  const suggestions = useMemo(
    () => suggestionsQuery.data?.batches ?? [],
    [suggestionsQuery.data?.batches],
  );
  const suggested = suggestionsQuery.data?.suggested_batch_no ?? null;
  const inStockSerials = serialsQuery.data?.serials ?? [];

  const suggestionForChosen = useMemo(
    () => suggestions.find((b) => b.batch_no === line?.batch_no),
    [suggestions, line?.batch_no],
  );

  if (!showBatch && !showSerial) return null;

  const batchPath = `lines.${index}.batch_no` as FieldPath<T>;
  const expiryPath = `lines.${index}.expiry_date` as FieldPath<T>;
  const serialPath = `lines.${index}.serial_no` as FieldPath<T>;

  return (
    <div className="mt-2 grid gap-2 rounded border border-dashed border-border p-2 sm:grid-cols-3">
      {showBatch && (
        <>
          <div>
            <label
              htmlFor={`line_batch_${index}`}
              className="block text-xs font-medium"
            >
              Batch no. *
            </label>
            <div className="mt-1 flex gap-1">
              <input
                id={`line_batch_${index}`}
                list={`line_batch_options_${index}`}
                type="text"
                disabled={disabled}
                className="min-h-11 w-full rounded border border-input bg-background px-2 py-1 font-mono text-sm"
                {...register(batchPath)}
              />
              <datalist id={`line_batch_options_${index}`}>
                {suggestions.map((batch) => (
                  <option key={batch.batch_no} value={batch.batch_no}>
                    {batch.quantity} in stock
                    {batch.expiry_date ? ` · expires ${batch.expiry_date}` : ""}
                    {batch.is_expired ? " · EXPIRED" : ""}
                  </option>
                ))}
              </datalist>
              {suggested && suggested !== line?.batch_no && (
                <button
                  type="button"
                  disabled={disabled}
                  className="min-h-11 whitespace-nowrap text-xs"
                  onClick={() => {
                    setValue(batchPath, suggested as never, {
                      shouldDirty: true,
                      shouldValidate: true,
                    });
                    const match = suggestions.find(
                      (b) => b.batch_no === suggested,
                    );
                    if (match?.expiry_date) {
                      setValue(expiryPath, match.expiry_date as never, {
                        shouldDirty: true,
                      });
                    }
                  }}
                >
                  Use earliest
                </button>
              )}
            </div>
            {shownBatchWarning(suggestionForChosen?.is_expired) && (
              <p role="alert" className="mt-1 text-xs text-destructive">
                This batch has expired.
              </p>
            )}
          </div>
          <div>
            <label
              htmlFor={`line_expiry_${index}`}
              className="block text-xs font-medium"
            >
              Expiry date
            </label>
            <FormDatePickerInput
              id={`line_expiry_${index}`}
              control={control}
              name={expiryPath}
              disabled={disabled}
              className="mt-1 min-h-11 w-full"
            />
          </div>
        </>
      )}
      {showSerial && (
        <div>
          <label
            htmlFor={`line_serial_${index}`}
            className="block text-xs font-medium"
          >
            Serial no. *
          </label>
          <input
            id={`line_serial_${index}`}
            list={`line_serial_options_${index}`}
            type="text"
            disabled={disabled}
            className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 font-mono text-sm"
            {...register(serialPath)}
          />
          <datalist id={`line_serial_options_${index}`}>
            {inStockSerials.map((serial) => (
              <option key={serial.id} value={serial.serial_no} />
            ))}
          </datalist>
        </div>
      )}
    </div>
  );
}

function shownBatchWarning(isExpired: boolean | undefined): boolean {
  return isExpired === true;
}
