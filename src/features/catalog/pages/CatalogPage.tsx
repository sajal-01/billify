// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { Download, Plus, Ruler, Tag, Upload } from "lucide-react";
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
import { PageHeader } from "@/components/common/PageHeader";
import { TablePagination } from "@/components/common/TablePagination";
import { SearchInput } from "@/components/ui/search-input";
import { Button } from "@/components/ui/button";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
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
import { BulkEditItemsDialog } from "@/features/catalog/components/BulkEditItemsDialog";
import { BarcodeLabelDialog } from "@/features/catalog/components/BarcodeLabelDialog";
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
  const [bulkOpen, setBulkOpen] = useState(false);
  const [labelsOpen, setLabelsOpen] = useState(false);

  useEffect(() => {
    if (searchInput === debouncedSearch) return;
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput, debouncedSearch]);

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
  const selection = useTableSelection(items, (row) => row.id);
  const total = itemsQuery.data?.total ?? 0;

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("name", {
          header: "Name",
          cell: (info) => {
            const row = info.row.original;
            const label = info.getValue();
            const variantLabel = row.variant_attributes
              .map((attr) => attr.attribute_value)
              .join(" / ");
            return (
              <span className="flex flex-wrap items-center gap-1">
                <span>{label}</span>
                {row.parent_item_name && (
                  <span className="rounded border border-border px-1 text-[11px] text-muted-foreground">
                    Variant of {row.parent_item_name}
                    {variantLabel ? ` · ${variantLabel}` : ""}
                  </span>
                )}
                {row.is_variant_parent && (
                  <span className="rounded border border-border px-1 text-[11px]">
                    {row.variant_count} variants
                  </span>
                )}
              </span>
            );
          },
        }),
        columnHelper.accessor("sku", {
          header: "SKU",
          cell: (info) => info.getValue() ?? "—",
        }),
        columnHelper.accessor("category", {
          header: "Category",
          cell: (info) => info.getValue() ?? "—",
        }),
        columnHelper.accessor("brand", {
          header: "Brand",
          cell: (info) => info.getValue() ?? "—",
        }),
        columnHelper.accessor("mrp", {
          header: "MRP",
          cell: (info) => formatINR(info.getValue()),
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
    if (event.target !== event.currentTarget) return;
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
      category: "category",
      brand: "brand",
      sale_price: "sale_price",
      purchase_price: "purchase_price",
    };

  return (
    <section aria-label={t("navigation.catalog")} className="min-w-0 space-y-2">
      <PageHeader
        title={t("catalog.title")}
        description={t("catalog.subtitle")}
        actions={
          <>
          <Button
            type="button"
            variant="outline"
            onClick={() => setUnitsOpen(true)}
          >
            <Ruler className="size-4" aria-hidden="true" />
            {t("catalog.manageUnits")}
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={selection.mixed === false && !selection.all}
            onClick={() => setBulkOpen(true)}
          >
            <Tag className="size-4" aria-hidden="true" />
            Bulk edit
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => setImportOpen(true)}
          >
            <Upload className="size-4" aria-hidden="true" />
            {t("catalog.importCsv")}
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => void handleExportCsv()}
          >
            <Download className="size-4" aria-hidden="true" />
            {t("catalog.exportCsv")}
          </Button>
          <Button type="button" onClick={() => setCreateOpen(true)}>
            <Plus className="size-4" aria-hidden="true" />
            {t("catalog.addItem")}
          </Button>
          </>
        }
      />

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

      <div className="flex flex-wrap items-center gap-2">
        <SearchInput
          aria-label="Search items"
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          placeholder={t("catalog.searchPlaceholder")}
          className="min-h-11"
          wrapperClassName="min-w-0 flex-[1_1_13rem]"
        />
        <select
          aria-label="Filter by item status"
          value={activeFilter}
          onChange={(e) => {
            setActiveFilter(e.target.value as ItemListFilters["activeFilter"]);
            setOffset(0);
          }}
          className="min-h-11 max-w-full rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="active">Active only</option>
          <option value="inactive">Inactive only</option>
          <option value="all">All statuses</option>
        </select>
      </div>

      <label className="flex min-h-8 items-center justify-start gap-2 text-sm">
        <input
            type="checkbox"
            className="size-4 shrink-0"
            checked={lowStockOnly}
            onChange={(e) => {
              setLowStockOnly(e.target.checked);
              setOffset(0);
            }}
          />
        Low stock (reorder configured)
      </label>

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
          <div tabIndex={0}
            ref={scrollRef}
            className="table-scroll max-h-135 overflow-auto rounded-lg border border-border"
          >
            <table className="w-full text-left text-sm">
              <thead className="sticky top-0 z-10 border-b bg-muted">
                {table.getHeaderGroups().map((hg) => (
                  <tr key={hg.id}>
                    <TableSelectAll selection={selection} />
                    {hg.headers.map((header) => {
                      const sortKey = sortableHeaders[header.column.id];
                      return sortKey ? (
                        <SortableTableHeading
                          key={header.id}
                          direction={
                            sortBy === sortKey && !itemsQuery.isPlaceholderData
                              ? sortDir
                              : undefined
                          }
                          onSort={() => toggleSort(sortKey)}
                        >
                          <table.FlexRender header={header} />
                        </SortableTableHeading>
                      ) : (
                        <th
                          key={header.id}
                          scope="col"
                          className="p-2 font-semibold"
                        >
                          <table.FlexRender header={header} />
                        </th>
                      );
                    })}
                  </tr>
                ))}
              </thead>
              <tbody>
                {paddingTop > 0 && (
                  <tr aria-hidden="true">
                    <td
                      style={{ height: `${paddingTop}px` }}
                      colSpan={columns.length + 1}
                    />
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
                      onClick={(event) => {
                        if (
                          event.currentTarget.cells[0]?.contains(
                            event.target as Node,
                          )
                        ) {
                          return;
                        }
                        setEditingItem(item);
                      }}
                      onKeyDown={(e) => handleRowKeyDown(e, vRow.index, item)}
                      className="cursor-pointer border-b hover:bg-muted/60 focus-visible:bg-accent/15 focus-visible:outline-2 focus-visible:outline-accent"
                      style={{ height: `${ROW_HEIGHT}px` }}
                    >
                      <TableSelectRow
                        selection={selection}
                        rowId={item.id}
                        label={item.name}
                      />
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
                    <td
                      style={{ height: `${paddingBottom}px` }}
                      colSpan={columns.length + 1}
                    />
                  </tr>
                )}
              </tbody>
            </table>
          </div>

          <TablePagination
            total={total}
            offset={offset}
            pageSize={PAGE_SIZE}
            onPageChange={setOffset}
            disabled={itemsQuery.isPlaceholderData}
          />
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
              <div className="flex justify-between gap-2 border-t border-border pt-3">
                <button
                  type="button"
                  onClick={() => {
                    void handleToggleItemActive(editingItem);
                  }}
                  className="min-h-11"
                >
                  {editingItem.is_active ? "Deactivate item" : "Restore item"}
                </button>
                <Button
                  type="button"
                  variant="outline"
                  disabled={!editingItem.barcodes.some((b) => b.is_active)}
                  onClick={() => setLabelsOpen(true)}
                >
                  <Tag size={16} aria-hidden="true" />
                  Barcode labels
                </Button>
              </div>
            </div>
          )}
        </DialogContent>
      </Dialog>

      <BulkEditItemsDialog
        open={bulkOpen}
        onOpenChange={setBulkOpen}
        scope={scope}
        itemIds={items.filter((item) => selection.has(item.id)).map((i) => i.id)}
        onDone={(message) => {
          setBanner(message);
          selection.setAll(false);
        }}
      />

      {editingItem && (
        <BarcodeLabelDialog
          open={labelsOpen}
          onOpenChange={setLabelsOpen}
          items={[editingItem]}
        />
      )}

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
