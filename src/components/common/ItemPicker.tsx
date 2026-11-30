// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import { Command } from "cmdk";
import { formatINR } from "@/lib/format";
import { useUIStore } from "@/stores/ui-store";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import { useStockOnHandMap } from "@/features/inventory/api/inventory-api";
import type { ItemDto } from "@/types/generated/bindings";

export type ItemPickerProps = {
  selectedItemId?: string | null;
  onSelect: (item: ItemDto) => void;
  placeholder?: string;
};

/**
 * Keyboard-first item combobox for invoice and order line entry.
 * Shows sale price, unit code, GST rate, and a stock-status placeholder.
 */
export function ItemPicker({
  selectedItemId,
  onSelect,
  placeholder = "Type item name, SKU, or HSN…",
}: ItemPickerProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [search, setSearch] = useState("");
  const [debounced, setDebounced] = useState("");

  useEffect(() => {
    const timer = setTimeout(() => setDebounced(search), 150);
    return () => clearTimeout(timer);
  }, [search]);

  const itemsQuery = useItemsList(scope, {
    search: debounced,
    itemType: "all",
    activeFilter: "active",
    lowStockOnly: false,
    sortBy: "name",
    sortDir: "asc",
    limit: 50,
    offset: 0,
  });
  const { map: stockMap } = useStockOnHandMap(scope);

  const items = itemsQuery.data?.items ?? [];

  return (
    <div className="rounded-md border border-border bg-popover p-2">
      <Command label="Select catalog item" shouldFilter={false}>
        <Command.Input
          value={search}
          onValueChange={setSearch}
          placeholder={placeholder}
          aria-label="Search catalog items"
        />
        <Command.List className="max-h-56 overflow-auto">
          <Command.Empty className="p-2 text-xs text-muted-foreground">
            {itemsQuery.isPending
              ? "Searching items…"
              : "No active items found."}
          </Command.Empty>
          {items.map((item) => {
            const stockEntry = stockMap.get(item.id);
            const stockLabel = item.is_service
              ? "Service"
              : !item.track_stock
                ? "Stock: Untracked"
                : stockEntry
                  ? `Stock: ${stockEntry.current_stock} ${item.unit_code}${stockEntry.is_low_stock ? " (Low)" : ""}`
                  : "Stock: Tracked";
            return (
              <Command.Item
                key={item.id}
                value={`${item.name} ${item.sku ?? ""} ${item.hsn_sac_code ?? ""}`}
                data-active-selection={
                  selectedItemId === item.id ? "true" : undefined
                }
                onSelect={() => onSelect(item)}
                className="flex items-center justify-between gap-2"
              >
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm font-medium">
                    {item.name}
                    {item.sku ? ` (${item.sku})` : ""}
                  </div>
                  <div className="text-xs text-muted-foreground">
                    {item.unit_code} · {stockLabel}
                  </div>
                </div>
                <div className="text-right text-xs font-medium">
                  <div>{formatINR(item.sale_price)}</div>
                  {item.tax_rate_bps != null && (
                    <div className="text-muted-foreground">
                      GST{" "}
                      {(item.tax_rate_bps / 100).toFixed(
                        item.tax_rate_bps % 100 === 0 ? 0 : 2,
                      )}
                      %
                    </div>
                  )}
                </div>
              </Command.Item>
            );
          })}
        </Command.List>
      </Command>
    </div>
  );
}
