// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useRef, useState } from "react";
import { Command } from "cmdk";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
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
  const [scanValue, setScanValue] = useState("");
  const [scanError, setScanError] = useState<string | null>(null);
  const [scanPending, setScanPending] = useState(false);
  const scanRef = useRef<HTMLInputElement>(null);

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

  async function handleScan() {
    const code = scanValue.trim();
    if (!code) return;
    setScanError(null);
    setScanPending(true);
    try {
      const found = await unwrapCommand(commands.findItemByBarcode(code));
      if (!found) {
        setScanError(`No active item has barcode ${code}.`);
        return;
      }
      onSelect(found);
      setScanValue("");
    } catch {
      setScanError("Unable to look up that barcode.");
    } finally {
      setScanPending(false);
      scanRef.current?.focus();
    }
  }

  return (
    <div className="rounded-md border border-border bg-popover p-2">
      <div className="mb-2">
        <label htmlFor="item_scan_barcode" className="block text-xs font-medium">
          Scan barcode
        </label>
        <input
          id="item_scan_barcode"
          ref={scanRef}
          type="text"
          autoComplete="off"
          value={scanValue}
          disabled={scanPending}
          placeholder="Scan or type a barcode, then press Enter"
          className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm font-mono"
          onChange={(event) => setScanValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void handleScan();
            }
          }}
        />
        {scanError && (
          <p role="alert" aria-live="assertive" className="mt-1 text-xs text-destructive">
            {scanError}
          </p>
        )}
      </div>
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
