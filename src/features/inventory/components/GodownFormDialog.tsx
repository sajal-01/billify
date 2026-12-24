// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import { useForm } from "react-hook-form";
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
  useCreateWarehouse,
  useUpdateWarehouse,
} from "@/features/inventory/api/inventory-api";
import {
  warehouseSchema,
  type WarehouseFormValues,
} from "@/features/inventory/schemas/inventory-schema";
import type { WarehouseDto, WarehouseInput } from "@/types/generated/bindings";

function optionalValue(value: string | undefined): string | null {
  const trimmed = (value ?? "").trim();
  return trimmed.length > 0 ? trimmed : null;
}

function toWarehouseInput(values: WarehouseFormValues): WarehouseInput {
  return {
    name: values.name.trim(),
    code: values.code.trim().toUpperCase(),
    address: optionalValue(values.address),
    gstin: optionalValue(values.gstin)?.toUpperCase() ?? null,
    negative_stock_policy: values.negative_stock_policy || null,
    is_default: values.is_default,
  };
}

export type GodownFormDialogProps = {
  open: boolean;
  warehouse: WarehouseDto | null;
  onOpenChange: (open: boolean) => void;
  onSaved: (warehouse: WarehouseDto) => void;
};

export function GodownFormDialog({
  open,
  warehouse,
  onOpenChange,
  onSaved,
}: GodownFormDialogProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const createMutation = useCreateWarehouse(scope);
  const updateMutation = useUpdateWarehouse(scope);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const isEdit = warehouse !== null;
  const isPending = createMutation.isPending || updateMutation.isPending;

  const {
    register,
    handleSubmit,
    reset,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<WarehouseFormValues>({
    resolver: zodResolver(warehouseSchema),
    defaultValues: {
      name: "",
      code: "",
      address: "",
      gstin: "",
      negative_stock_policy: "",
      is_default: false,
    },
  });

  useEffect(() => {
    if (!open) return;
    reset({
      name: warehouse?.name ?? "",
      code: warehouse?.code ?? "",
      address: warehouse?.address ?? "",
      gstin: warehouse?.gstin ?? "",
      negative_stock_policy:
        warehouse?.negative_stock_policy === "block" ||
        warehouse?.negative_stock_policy === "warn" ||
        warehouse?.negative_stock_policy === "allow"
          ? warehouse.negative_stock_policy
          : "",
      is_default: warehouse?.is_default ?? false,
    });
  }, [open, warehouse, reset]);

  function handleOpenChange(nextOpen: boolean) {
    if (!nextOpen) {
      setSubmitError(null);
    }
    onOpenChange(nextOpen);
  }

  async function onSubmit(values: WarehouseFormValues) {
    setSubmitError(null);
    try {
      const input = toWarehouseInput(values);
      const saved = warehouse
        ? await updateMutation.mutateAsync({ id: warehouse.id, input })
        : await createMutation.mutateAsync(input);
      onSaved(saved);
      onOpenChange(false);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [key, message] of Object.entries(err.fields)) {
            setError(key as keyof WarehouseFormValues, {
              type: "server",
              message,
            });
          }
        }
      } else {
        setSubmitError("Unable to save the godown.");
      }
    }
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>{isEdit ? "Edit Godown" : "New Godown"}</DialogTitle>
          <DialogDescription>
            {isEdit
              ? `${warehouse.name} (${warehouse.code})`
              : "Add a godown to track stock in more than one location."}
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
          <div className="grid gap-4 sm:grid-cols-2">
            <div>
              <label
                htmlFor="godown_name"
                className="block text-sm font-medium"
              >
                Godown name *
              </label>
              <input
                id="godown_name"
                type="text"
                autoComplete="off"
                maxLength={80}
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
              <label
                htmlFor="godown_code"
                className="block text-sm font-medium"
              >
                Code *
              </label>
              <input
                id="godown_code"
                type="text"
                autoComplete="off"
                maxLength={16}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                {...register("code")}
              />
              {errors.code && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.code.message}
                </p>
              )}
            </div>
          </div>

          <div>
            <label
              htmlFor="godown_address"
              className="block text-sm font-medium"
            >
              Address
            </label>
            <input
              id="godown_address"
              type="text"
              autoComplete="off"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("address")}
            />
          </div>

          <div>
            <label htmlFor="godown_gstin" className="block text-sm font-medium">
              GSTIN (only if this godown is under a different registration)
            </label>
            <input
              id="godown_gstin"
              type="text"
              autoComplete="off"
              maxLength={15}
              placeholder="e.g. 27AAPFU0939F1ZV"
              aria-describedby="godown_gstin_help"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
              {...register("gstin")}
            />
            <p
              id="godown_gstin_help"
              className="mt-1 text-xs text-muted-foreground"
            >
              Leave blank to use the business GSTIN. Transfers between different
              GSTINs are blocked.
            </p>
            {errors.gstin && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.gstin.message}
              </p>
            )}
          </div>

          <div>
            <label
              htmlFor="godown_negative_stock_policy"
              className="block text-sm font-medium"
            >
              Negative stock policy
            </label>
            <select
              id="godown_negative_stock_policy"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("negative_stock_policy")}
            >
              <option value="">Inherit business policy</option>
              <option value="block">Block</option>
              <option value="warn">Warn</option>
              <option value="allow">Allow</option>
            </select>
            {errors.negative_stock_policy && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.negative_stock_policy.message}
              </p>
            )}
          </div>

          <label className="flex min-h-11 items-center gap-2 text-sm">
            <input
              type="checkbox"
              className="size-4 shrink-0"
              disabled={
                Boolean(warehouse?.is_default) || warehouse?.is_active === false
              }
              {...register("is_default")}
            />
            Use as the default godown
          </label>
          {warehouse?.is_default && (
            <p className="text-xs text-muted-foreground">
              The default godown receives every document without an explicit
              godown. Set another godown as default before clearing this one.
            </p>
          )}
          {warehouse && !warehouse.is_active && (
            <p className="text-xs text-muted-foreground">
              An inactive godown cannot be set as the default.
            </p>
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
              aria-busy={isPending}
              type="submit"
              disabled={isSubmitting || isPending}
              className="min-h-11 min-w-11 rounded-md bg-primary px-4 text-primary-foreground"
            >
              {isPending ? "Saving…" : isEdit ? "Save godown" : "Create godown"}
            </button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
