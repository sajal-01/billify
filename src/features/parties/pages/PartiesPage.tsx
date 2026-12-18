// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { Download, Upload, UserPlus } from "lucide-react";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { useNavigate } from "react-router";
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
  exportPartiesCsv,
  usePartiesList,
  type PartyListFilters,
} from "@/features/parties/api/parties-api";
import { PartyForm } from "@/features/parties/components/PartyForm";
import { PartyCsvImportDialog } from "@/features/parties/components/PartyCsvImportDialog";
import { ImportedPartyOffersPanel } from "@/features/parties/components/ImportedPartyOffersPanel";
import type { PartyDto } from "@/types/generated/bindings";

const features = tableFeatures({});
const columnHelper = createColumnHelper<typeof features, PartyDto>();
const PAGE_SIZE = 100;
const ROW_HEIGHT = 48;

export function PartiesPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [partyType, setPartyType] =
    useState<PartyListFilters["partyType"]>("all");
  const [activeFilter, setActiveFilter] =
    useState<PartyListFilters["activeFilter"]>("active");
  const [sortBy, setSortBy] = useState<PartyListFilters["sortBy"]>("name");
  const [sortDir, setSortDir] = useState<PartyListFilters["sortDir"]>("asc");
  const [offset, setOffset] = useState(0);

  const [createOpen, setCreateOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [banner, setBanner] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

  useEffect(() => {
    if (searchInput === debouncedSearch) return;
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput, debouncedSearch]);

  const filters: PartyListFilters = useMemo(
    () => ({
      search: debouncedSearch,
      partyType,
      activeFilter,
      sortBy,
      sortDir,
      limit: PAGE_SIZE,
      offset,
    }),
    [debouncedSearch, partyType, activeFilter, sortBy, sortDir, offset],
  );

  const partiesQuery = usePartiesList(scope, filters);
  const items = useMemo(
    () => partiesQuery.data?.items ?? [],
    [partiesQuery.data?.items],
  );
  const selection = useTableSelection(items, (row) => row.id);
  const total = partiesQuery.data?.total ?? 0;

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("name", {
          header: "Name",
          cell: (info) => info.getValue(),
        }),
        columnHelper.accessor("party_type", {
          header: "Type",
          cell: (info) => info.getValue(),
        }),
        columnHelper.accessor("gstin", {
          header: "GSTIN",
          cell: (info) => info.getValue() ?? "Unregistered",
        }),
        columnHelper.accessor("billing_city", {
          header: "City",
          cell: (info) => info.getValue() ?? "—",
        }),
        columnHelper.accessor("opening_balance", {
          header: "Opening Balance",
          cell: (info) => {
            const row = info.row.original;
            return `${formatINR(row.opening_balance)} ${row.opening_balance_type.toUpperCase()}`;
          },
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
  const paddingTop =
    virtualItems.length > 0 ? (virtualItems[0]?.start ?? 0) : 0;
  const paddingBottom =
    virtualItems.length > 0
      ? virtualizer.getTotalSize() -
        (virtualItems[virtualItems.length - 1]?.end ?? 0)
      : 0;

  function toggleSort(col: PartyListFilters["sortBy"]) {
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
    partyId: string,
  ) {
    if (event.target !== event.currentTarget) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void navigate(`/parties/${partyId}`);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      rowRefs.current[Math.min(idx + 1, rows.length - 1)]?.focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      rowRefs.current[Math.max(idx - 1, 0)]?.focus();
    }
  }

  async function handleExportCsv() {
    setExportError(null);
    try {
      const csv = await exportPartiesCsv(filters);
      const blob = new Blob([csv], { type: "text/csv;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "parties.csv";
      a.click();
      URL.revokeObjectURL(url);
      setBanner("Parties exported to CSV.");
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError ? err.message : "Unable to export parties.",
      );
    }
  }

  const sortableHeaders: Record<
    string,
    PartyListFilters["sortBy"] | undefined
  > = {
    name: "name",
    party_type: "party_type",
    gstin: "gstin",
    opening_balance: "opening_balance",
  };

  return (
    <section aria-label={t("navigation.parties")} className="min-w-0 space-y-2">
      <PageHeader
        title={t("parties.title")}
        description={t("parties.subtitle")}
        actions={
          <>
          <Button type="button" onClick={() => setCreateOpen(true)}>
            <UserPlus className="size-4" aria-hidden="true" />
            {t("parties.addParty")}
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => setImportOpen(true)}
          >
            <Download className="size-4" aria-hidden="true" />

            {t("parties.importCsv")}
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => void handleExportCsv()}
          >
            <Upload className="size-4" aria-hidden="true" />
            {t("parties.exportCsv")}
          </Button>
          </>
        }
      />

      {banner && (
        <p
          role="status"
          className="rounded border border-success p-2 text-sm text-success"
        >
          {banner}
        </p>
      )}
      {exportError && (
        <p
          role="alert"
          className="rounded border border-destructive p-2 text-sm text-destructive"
        >
          {exportError}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <SearchInput
          aria-label="Search parties"
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          placeholder={t("parties.searchPlaceholder")}
          className="min-h-11"
          wrapperClassName="min-w-0 flex-[1_1_13rem]"
        />
        <div className="min-w-0">
          <label htmlFor="parties_active_filter" className="sr-only">
            Filter by status
          </label>
          <select
            id="parties_active_filter"
            value={activeFilter}
            onChange={(e) => {
              setActiveFilter(
                e.target.value as PartyListFilters["activeFilter"],
              );
              setOffset(0);
            }}
            className="min-h-11 max-w-full rounded-md border border-input bg-background px-3 py-2"
          >
            <option value="active">Active only</option>
            <option value="inactive">Inactive only</option>
            <option value="all">All statuses</option>
          </select>
        </div>
      </div>

      <Tabs
        value={partyType}
        onValueChange={(val) => {
          setPartyType(val as PartyListFilters["partyType"]);
          setOffset(0);
        }}
      >
        <TabsList aria-label="Filter by party type">
          <TabsTrigger value="all">All</TabsTrigger>
          <TabsTrigger value="customer">Customers</TabsTrigger>
          <TabsTrigger value="vendor">Vendors</TabsTrigger>
          <TabsTrigger value="both">Both</TabsTrigger>
        </TabsList>
        <TabsContent value={partyType} className="hidden" />
      </Tabs>

      {partiesQuery.isPending ? (
        <p role="status">{t("parties.loading")}</p>
      ) : partiesQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>{t("parties.errorLoad")}</p>
          <button
            type="button"
            onClick={() => {
              void partiesQuery.refetch();
            }}
          >
            {t("parties.retry")}
          </button>
        </div>
      ) : rows.length === 0 ? (
        <div className="diagnostic text-center">
          <p>{t("parties.empty")}</p>
          <button
            type="button"
            onClick={() => setCreateOpen(true)}
            className="bg-primary text-primary-foreground"
          >
            {t("parties.addParty")}
          </button>
        </div>
      ) : (
        <>
          <div tabIndex={0}
            ref={scrollRef}
            className="table-scroll max-h-[540px] overflow-auto rounded-lg border border-border"
          >
            <table className="w-full text-left text-sm">
              <thead className="sticky top-0 z-10 border-b bg-muted">
                {table.getHeaderGroups().map((headerGroup) => (
                  <tr key={headerGroup.id}>
                    <TableSelectAll selection={selection} />
                    {headerGroup.headers.map((header) => {
                      const sortKey = sortableHeaders[header.column.id];
                      return sortKey ? (
                        <SortableTableHeading
                          key={header.id}
                          direction={
                            sortBy === sortKey &&
                            !partiesQuery.isPlaceholderData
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
                  const party = row.original;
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
                        void navigate(`/parties/${party.id}`);
                      }}
                      onKeyDown={(e) =>
                        handleRowKeyDown(e, vRow.index, party.id)
                      }
                      className="cursor-pointer border-b hover:bg-muted/60 focus-visible:bg-accent/15 focus-visible:outline-2 focus-visible:outline-accent"
                      style={{ height: `${ROW_HEIGHT}px` }}
                    >
                      <TableSelectRow
                        selection={selection}
                        rowId={party.id}
                        label={party.name}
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
            disabled={partiesQuery.isPlaceholderData}
          />
        </>
      )}

      <Dialog open={createOpen} onOpenChange={setCreateOpen}>
        <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("parties.addParty")}</DialogTitle>
            <DialogDescription>
              Add a customer or vendor with GSTIN, addresses, and opening
              balance.
            </DialogDescription>
          </DialogHeader>
          <PartyForm
            onSuccess={(party, warnings) => {
              setCreateOpen(false);
              setBanner(
                warnings.length > 0
                  ? `Saved ${party.name}. Note: ${warnings.join(" ")}`
                  : `Saved ${party.name}.`,
              );
            }}
            onCancel={() => setCreateOpen(false)}
          />
        </DialogContent>
      </Dialog>

      <PartyCsvImportDialog
        open={importOpen}
        onOpenChange={setImportOpen}
        onImported={(count) => {
          setBanner(`Imported ${count} parties from CSV.`);
        }}
      />

      <ImportedPartyOffersPanel />
    </section>
  );
}
