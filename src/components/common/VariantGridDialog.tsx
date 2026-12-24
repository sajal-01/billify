// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery } from "@tanstack/react-query";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { formatINR } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { useUIStore } from "@/stores/ui-store";
import { inventoryKeys } from "@/features/inventory/api/query-keys";
import type { ItemDto, VariantGridRow } from "@/types/generated/bindings";

const QUANTITY_REGEX = /^(0|[1-9]\d*)(\.\d{1,3})?$/;

export type VariantGridDialogProps = {
  open: boolean;
  parent: ItemDto | null;
  onClose: () => void;
  /** Called once per child with a positive quantity, in grid order. */
  onConfirm: (lines: { item: ItemDto; quantity: string }[]) => void;
};

/**
 * B06 grid entry: one quantity box per variant child of a parent. Confirming
 * appends one ordinary line per filled box, so the same Rust issue service and
 * validation run as for any other line.
 */
export function VariantGridDialog({
  open,
  parent,
  onClose,
  onConfirm,
}: VariantGridDialogProps) {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [quantities, setQuantities] = useState<Record<string, string>>({});

  const variantsQuery = useQuery({
    queryKey: scope && parent
      ? [...inventoryKeys.lists(scope), "variants", parent.id]
      : ["inventory", "variants", "disabled"],
    queryFn: () => {
      if (!parent) throw new Error("Variant grid needs a parent item.");
      return unwrapCommand(
        commands.listItemVariants({
          parent_item_id: parent.id,
          warehouse_id: null,
        }),
      );
    },
    enabled: open && scope !== null && parent !== null,
  });

  const rows: VariantGridRow[] = useMemo(
    () => variantsQuery.data?.variants ?? [],
    [variantsQuery.data?.variants],
  );
  const chosen = useMemo(
    () =>
      rows
        .map((row) => ({
          item: row.item,
          quantity: (quantities[row.item.id] ?? "").trim(),
        }))
        .filter((entry) => entry.quantity.length > 0),
    [rows, quantities],
  );

  const invalid = chosen.filter(
    (entry) => !QUANTITY_REGEX.test(entry.quantity) || entry.quantity === "0",
  );

  function label(row: VariantGridRow): string {
    const attrs = row.item.variant_attributes
      .map((a) => a.attribute_value)
      .join(" / ");
    return attrs || row.item.name;
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            {t("inventory.gridTitle", {
              name: parent?.name ?? "variants",
            })}
          </DialogTitle>
          <DialogDescription>{t("inventory.gridHint")}</DialogDescription>
        </DialogHeader>

        {variantsQuery.isError && (
          <p role="alert" className="text-sm text-destructive">
            {variantsQuery.error instanceof IpcError
              ? variantsQuery.error.message
              : "Unable to load the variants."}
          </p>
        )}

        {variantsQuery.isPending ? (
          <p className="text-sm text-muted-foreground">Loading variants…</p>
        ) : (
          <div className="max-h-80 overflow-auto">
            <table data-slot="table" className="w-full text-sm">
              <caption className="sr-only">Variant quantity entry</caption>
              <thead>
                <tr className="border-b text-left">
                  <th scope="col" className="py-2 pr-3">
                    Variant
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    SKU
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    On hand
                  </th>
                  <th scope="col" className="py-2 pr-3 text-right">
                    Price
                  </th>
                  <th scope="col" className="py-2 text-right">
                    Quantity
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.length === 0 && (
                  <tr>
                    <td colSpan={5} className="py-3 text-muted-foreground">
                      This parent has no active variants.
                    </td>
                  </tr>
                )}
                {rows.map((row) => (
                  <tr key={row.item.id} className="border-b">
                    <td className="py-2 pr-3">{label(row)}</td>
                    <td className="py-2 pr-3 font-mono text-xs">
                      {row.item.sku ?? "—"}
                    </td>
                    <td className="py-2 pr-3 text-right">{row.on_hand}</td>
                    <td className="py-2 pr-3 text-right">
                      {formatINR(row.item.sale_price)}
                    </td>
                    <td className="py-2 text-right">
                      <label
                        htmlFor={`variant_qty_${row.item.id}`}
                        className="sr-only"
                      >
                        Quantity for {label(row)}
                      </label>
                      <input
                        id={`variant_qty_${row.item.id}`}
                        type="text"
                        inputMode="decimal"
                        value={quantities[row.item.id] ?? ""}
                        onChange={(e) =>
                          setQuantities((prev) => ({
                            ...prev,
                            [row.item.id]: e.target.value,
                          }))
                        }
                        className="min-h-11 w-24 rounded border border-input bg-background px-2 text-right text-sm"
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {invalid.length > 0 && (
          <p role="alert" className="text-xs text-destructive">
            Enter a positive quantity with up to three decimals, or clear the
            row.
          </p>
        )}

        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" className="min-h-11" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            className="min-h-11"
            disabled={chosen.length === 0 || invalid.length > 0}
            onClick={() => {
              onConfirm(chosen);
              setQuantities({});
              onClose();
            }}
          >
            Add {chosen.length} line{chosen.length === 1 ? "" : "s"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
