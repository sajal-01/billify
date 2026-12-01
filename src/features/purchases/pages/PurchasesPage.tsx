// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useRef, useState, useEffect, type KeyboardEvent } from "react";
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
import { useUIStore } from "@/stores/ui-store";
import {
  usePurchaseBillsList,
  type PurchaseListFilters,
} from "@/features/purchases/api/purchases-api";
import type { PurchaseBillSummaryDto } from "@/types/generated/bindings";

const features = tableFeatures({});
const columnHelper = createColumnHelper<
  typeof features,
  PurchaseBillSummaryDto
>();
const PAGE_SIZE = 100;
const ROW_HEIGHT = 56;

function statusChipClass(status: string): string {
  switch (status) {
    case "posted":
      return "border-success text-success";
    case "cancelled":
      return "border-destructive text-destructive";
    default:
      return "border-border text-muted-foreground";
  }
}

export function PurchasesPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".purchases-page-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [docType, setDocType] =
    useState<PurchaseListFilters["docType"]>("all");
  const [status, setStatus] = useState<PurchaseListFilters["status"]>("all");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [sortBy, setSortBy] =
    useState<PurchaseListFilters["sortBy"]>("bill_date");
  const [sortDir, setSortDir] =
    useState<PurchaseListFilters["sortDir"]>("desc");
  const [offset, setOffset] = useState(0);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput]);

  const filters: PurchaseListFilters = useMemo(
    () => ({
      docType,
      status,
      vendorId: "",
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

  const listQuery = usePurchaseBillsList(scope, filters);
  const items = useMemo(
    () => listQuery.data?.items ?? [],
    [listQuery.data?.items],
  );
  const total = listQuery.data?.total ?? 0;

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor("vendor_invoice_no", {
          header: "Vendor Inv # / Ref",
          cell: (info) => {
            const row = info.row.original;
            return (
              <div>
                <div className="font-medium">{info.getValue()}</div>
                <div className="text-xs text-muted-foreground">
                  {row.doc_number ?? "Draft"} · {row.doc_type.replace(/_/g, " ")}
                </div>
              </div>
            );
          },
        }),
        columnHelper.accessor("bill_date", {
          header: "Bill Date",
          cell: (info) => formatDate(info.getValue()),
        }),
        columnHelper.accessor("vendor_name_snapshot", {
          header: "Vendor",
          cell: (info) => {
            const row = info.row.original;
            return (
              <div>
                <div>{info.getValue()}</div>
                {row.is_reverse_charge && (
                  <span className="inline-block rounded border border-warning px-1.5 py-0.5 text-[10px] font-medium">
                    RCM
                  </span>
                )}
              </div>
            );
          },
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
        columnHelper.accessor("eligible_itc", {
          header: "Eligible ITC",
          cell: (info) => formatINR(info.getValue()),
        }),
        columnHelper.accessor("vendor_payable", {
          header: "Vendor Payable",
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
                        ? `/purchases/${row.id}/edit`
                        : `/purchases/${row.id}`,
                    )
                  }
                  className="min-h-11 min-w-11 text-xs"
                >
                  {row.status === "draft" ? "Edit" : "View"}
                </button>
              </div>
            );
          },
        }),
      ]),
    [navigate],
  );

  const table = useTable({
    features,
    data: items,
    columns,
  });

  const rows = table.getRowModel().rows;
  const scrollRef = useRef<HTMLDivElement | null>(null);
  // eslint-disable-next-line react-hooks/incompatible-library
  const rowVirtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
    initialRect: { width: 800, height: 480 },
  });
  const virtualItems = rowVirtualizer.getVirtualItems();
  const visibleItems =
    virtualItems.length > 0
      ? virtualItems
      : rows.slice(0, 50).map((_, index) => ({
          index,
          start: index * ROW_HEIGHT,
          size: ROW_HEIGHT,
        }));

  function onRowKeyDown(
    event: KeyboardEvent<HTMLDivElement>,
    row: PurchaseBillSummaryDto,
  ) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void navigate(
        row.status === "draft"
          ? `/purchases/${row.id}/edit`
          : `/purchases/${row.id}`,
      );
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label={t("navigation.purchases")}
      className="purchases-page-reveal space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="m-0">{t("navigation.purchases")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            Record vendor bills, reverse-charge supplies, Section 17(5) ITC
            classification, and purchase returns.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Link
            to="/purchases/new"
            className="inline-flex min-h-11 min-w-11 items-center rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground"
          >
            + Record purchase bill
          </Link>
          <Link
            to="/purchases/new?docType=purchase_order"
            className="inline-flex min-h-11 items-center rounded-lg border border-border px-4 py-2 text-sm font-medium hover:bg-muted"
          >
            + New Purchase Order
          </Link>
        </div>
      </div>

      <Tabs
        value={docType}
        onValueChange={(val) => {
          setDocType(val as PurchaseListFilters["docType"]);
          setOffset(0);
        }}
      >
        <TabsList>
          <TabsTrigger value="all">
            All
          </TabsTrigger>
          <TabsTrigger value="purchase_bill">
            Purchase Bills
          </TabsTrigger>
          <TabsTrigger value="purchase_order">
            Purchase Orders
          </TabsTrigger>
          <TabsTrigger value="purchase_return">
            Purchase Returns (Debit Notes)
          </TabsTrigger>
        </TabsList>

        <TabsContent value={docType} className="mt-3 space-y-3">
          <div className="diagnostic grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
            <div>
              <label
                htmlFor="purchases_search"
                className="block text-xs font-medium"
              >
                Search vendor / bill no
              </label>
              <input
                id="purchases_search"
                type="search"
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                placeholder="Vendor, bill no, GSTIN…"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label
                htmlFor="purchases_status"
                className="block text-xs font-medium"
              >
                Status
              </label>
              <select
                id="purchases_status"
                value={status}
                onChange={(e) => {
                  setStatus(e.target.value as PurchaseListFilters["status"]);
                  setOffset(0);
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="all">All statuses</option>
                <option value="draft">Draft</option>
                <option value="posted">Posted</option>
                <option value="cancelled">Cancelled</option>
              </select>
            </div>

            <div>
              <label
                htmlFor="purchases_date_from"
                className="block text-xs font-medium"
              >
                From date
              </label>
              <input
                id="purchases_date_from"
                type="date"
                value={dateFrom}
                onChange={(e) => {
                  setDateFrom(e.target.value);
                  setOffset(0);
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label
                htmlFor="purchases_date_to"
                className="block text-xs font-medium"
              >
                To date
              </label>
              <input
                id="purchases_date_to"
                type="date"
                value={dateTo}
                onChange={(e) => {
                  setDateTo(e.target.value);
                  setOffset(0);
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label
                htmlFor="purchases_sort"
                className="block text-xs font-medium"
              >
                Sort by
              </label>
              <div className="mt-1 flex gap-1">
                <select
                  id="purchases_sort"
                  value={sortBy}
                  onChange={(e) => {
                    setSortBy(e.target.value as PurchaseListFilters["sortBy"]);
                    setOffset(0);
                  }}
                  className="min-h-11 flex-1 rounded-md border border-input bg-background px-2 py-2 text-sm"
                >
                  <option value="bill_date">Bill Date</option>
                  <option value="vendor_invoice_no">Vendor Inv #</option>
                  <option value="vendor_name">Vendor</option>
                  <option value="grand_total">Amount</option>
                  <option value="status">Status</option>
                </select>
                <button
                  type="button"
                  onClick={() =>
                    setSortDir((d) => (d === "desc" ? "asc" : "desc"))
                  }
                  aria-label="Toggle sort direction"
                  className="min-h-11 min-w-11 text-xs"
                >
                  {sortDir === "desc" ? "↓" : "↑"}
                </button>
              </div>
            </div>
          </div>

          {listQuery.isPending ? (
            <p role="status">Loading purchase register…</p>
          ) : listQuery.isError ? (
            <p role="alert" className="text-destructive">
              Failed to load purchase bills.
            </p>
          ) : rows.length === 0 ? (
            <div className="diagnostic text-center text-sm text-muted-foreground">
              <p className="m-0 mb-2">
                No purchase bills found matching the current filters.
              </p>
              <Link to="/purchases/new" className="text-primary underline">
                Record your first vendor bill
              </Link>
            </div>
          ) : (
            <div className="diagnostic overflow-hidden p-0">
              <div
                className="grid grid-cols-7 border-b border-border bg-muted px-3 py-2 text-xs font-medium uppercase text-muted-foreground"
                role="row"
              >
                <span>Vendor Inv # / Ref</span>
                <span>Bill Date</span>
                <span>Vendor</span>
                <span>Status</span>
                <span>Eligible ITC</span>
                <span>Vendor Payable</span>
                <span>Actions</span>
              </div>

              <div
                ref={scrollRef}
                role="grid"
                aria-label="Purchase bills table"
                className="relative max-h-[520px] overflow-auto"
              >
                <div
                  style={{
                    height: `${Math.max(rowVirtualizer.getTotalSize(), visibleItems.length * ROW_HEIGHT)}px`,
                    position: "relative",
                  }}
                >
                  {visibleItems.map((virtualRow) => {
                    const row = rows[virtualRow.index];
                    if (!row) return null;
                    const original = row.original;
                    return (
                      <div
                        key={row.id}
                        role="row"
                        tabIndex={0}
                        onKeyDown={(e) => onRowKeyDown(e, original)}
                        onClick={() =>
                          void navigate(
                            original.status === "draft"
                              ? `/purchases/${original.id}/edit`
                              : `/purchases/${original.id}`,
                          )
                        }
                        style={{
                          position: "absolute",
                          top: 0,
                          left: 0,
                          width: "100%",
                          height: `${virtualRow.size}px`,
                          transform: `translateY(${virtualRow.start}px)`,
                        }}
                        className="grid cursor-pointer grid-cols-7 items-center border-b border-border px-3 text-sm hover:bg-muted/50"
                      >
                        <span className="truncate font-medium">
                          {original.vendor_invoice_no}
                        </span>
                        <span>{formatDate(original.bill_date)}</span>
                        <span className="truncate">
                          {original.vendor_name_snapshot}
                          {original.is_reverse_charge && (
                            <span className="ml-1 rounded border border-warning px-1 py-0.5 text-[10px]">
                              RCM
                            </span>
                          )}
                        </span>
                        <span>
                          <span
                            className={`inline-block rounded border px-2 py-0.5 text-xs font-medium uppercase ${statusChipClass(original.status)}`}
                          >
                            {original.status}
                          </span>
                        </span>
                        <span>{formatINR(original.eligible_itc)}</span>
                        <span className="font-medium">
                          {formatINR(original.vendor_payable)}
                        </span>
                        <span
                          className="flex gap-1"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <button
                            type="button"
                            onClick={() =>
                              void navigate(
                                original.status === "draft"
                                  ? `/purchases/${original.id}/edit`
                                  : `/purchases/${original.id}`,
                              )
                            }
                            className="min-h-11 min-w-11 text-xs"
                          >
                            {original.status === "draft" ? "Edit" : "View"}
                          </button>
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-border px-3 py-2 text-xs text-muted-foreground">
                <span>
                  Showing {offset + 1}–{Math.min(offset + PAGE_SIZE, total)} of{" "}
                  {total}
                </span>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={offset === 0}
                    onClick={() => setOffset((o) => Math.max(0, o - PAGE_SIZE))}
                    className="min-h-11 min-w-11"
                  >
                    Previous
                  </button>
                  <button
                    type="button"
                    disabled={offset + PAGE_SIZE >= total}
                    onClick={() => setOffset((o) => o + PAGE_SIZE)}
                    className="min-h-11 min-w-11"
                  >
                    Next
                  </button>
                </div>
              </div>
            </div>
          )}
        </TabsContent>
      </Tabs>
    </section>
  );
}
