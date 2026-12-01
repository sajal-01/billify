// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Link, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import {
  createColumnHelper,
  tableFeatures,
  useTable,
} from "@tanstack/react-table";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useDuplicateSalesInvoice,
  useSalesInvoicesList,
  type SalesListFilters,
} from "@/features/sales/api/sales-api";
import type { SalesInvoiceSummaryDto } from "@/types/generated/bindings";

const features = tableFeatures({});
const columnHelper = createColumnHelper<typeof features, SalesInvoiceSummaryDto>();
const PAGE_SIZE = 100;
const ROW_HEIGHT = 52;

function statusChipClass(status: string): string {
  switch (status) {
    case "issued":
      return "border-success text-success";
    case "cancelled":
      return "border-destructive text-destructive";
    default:
      return "border-border text-muted-foreground";
  }
}

function todayISO(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function SalesPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".sales-page-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [docType, setDocType] =
    useState<SalesListFilters["docType"]>("all");
  const [status, setStatus] = useState<SalesListFilters["status"]>("all");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [sortBy, setSortBy] = useState<SalesListFilters["sortBy"]>("doc_date");
  const [sortDir, setSortDir] = useState<SalesListFilters["sortDir"]>("desc");
  const [offset, setOffset] = useState(0);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput]);

  const filters: SalesListFilters = useMemo(
    () => ({
      docType,
      status,
      partyId: "",
      dateFrom,
      dateTo,
      search: debouncedSearch,
      sortBy,
      sortDir,
      limit: PAGE_SIZE,
      offset,
    }),
    [docType, status, dateFrom, dateTo, debouncedSearch, sortBy, sortDir, offset],
  );

  const listQuery = useSalesInvoicesList(scope, filters);
  const duplicateMutation = useDuplicateSalesInvoice(scope);
  const items = useMemo(
    () => listQuery.data?.items ?? [],
    [listQuery.data?.items],
  );
  const total = listQuery.data?.total ?? 0;

  async function handleQuickDuplicate(sourceId: string) {
    if (!financialYearId) return;
    setActionError(null);
    try {
      const dup = await duplicateMutation.mutateAsync({
        sourceId,
        targetDocDate: todayISO(),
        targetFinancialYearId: financialYearId,
      });
      void navigate(`/sales/${dup.id}/edit`);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Unable to duplicate document.",
      );
    }
  }

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("doc_number", {
          header: "Number",
          cell: (info) => {
            const row = info.row.original;
            return (
              <div>
                <div className="font-medium">
                  {info.getValue() ?? "Draft"}
                </div>
                <div className="text-xs text-muted-foreground">
                  {row.doc_type.replace(/_/g, " ")}
                </div>
              </div>
            );
          },
        }),
        columnHelper.accessor("doc_date", {
          header: "Date",
          cell: (info) => formatDate(info.getValue()),
        }),
        columnHelper.accessor("party_name_snapshot", {
          header: "Party",
          cell: (info) => info.getValue(),
        }),
        columnHelper.accessor("status", {
          header: "Status",
          cell: (info) => {
            const st = info.getValue();
            return (
              <span
                className={`inline-block rounded border px-2 py-0.5 text-xs font-medium uppercase ${statusChipClass(st)}`}
              >
                {st}
              </span>
            );
          },
        }),
        columnHelper.accessor("grand_total", {
          header: "Total",
          cell: (info) => formatINR(info.getValue()),
        }),
        columnHelper.display({
          id: "actions",
          header: "Actions",
          cell: (info) => {
            const row = info.row.original;
            return (
              <div
                className="flex gap-1"
                onClick={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  onClick={() =>
                    void navigate(
                      row.status === "draft"
                        ? `/sales/${row.id}/edit`
                        : `/sales/${row.id}`,
                    )
                  }
                  className="min-h-11 min-w-11 text-xs"
                >
                  {row.status === "draft" ? "Edit" : "View"}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    void handleQuickDuplicate(row.id);
                  }}
                  className="min-h-11 min-w-11 text-xs"
                >
                  Duplicate
                </button>
              </div>
            );
          },
        }),
      ]),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [financialYearId],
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

  function toggleSort(col: SalesListFilters["sortBy"]) {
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
    row: SalesInvoiceSummaryDto,
  ) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void navigate(
        row.status === "draft" ? `/sales/${row.id}/edit` : `/sales/${row.id}`,
      );
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      rowRefs.current[Math.min(idx + 1, rows.length - 1)]?.focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      rowRefs.current[Math.max(idx - 1, 0)]?.focus();
    }
  }

  const sortableHeaders: Record<string, SalesListFilters["sortBy"] | undefined> =
    {
      doc_number: "doc_number",
      doc_date: "doc_date",
      party_name_snapshot: "party_name",
      status: "status",
      grand_total: "grand_total",
    };

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.sales")}
      className="sales-page-reveal space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="m-0">{t("navigation.sales")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            {t("sales.subtitle")}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Link
            to="/sales/new"
            className="inline-flex min-h-11 min-w-11 items-center rounded-lg border border-border bg-primary px-4 py-2 text-sm font-medium text-primary-foreground"
          >
            {t("sales.newInvoice")}
          </Link>
          <Link
            to="/sales/new?template=construction_work"
            className="inline-flex min-h-11 items-center rounded-lg border border-border px-3 py-2 text-xs font-medium hover:bg-muted"
          >
            + Work Invoice
          </Link>
          <Link
            to="/sales/new?docType=proforma_invoice"
            className="inline-flex min-h-11 items-center rounded-lg border border-border px-3 py-2 text-xs font-medium hover:bg-muted"
          >
            + Proforma
          </Link>
          <Link
            to="/sales/new?docType=quotation"
            className="inline-flex min-h-11 items-center rounded-lg border border-border px-3 py-2 text-xs font-medium hover:bg-muted"
          >
            + Quotation
          </Link>
          <Link
            to="/sales/new?docType=delivery_challan"
            className="inline-flex min-h-11 items-center rounded-lg border border-border px-3 py-2 text-xs font-medium hover:bg-muted"
          >
            + Delivery Challan
          </Link>
        </div>
      </div>

      {actionError && (
        <p role="alert" className="rounded border border-destructive p-2 text-sm text-destructive">
          {actionError}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-[220px] flex-1">
          <label htmlFor="sales_search" className="sr-only">
            Search sales documents
          </label>
          <input
            id="sales_search"
            type="search"
            value={searchInput}
            onChange={(e) => setSearchInput(e.target.value)}
            placeholder={t("sales.searchPlaceholder")}
            className="min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
          />
        </div>

        <Tabs
          value={docType}
          onValueChange={(val) => {
            setDocType(val as SalesListFilters["docType"]);
            setOffset(0);
          }}
          className="max-w-full"
        >
          <TabsList aria-label="Filter by document type">
            <TabsTrigger value="all">All</TabsTrigger>
            <TabsTrigger value="sales_invoice">Invoices</TabsTrigger>
            <TabsTrigger value="proforma_invoice">Proforma</TabsTrigger>
            <TabsTrigger value="quotation">Quotations</TabsTrigger>
            <TabsTrigger value="delivery_challan">Challans</TabsTrigger>
            <TabsTrigger value="credit_note">Credit Notes</TabsTrigger>
            <TabsTrigger value="debit_note">Debit Notes</TabsTrigger>
          </TabsList>
          <TabsContent value={docType} className="hidden" />
        </Tabs>

        <select
          aria-label="Filter by status"
          value={status}
          onChange={(e) => {
            setStatus(e.target.value as SalesListFilters["status"]);
            setOffset(0);
          }}
          className="min-h-11 rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="all">All statuses</option>
          <option value="draft">Draft</option>
          <option value="issued">Issued</option>
          <option value="cancelled">Cancelled</option>
        </select>

        <input
          type="date"
          aria-label="Date from"
          value={dateFrom}
          onChange={(e) => {
            setDateFrom(e.target.value);
            setOffset(0);
          }}
          className="min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
        />
        <input
          type="date"
          aria-label="Date to"
          value={dateTo}
          onChange={(e) => {
            setDateTo(e.target.value);
            setOffset(0);
          }}
          className="min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
        />
      </div>

      {listQuery.isPending ? (
        <p role="status">{t("sales.loading")}</p>
      ) : listQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>{t("sales.errorLoad")}</p>
          <button
            type="button"
            onClick={() => {
              void listQuery.refetch();
            }}
          >
            {t("sales.retry")}
          </button>
        </div>
      ) : rows.length === 0 ? (
        <div className="diagnostic text-center">
          <p>{t("sales.empty")}</p>
          <Link
            to="/sales/new"
            className="inline-flex min-h-11 items-center rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground"
          >
            {t("sales.newInvoice")}
          </Link>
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
                              className="min-h-11 border-0 bg-transparent px-1 font-semibold"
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
                    <td style={{ height: `${paddingTop}px` }} colSpan={6} />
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
                      onClick={() => {
                        void navigate(
                          item.status === "draft"
                            ? `/sales/${item.id}/edit`
                            : `/sales/${item.id}`,
                        );
                      }}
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
                    <td style={{ height: `${paddingBottom}px` }} colSpan={6} />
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
    </section>
  );
}
