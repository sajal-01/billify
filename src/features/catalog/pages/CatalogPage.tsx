// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  createColumnHelper,
  tableFeatures,
  useTable,
} from "@tanstack/react-table";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  exportItemsCsv,
  useDeactivateItem,
  useItemsList,
  useRestoreItem,
  type ItemListFilters,
} from "@/features/catalog/api/catalog-api";
import { ItemForm } from "@/features/catalog/components/ItemForm";
import { ItemCsvImportDialog } from "@/features/catalog/components/ItemCsvImportDialog";
import { UnitManagerDialog } from "@/features/catalog/components/UnitManagerDialog";
import type { ItemDto } from "@/types/generated/bindings";

const features = tableFeatures({});
const columnHelper = createColumnHelper<typeof features, ItemDto>();
const PAGE_SIZE = 100;
const ROW_HEIGHT = 48;

export function CatalogPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [itemType, setItemType] =
    useState<ItemListFilters["itemType"]>("all");
  const [activeFilter, setActiveFilter] =
    useState<ItemListFilters["activeFilter"]>("active");
  const [lowStockOnly, setLowStockOnly] = useState(false);
  const [sortBy, setSortBy] = useState<ItemListFilters["sortBy"]>("name");
  const [sortDir, setSortDir] = useState<ItemListFilters["sortDir"]>("asc");
  const [offset, setOffset] = useState(0);

  const [editingItem, setEditingItem] = useState<ItemDto | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [unitsOpen, setUnitsOpen] = useState(false);
  const [banner, setBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput]);

  const filters: ItemListFilters = useMemo(
    () => ({
      search: debouncedSearch,
      itemType,
      activeFilter,
      lowStockOnly,
      sortBy,
      sortDir,
      limit: PAGE_SIZE,
      offset,
    }),
    [
      debouncedSearch,
      itemType,
      activeFilter,
      lowStockOnly,
      sortBy,
      sortDir,
      offset,
    ],
  );

  const itemsQuery = useItemsList(scope, filters);
  const deactivateItem = useDeactivateItem(scope);
  const restoreItem = useRestoreItem(scope);

  const items = useMemo(
    () => itemsQuery.data?.items ?? [],
    [itemsQuery.data?.items],
  );
  const total = itemsQuery.data?.total ?? 0;

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("name", {
          header: "Name",
          cell: (info) => info.getValue(),
        }),
        columnHelper.accessor("sku", {
          header: "SKU",
          cell: (info) => info.getValue() ?? "—",
        }),
        columnHelper.accessor("hsn_sac_code", {
          header: "HSN/SAC",
          cell: (info) => info.getValue() ?? "—",
        }),
        columnHelper.accessor("unit_code", {
          header: "Unit",
          cell: (info) => info.getValue(),
        }),
        columnHelper.accessor("tax_rate_bps", {
          header: "GST",
          cell: (info) => {
            const bps = info.getValue();
            if (bps == null) return "—";
            return `${(bps / 100).toFixed(bps % 100 === 0 ? 0 : 2)}%`;
          },
        }),
        columnHelper.accessor("sale_price", {
          header: "Sale Price",
          cell: (info) => formatINR(info.getValue()),
        }),
        columnHelper.accessor("purchase_price", {
          header: "Purchase Price",
          cell: (info) => formatINR(info.getValue()),
        }),
      ]),
    [],
  );

  const table = useTable({
    features,
    columns,
    data: items,
  });

  const rows = table.getRowModel().rows;
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const rowRefs = useRef<(HTMLTableRowElement | null)[]>([]);

  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
    initialRect: { width: 800, height: 480 },
  });

  const virtualItems = virtualizer.getVirtualItems();
  const visibleItems =
    virtualItems.length > 0
      ? virtualItems.map((v) => ({ index: v.index }))
      : rows.slice(0, 50).map((_, index) => ({ index }));
  const paddingTop = virtualItems.length > 0 ? (virtualItems[0]?.start ?? 0) : 0;
  const paddingBottom =
    virtualItems.length > 0
      ? virtualizer.getTotalSize() -
        (virtualItems[virtualItems.length - 1]?.end ?? 0)
      : 0;

  function toggleSort(col: ItemListFilters["sortBy"]) {
    if (sortBy === col) {
      setSortDir((d) => (d === "asc" ? "desc" : "asc"));
    } else {
      setSortBy(col);
      setSortDir("asc");
    }
    setOffset(0);
  }

  function handleRowKeyDown(
    event: KeyboardEvent<HTMLTableRowElement>,
    idx: number,
    item: ItemDto,
  ) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      setEditingItem(item);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      rowRefs.current[Math.min(idx + 1, rows.length - 1)]?.focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      rowRefs.current[Math.max(idx - 1, 0)]?.focus();
    }
  }

  async function handleExportCsv() {
    setErrorBanner(null);
    try {
      const csv = await exportItemsCsv(filters);
      const blob = new Blob([csv], { type: "text/csv;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "items.csv";
      a.click();
      URL.revokeObjectURL(url);
      setBanner("Items exported to CSV.");
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError ? err.message : "Unable to export items.",
      );
    }
  }

  async function handleToggleItemActive(item: ItemDto) {
    setErrorBanner(null);
    setBanner(null);
    try {
      if (item.is_active) {
        await deactivateItem.mutateAsync(item.id);
        setBanner(`Deactivated ${item.name}.`);
      } else {
        await restoreItem.mutateAsync(item.id);
        setBanner(`Restored ${item.name}.`);
      }
      setEditingItem(null);
    } catch (err: unknown) {
      setErrorBanner(
        err instanceof IpcError ? err.message : "Action failed. Try again.",
      );
    }
  }

  const sortableHeaders: Record<string, ItemListFilters["sortBy"] | undefined> =
    {
      name: "name",
      sku: "sku",
      sale_price: "sale_price",
      purchase_price: "purchase_price",
    };

  return (
    <section aria-label={t("navigation.catalog")} className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="m-0">{t("catalog.title")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            {t("catalog.subtitle")}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => setUnitsOpen(true)}
            className="min-h-[44px] min-w-[44px]"
          >
            {t("catalog.manageUnits")}
          </button>
          <button
            type="button"
            onClick={() => setImportOpen(true)}
            className="min-h-[44px] min-w-[44px]"
          >
            {t("catalog.importCsv")}
          </button>
          <button
            type="button"
            onClick={() => {
              void handleExportCsv();
            }}
            className="min-h-[44px] min-w-[44px]"
          >
            {t("catalog.exportCsv")}
          </button>
          <button
            type="button"
            onClick={() => setCreateOpen(true)}
            className="min-h-[44px] min-w-[44px] bg-primary text-primary-foreground"
          >
            {t("catalog.addItem")}
          </button>
        </div>
      </div>

      {banner && (
        <p role="status" className="rounded border border-success p-2 text-sm text-success">
          {banner}
        </p>
      )}
      {errorBanner && (
        <p role="alert" className="rounded border border-destructive p-2 text-sm text-destructive">
          {errorBanner}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-[220px] flex-1">
          <label htmlFor="items_search" className="sr-only">
            Search items
          </label>
          <input
            id="items_search"
            type="search"
            value={searchInput}
            onChange={(e) => setSearchInput(e.target.value)}
            placeholder={t("catalog.searchPlaceholder")}
            className="min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
          />
        </div>

        <Tabs
          value={itemType}
          onValueChange={(val) => {
            setItemType(val as ItemListFilters["itemType"]);
            setOffset(0);
          }}
        >
          <TabsList aria-label="Filter by item type">
            <TabsTrigger value="all">All</TabsTrigger>
            <TabsTrigger value="goods">Goods</TabsTrigger>
            <TabsTrigger value="services">Services</TabsTrigger>
          </TabsList>
          <TabsContent value={itemType} className="hidden" />
        </Tabs>

        <select
          aria-label="Filter by item status"
          value={activeFilter}
          onChange={(e) => {
            setActiveFilter(e.target.value as ItemListFilters["activeFilter"]);
            setOffset(0);
          }}
          className="min-h-[44px] rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="active">Active only</option>
          <option value="inactive">Inactive only</option>
          <option value="all">All statuses</option>
        </select>

        <label className="flex min-h-[44px] items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={lowStockOnly}
            onChange={(e) => {
              setLowStockOnly(e.target.checked);
              setOffset(0);
            }}
          />
          Low stock (reorder configured)
        </label>
      </div>

      {itemsQuery.isPending ? (
        <p role="status">{t("catalog.loading")}</p>
      ) : itemsQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>{t("catalog.errorLoad")}</p>
          <button
            type="button"
            onClick={() => {
              void itemsQuery.refetch();
            }}
          >
            {t("catalog.retry")}
          </button>
        </div>
      ) : rows.length === 0 ? (
        <div className="diagnostic text-center">
          <p>{t("catalog.empty")}</p>
          <button
            type="button"
            onClick={() => setCreateOpen(true)}
            className="bg-primary text-primary-foreground"
          >
            {t("catalog.addItem")}
          </button>
        </div>
      ) : (
        <>
          <div
            ref={scrollRef}
            className="max-h-[540px] overflow-auto rounded-lg border border-border"
          >
            <table className="w-full text-left text-sm">
              <thead className="sticky top-0 z-10 border-b bg-muted">
                {table.getHeaderGroups().map((hg) => (
                  <tr key={hg.id}>
                    {hg.headers.map((header) => {
                      const sortKey = sortableHeaders[header.column.id];
                      const isSorted = sortKey !== undefined && sortBy === sortKey;
                      return (
                        <th
                          key={header.id}
                          aria-sort={
                            isSorted
                              ? sortDir === "asc"
                                ? "ascending"
                                : "descending"
                              : undefined
                          }
                          className="p-2 font-semibold"
                        >
                          {sortKey ? (
                            <button
                              type="button"
                              onClick={() => toggleSort(sortKey)}
                              className="min-h-[44px] border-0 bg-transparent px-1 font-semibold"
                            >
                              <table.FlexRender header={header} />
                              {isSorted ? (sortDir === "asc" ? " ↑" : " ↓") : ""}
                            </button>
                          ) : (
                            <table.FlexRender header={header} />
                          )}
                        </th>
                      );
                    })}
                  </tr>
                ))}
              </thead>
              <tbody>
                {paddingTop > 0 && (
                  <tr aria-hidden="true">
                    <td style={{ height: `${paddingTop}px` }} colSpan={7} />
                  </tr>
                )}
                {visibleItems.map((vRow) => {
                  const row = rows[vRow.index];
                  if (!row) return null;
                  const item = row.original;
                  return (
                    <tr
                      key={row.id}
                      ref={(el) => {
                        rowRefs.current[vRow.index] = el;
                      }}
                      tabIndex={0}
                      onClick={() => setEditingItem(item)}
                      onKeyDown={(e) => handleRowKeyDown(e, vRow.index, item)}
                      className="cursor-pointer border-b hover:bg-muted/60 focus-visible:bg-accent/15 focus-visible:outline-2 focus-visible:outline-accent"
                      style={{ height: `${ROW_HEIGHT}px` }}
                    >
                      {row.getAllCells().map((cell) => (
                        <td key={cell.id} className="px-3 py-2">
                          <table.FlexRender cell={cell} />
                        </td>
                      ))}
                    </tr>
                  );
                })}
                {paddingBottom > 0 && (
                  <tr aria-hidden="true">
                    <td style={{ height: `${paddingBottom}px` }} colSpan={7} />
                  </tr>
                )}
              </tbody>
            </table>
          </div>

          <div className="flex items-center justify-between text-sm text-muted-foreground">
            <span>
              Showing {offset + 1}–{Math.min(offset + rows.length, total)} of{" "}
              {total}
            </span>
            <div className="flex gap-2">
              <button
                type="button"
                disabled={offset === 0}
                onClick={() => setOffset((o) => Math.max(0, o - PAGE_SIZE))}
              >
                Previous
              </button>
              <button
                type="button"
                disabled={offset + PAGE_SIZE >= total}
                onClick={() => setOffset((o) => o + PAGE_SIZE)}
              >
                Next
              </button>
            </div>
          </div>
        </>
      )}

      <Dialog open={createOpen} onOpenChange={setCreateOpen}>
        <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("catalog.addItem")}</DialogTitle>
            <DialogDescription>
              Create a product or service with HSN/SAC, unit, and GST slab.
            </DialogDescription>
          </DialogHeader>
          <ItemForm
            onSuccess={(item) => {
              setCreateOpen(false);
              setBanner(`Saved ${item.name}.`);
            }}
            onCancel={() => setCreateOpen(false)}
          />
        </DialogContent>
      </Dialog>

      <Dialog
        open={editingItem !== null}
        onOpenChange={(open) => {
          if (!open) setEditingItem(null);
        }}
      >
        <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("catalog.editItem")}</DialogTitle>
            <DialogDescription>
              Updating tax rate or HSN applies to future documents only; posted
              invoices retain their original snapshot.
            </DialogDescription>
          </DialogHeader>
          {editingItem && (
            <div className="space-y-4">
              <ItemForm
                initialItem={editingItem}
                onSuccess={(item) => {
                  setEditingItem(null);
                  setBanner(`Updated ${item.name}.`);
                }}
                onCancel={() => setEditingItem(null)}
              />
              <div className="flex justify-start border-t border-border pt-3">
                <button
                  type="button"
                  onClick={() => {
                    void handleToggleItemActive(editingItem);
                  }}
                  className="min-h-[44px]"
                >
                  {editingItem.is_active ? "Deactivate item" : "Restore item"}
                </button>
              </div>
            </div>
          )}
        </DialogContent>
      </Dialog>

      <UnitManagerDialog open={unitsOpen} onOpenChange={setUnitsOpen} />

      <ItemCsvImportDialog
        open={importOpen}
        onOpenChange={setImportOpen}
        onImported={(count) => {
          setBanner(`Imported ${count} items from CSV.`);
        }}
      />
    </section>
  );
}
