// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { ArrowDown, ArrowUp, ArrowUpDown, ChevronDown, ChevronRight } from "lucide-react";
import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { PageHeader } from "@/components/common/PageHeader";
import { TablePagination } from "@/components/common/TablePagination";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import { SearchInput } from "@/components/ui/search-input";
import {
  useMemo,
  useRef,
  useState,
  useEffect,
  type KeyboardEvent,
} from "react";
import { Link, useNavigate } from "react-router";
import { FilePlus, ShoppingCart } from "lucide-react";
import { buttonVariants } from "@/components/ui/button";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR } from "@/lib/format";
import { useUIStore } from "@/stores/ui-store";
import {
  usePurchaseBillsList,
  type PurchaseListFilters,
} from "@/features/purchases/api/purchases-api";
import { WorkflowStatusBadge } from "@/features/documents/components/WorkflowStatusBadge";
import { useOpenPurchaseOrders } from "@/features/documents/api/workflow-api";
import type { PurchaseBillSummaryDto } from "@/types/generated/bindings";

const PAGE_SIZE = 100;
const ROW_HEIGHT = 56;
const getBillId = (row: PurchaseBillSummaryDto) => row.id;
const sortableColumns = [
  ["vendor_invoice_no", "Vendor Inv # / Ref", "w-40"],
  ["bill_date", "Bill Date", "w-28"],
  ["vendor_name", "Vendor", ""],
  ["status", "Status", "w-24"],
  ["eligible_itc", "Eligible ITC", "w-28"],
  ["vendor_payable", "Vendor Payable", "w-36"],
] as const;
const TABLE_COLUMN_COUNT = sortableColumns.length + 2;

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
  const [docType, setDocType] = useState<PurchaseListFilters["docType"]>("all");
  const [status, setStatus] = useState<PurchaseListFilters["status"]>("all");
  const [workflowFilter, setWorkflowFilter] = useState("all");
  const [openPosOpen, setOpenPosOpen] = useState(false);
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [sortBy, setSortBy] =
    useState<PurchaseListFilters["sortBy"]>("bill_date");
  const [sortDir, setSortDir] =
    useState<PurchaseListFilters["sortDir"]>("desc");
  const [offset, setOffset] = useState(0);

  useEffect(() => {
    if (searchInput === debouncedSearch) return;
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput, debouncedSearch]);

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
    [
      docType,
      status,
      dateFrom,
      dateTo,
      debouncedSearch,
      sortBy,
      sortDir,
      offset,
    ],
  );

  const listQuery = usePurchaseBillsList(scope, filters);
  const openPurchaseOrdersQuery = useOpenPurchaseOrders(
    businessId ?? "",
    financialYearId ?? "",
    openPosOpen,
  );
  const openPurchaseOrders = Array.isArray(openPurchaseOrdersQuery.data)
    ? openPurchaseOrdersQuery.data
    : [];
  const items = useMemo(() => {
    const loaded = listQuery.data?.items ?? [];
    if (workflowFilter === "all") return loaded;
    return loaded.filter(
      (item) => item.workflow_status === workflowFilter,
    );
  }, [listQuery.data?.items, workflowFilter]);
  const total = listQuery.data?.total ?? 0;

  const selection = useTableSelection(items, getBillId);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  // eslint-disable-next-line react-hooks/incompatible-library
  const rowVirtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
    initialRect: { width: 800, height: 480 },
  });
  const virtualItems = rowVirtualizer.getVirtualItems();
  const visibleItems = virtualItems.length
    ? virtualItems.map(({ index }) => index)
    : items.slice(0, 50).map((_, index) => index);
  const paddingTop = virtualItems[0]?.start ?? 0;
  const paddingBottom = Math.max(
    0,
    rowVirtualizer.getTotalSize() -
      (virtualItems[virtualItems.length - 1]?.end ?? visibleItems.length * ROW_HEIGHT),
  );

  function updateSort(column: PurchaseListFilters["sortBy"], toggle: boolean) {
    setSortBy(column);
    if (toggle) {
      setSortDir(column === sortBy && sortDir === "asc" ? "desc" : "asc");
    }
    setOffset(0);
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
  }

  function onRowKeyDown(
    event: KeyboardEvent<HTMLTableRowElement>,
    row: PurchaseBillSummaryDto,
  ) {
    if (event.target !== event.currentTarget) return;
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
      className="purchases-page-reveal min-w-0 space-y-2"
    >
      <PageHeader
        title={t("navigation.purchases")}
        description="Record vendor bills, reverse-charge supplies, Section 17(5) ITC classification, and purchase returns."
        actions={
          <>
            <Link to="/purchases/new" className={buttonVariants()}>
              <FilePlus className="size-4" aria-hidden="true" /> Record purchase
              bill
            </Link>
            <Link
              to="/purchases/new?docType=purchase_order"
              className={buttonVariants({ variant: "outline" })}
            >
              <ShoppingCart className="size-4" aria-hidden="true" /> New Purchase
              Order
            </Link>
          </>
        }
      />

      <div className="grid items-end gap-2 sm:grid-cols-2 lg:grid-cols-[minmax(0,1.5fr)_repeat(3,minmax(0,1fr))_minmax(0,1.3fr)]">
        <SearchInput
          id="purchases_search"
          aria-label="Search vendor or bill number"
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          placeholder="Vendor, bill no, GSTIN…"
          className="min-h-11"
          wrapperClassName="max-w-2xl"
        />

        <select
          id="purchases_status"
          aria-label="Filter purchases by status"
          value={status}
          onChange={(e) => {
            setStatus(e.target.value as PurchaseListFilters["status"]);
            setOffset(0);
          }}
          className="min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
        >
          <option value="all">All statuses</option>
          <option value="draft">Draft</option>
          <option value="posted">Posted</option>
          <option value="cancelled">Cancelled</option>
        </select>

        <select
          id="purchases_workflow"
          aria-label="Filter purchases by workflow status"
          value={workflowFilter}
          onChange={(e) => {
            setWorkflowFilter(e.target.value);
            setOffset(0);
          }}
          className="min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
        >
          <option value="all">All workflow statuses</option>
          <option value="draft">Draft</option>
          <option value="approved">Approved</option>
          <option value="sent">Sent</option>
          <option value="partially_received">Partially received</option>
          <option value="received">Received</option>
          <option value="closed">Closed</option>
          <option value="cancelled">Cancelled</option>
        </select>

        <DateRangePicker
          from={dateFrom}
          to={dateTo}
          onChange={(from, to) => {
            setDateFrom(from);
            setDateTo(to);
            setOffset(0);
          }}
          className="min-h-11 w-full"
        />

        <select
          id="purchases_sort"
          aria-label="Sort purchases by"
          value={sortBy}
          onChange={(e) => {
            updateSort(e.target.value as PurchaseListFilters["sortBy"], true);
          }}
          className="min-h-11 w-full min-w-0 rounded-md border border-input bg-background px-2 py-2 text-sm"
        >
          <option value="bill_date">Bill Date</option>
          <option value="vendor_invoice_no">Vendor Inv #</option>
          <option value="vendor_name">Vendor</option>
          <option value="grand_total">Amount</option>
          <option value="status">Status</option>
          <option value="eligible_itc">Eligible ITC</option>
          <option value="vendor_payable">Vendor Payable</option>
        </select>
      </div>

      <div className="rounded-lg border border-border">
        <button
          type="button"
          className="flex w-full items-center gap-2 px-3 py-2 text-left text-sm font-medium"
          aria-expanded={openPosOpen}
          aria-controls="open-purchase-orders-panel"
          onClick={() => setOpenPosOpen((open) => !open)}
        >
          {openPosOpen ? (
            <ChevronDown className="size-4" aria-hidden="true" />
          ) : (
            <ChevronRight className="size-4" aria-hidden="true" />
          )}
          {t("documentWorkflow.action.openPurchaseOrders")}
          {openPosOpen && openPurchaseOrders.length > 0 && (
            <span className="rounded-full bg-muted px-2 py-0.5 text-xs">
              {openPurchaseOrders.length}
            </span>
          )}
        </button>
        {openPosOpen && (
          <div
            id="open-purchase-orders-panel"
            className="border-t border-border p-3"
          >
            {openPurchaseOrdersQuery.isPending ? (
              <p role="status" className="m-0 text-sm">
                Loading open purchase orders…
              </p>
            ) : openPurchaseOrdersQuery.isError ? (
              <p role="alert" className="m-0 text-sm text-destructive">
                Unable to load open purchase orders.
              </p>
            ) : openPurchaseOrders.length === 0 ? (
              <p className="m-0 text-sm text-muted-foreground">
                No open purchase orders.
              </p>
            ) : (
              <ul className="m-0 list-none space-y-1 p-0 text-sm">
                {openPurchaseOrders.map((po) => (
                  <li key={po.id} className="flex flex-wrap gap-2">
                    <Link
                      to={`/purchases/${po.id}`}
                      className="font-medium text-primary underline underline-offset-2"
                    >
                      {po.doc_number ?? "Draft PO"}
                    </Link>
                    <span>{po.vendor_name}</span>
                    {po.expected_delivery_date && (
                      <span className="text-muted-foreground">
                        Expected {formatDate(po.expected_delivery_date)}
                      </span>
                    )}
                    {po.has_pending_qty && (
                      <span className="text-muted-foreground">
                        Pending {po.total_pending_qty}
                      </span>
                    )}
                    {po.overdue && (
                      <span className="rounded border border-destructive px-1 py-0.5 text-[10px] font-medium text-destructive uppercase">
                        {t("documentWorkflow.action.overdue")}
                      </span>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>

      <Tabs
        value={docType}
        onValueChange={(val) => {
          setDocType(val as PurchaseListFilters["docType"]);
          setOffset(0);
        }}
        className="gap-1"
      >
        <TabsList aria-label="Filter by document type">
          <TabsTrigger value="all">All</TabsTrigger>
          <TabsTrigger value="purchase_bill">Purchase Bills</TabsTrigger>
          <TabsTrigger value="purchase_order">Purchase Orders</TabsTrigger>
          <TabsTrigger value="purchase_return">
            Purchase Returns (Debit Notes)
          </TabsTrigger>
        </TabsList>

        <TabsContent value={docType} className="min-w-0">
          {listQuery.isPending ? (
            <p role="status">Loading purchase register…</p>
          ) : listQuery.isError ? (
            <p role="alert" className="text-destructive">
              Failed to load purchase bills.
            </p>
          ) : items.length === 0 ? (
            <div className="diagnostic text-center text-sm text-muted-foreground">
              <p className="m-0 mb-2">
                No purchase bills found matching the current filters.
              </p>
              <Link to="/purchases/new" className="text-primary underline">
                Record your first vendor bill
              </Link>
            </div>
          ) : (
            <div className="space-y-2">
              <div
                tabIndex={0}
                ref={scrollRef}
                className="table-scroll max-h-130 overflow-auto rounded-lg border border-border"
              >
                <table
                  aria-label="Purchase bills table"
                  aria-busy={listQuery.isFetching}
                  className="w-full min-w-[55rem] table-fixed text-left text-sm"
                >
                  <thead className="sticky top-0 z-10 border-b border-border bg-muted text-xs font-medium text-muted-foreground uppercase">
                    <tr>
                      <TableSelectAll selection={selection} className="w-10" />
                      {sortableColumns.map(([column, label, width]) => {
                        const direction =
                          sortBy === column ? sortDir : undefined;
                        const Icon =
                          direction === "asc"
                            ? ArrowUp
                            : direction === "desc"
                              ? ArrowDown
                              : ArrowUpDown;
                        return (
                          <th
                            key={column}
                            scope="col"
                            className={`px-2 whitespace-nowrap ${width}`}
                            aria-sort={
                              direction &&
                              (direction === "asc" ? "ascending" : "descending")
                            }
                          >
                            <button
                              type="button"
                              className="table-sort-trigger inline-flex min-h-11 items-center gap-1 rounded border-0 bg-transparent px-1 text-left text-inherit uppercase hover:bg-transparent focus-visible:outline-2 focus-visible:outline-ring"
                              onClick={() => updateSort(column, true)}
                            >
                              {label}
                              <Icon
                                aria-hidden="true"
                                className="size-3.5 shrink-0"
                              />
                            </button>
                          </th>
                        );
                      })}
                      <th scope="col" className="w-20 px-3">
                        Actions
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {paddingTop > 0 && (
                      <tr aria-hidden="true">
                        <td
                          colSpan={TABLE_COLUMN_COUNT}
                          style={{ height: paddingTop }}
                        />
                      </tr>
                    )}
                    {visibleItems.map((index) => {
                      const original = items[index];
                      if (!original) return null;
                      const href =
                        original.status === "draft"
                          ? `/purchases/${original.id}/edit`
                          : `/purchases/${original.id}`;
                      return (
                        <tr
                          key={original.id}
                          tabIndex={0}
                          onKeyDown={(event) => onRowKeyDown(event, original)}
                          onClick={(event) => {
                            if (
                              event.target instanceof Element &&
                              event.target.closest(".register-selection-cell")
                            )
                              return;
                            void navigate(href);
                          }}
                          style={{ height: ROW_HEIGHT }}
                          className="cursor-pointer border-b border-border hover:bg-muted/50 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                        >
                          <TableSelectRow
                            selection={selection}
                            rowId={original.id}
                            label={`Select ${original.vendor_invoice_no || original.doc_number || `draft for ${original.vendor_name_snapshot}`}`}
                            className="register-selection-cell"
                          />
                          <td className="truncate px-3 font-medium">
                            {original.vendor_invoice_no}
                          </td>
                          <td className="px-3 whitespace-nowrap">
                            {formatDate(original.bill_date)}
                          </td>
                          <td className="truncate px-3">
                            {original.vendor_name_snapshot}
                            {original.is_reverse_charge && (
                              <span className="ml-1 rounded border border-warning px-1 py-0.5 text-[10px]">
                                RCM
                              </span>
                            )}
                          </td>
                          <td className="px-3 whitespace-nowrap">
                            <div className="flex flex-wrap items-center gap-1">
                              <WorkflowStatusBadge
                                status={original.workflow_status}
                                fallbackStatus={original.status}
                              />
                              {original.overdue && (
                                <span className="inline-block rounded border border-destructive px-2 py-0.5 text-xs font-medium text-destructive uppercase">
                                  {t("documentWorkflow.action.overdue")}
                                </span>
                              )}
                            </div>
                          </td>
                          <td className="px-3 whitespace-nowrap">
                            {formatINR(original.eligible_itc)}
                          </td>
                          <td className="px-3 font-medium whitespace-nowrap">
                            {formatINR(original.vendor_payable)}
                          </td>
                          <td
                            className="px-3"
                            onClick={(event) => event.stopPropagation()}
                          >
                            <button
                              type="button"
                              onClick={() => void navigate(href)}
                              className="min-h-11 min-w-11 text-xs"
                            >
                              {original.status === "draft" ? "Edit" : "View"}
                            </button>
                          </td>
                        </tr>
                      );
                    })}
                    {paddingBottom > 0 && (
                      <tr aria-hidden="true">
                        <td
                          colSpan={TABLE_COLUMN_COUNT}
                          style={{ height: paddingBottom }}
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
              />
            </div>
          )}
        </TabsContent>
      </Tabs>
    </section>
  );
}
