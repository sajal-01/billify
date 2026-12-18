// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { PageHeader } from "@/components/common/PageHeader";
import { TablePagination } from "@/components/common/TablePagination";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import { SearchInput } from "@/components/ui/search-input";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { Link, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import {
  BookOpenText,
  ChevronDown,
  ChevronRight,
  ClipboardList,
  FilePlus,
  FileText,
  HardHat,
  Layers2,
  ScanSearch,
  SquarePen,
  Truck,
} from "lucide-react";
import { buttonVariants } from "@/components/ui/button";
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
  useProjects,
  useSalesInvoiceDetail,
  useSalesInvoicesList,
  type SalesListFilters,
} from "@/features/sales/api/sales-api";
import { InvoicePrintPreviewDialog } from "@/features/sales/components/InvoicePrintPreviewDialog";
import { WorkflowStatusBadge } from "@/features/documents/components/WorkflowStatusBadge";
import { usePendingReturns } from "@/features/documents/api/workflow-api";
import type { SalesInvoiceSummaryDto } from "@/types/generated/bindings";

const features = tableFeatures({});
const columnHelper = createColumnHelper<
  typeof features,
  SalesInvoiceSummaryDto
>();
const PAGE_SIZE = 100;
const ROW_HEIGHT = 52;
const getInvoiceId = (row: SalesInvoiceSummaryDto) => row.id;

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
  const [docType, setDocType] = useState<SalesListFilters["docType"]>("all");
  const [status, setStatus] = useState<SalesListFilters["status"]>("all");
  const [workflowFilter, setWorkflowFilter] = useState("all");
  const [agentOnly, setAgentOnly] = useState(false);
  const [pendingReturnsOpen, setPendingReturnsOpen] = useState(false);
  const [projectId, setProjectId] = useState("");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [sortBy, setSortBy] = useState<SalesListFilters["sortBy"]>("doc_date");
  const [sortDir, setSortDir] = useState<SalesListFilters["sortDir"]>("desc");
  const [offset, setOffset] = useState(0);
  const [actionError, setActionError] = useState<string | null>(null);
  const [previewInvoiceId, setPreviewInvoiceId] = useState<
    string | undefined
  >();
  const [previewOpen, setPreviewOpen] = useState(false);

  useEffect(() => {
    if (searchInput === debouncedSearch) return;
    const timer = setTimeout(() => {
      setDebouncedSearch(searchInput);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [searchInput, debouncedSearch]);

  const filters: SalesListFilters = useMemo(
    () => ({
      docType,
      status,
      partyId: "",
      projectId,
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
      projectId,
      dateFrom,
      dateTo,
      debouncedSearch,
      sortBy,
      sortDir,
      offset,
    ],
  );

  const listQuery = useSalesInvoicesList(scope, filters);
  const projectsQuery = useProjects(scope);
  const previewInvoiceQuery = useSalesInvoiceDetail(scope, previewInvoiceId);
  const duplicateMutation = useDuplicateSalesInvoice(scope);
  const pendingReturnsQuery = usePendingReturns(todayISO(), pendingReturnsOpen);
  useEffect(() => {
    if (previewInvoiceQuery.data?.id === previewInvoiceId && previewInvoiceId) {
      setPreviewOpen(true);
    }
  }, [previewInvoiceId, previewInvoiceQuery.data]);
  const items = useMemo(() => {
    let loaded = listQuery.data?.items ?? [];
    if (agentOnly) {
      loaded = loaded.filter((item) => item.created_by_agent);
    }
    if (workflowFilter === "all") return loaded;
    if (workflowFilter === "expired") {
      return loaded.filter((item) => item.expired);
    }
    return loaded.filter(
      (item) => item.workflow_status === workflowFilter,
    );
  }, [listQuery.data?.items, workflowFilter, agentOnly]);
  const pendingReturns = Array.isArray(pendingReturnsQuery.data)
    ? pendingReturnsQuery.data
    : [];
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
                <div className="flex items-start gap-2 font-medium">
                  <span>{info.getValue() ?? "Draft"}</span>
                  <button
                    type="button"
                    className="rounded cursor-pointer flex border-dashed pl-2 border-foreground items-center gap-x-1 py-0!  text-xs text-foreground"
                    aria-label={`Preview invoice ${info.getValue() ?? "draft"}`}
                    title="Show Preview"
                    onClick={(event) => {
                      event.stopPropagation();
                      setPreviewInvoiceId(row.id);
                    }}
                  >
                    <ScanSearch
                      aria-hidden="true"
                      size={20}
                      className="text-red-400 "
                    />
                  </button>
                </div>
                <div className="flex items-center gap-1 text-[9px] mt-1 capitalize text-muted-foreground">
                  <span>{row.doc_type.replace(/_/g, " ")}</span>
                  {row.created_by_agent && (
                    <span className="rounded bg-amber-100 px-1 text-[9px] font-medium normal-case text-amber-900">
                      {t("sales.createdByAssistant")}
                    </span>
                  )}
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
            const row = info.row.original;
            return (
              <WorkflowStatusBadge
                status={row.workflow_status}
                fallbackStatus={info.getValue()}
                expired={row.expired}
              />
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
            const isQuotation = row.doc_type === "quotation";
            const openAction = (
              <button
                key="open"
                title={row.status === "draft" ? "Edit document" : "View document"}
                aria-label={
                  row.status === "draft"
                    ? `Edit ${row.doc_number ?? "draft"}`
                    : `View ${row.doc_number ?? "draft"}`
                }
                type="button"
                onClick={() =>
                  void navigate(
                    row.status === "draft"
                      ? `/sales/${row.id}/edit`
                      : `/sales/${row.id}`,
                  )
                }
                className="border-none"
              >
                {row.status === "draft" ? (
                  <SquarePen size={25} />
                ) : (
                  <BookOpenText size={25} />
                )}
              </button>
            );
            const duplicateAction = (
              <button
                key="duplicate"
                title="Duplicate document"
                aria-label={`Duplicate ${row.doc_number ?? "document"}`}
                type="button"
                onClick={() => {
                  void handleQuickDuplicate(row.id);
                }}
                className="border-none"
              >
                <Layers2 size={25} />
              </button>
            );
            return (
              <div className="flex gap-2" onClick={(e) => e.stopPropagation()}>
                {isQuotation
                  ? [duplicateAction, openAction]
                  : [openAction, duplicateAction]}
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
  const selection = useTableSelection(items, getInvoiceId);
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

  function toggleSort(col: SalesListFilters["sortBy"]) {
    if (sortBy === col) {
      setSortDir((d) => (d === "asc" ? "desc" : "asc"));
    } else {
      setSortBy(col);
      setSortDir("asc");
    }
    setOffset(0);
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
  }

  function handleRowKeyDown(
    event: KeyboardEvent<HTMLTableRowElement>,
    idx: number,
    row: SalesInvoiceSummaryDto,
  ) {
    if (event.target !== event.currentTarget) return;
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

  const sortableHeaders: Record<
    string,
    SalesListFilters["sortBy"] | undefined
  > = {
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
      className="sales-page-reveal min-w-0 space-y-2"
    >
      <PageHeader
        title={t("navigation.sales")}
        description={t("sales.subtitle")}
        actions={
          <div className="flex flex-wrap gap-2 lg:flex-nowrap">
            <Link to="/sales/new" className={buttonVariants()}>
              <FilePlus className="size-4" aria-hidden="true" />
              {t("sales.newInvoice")}
            </Link>
            <Link
              to="/sales/new?template=construction_work"
              className={buttonVariants({ variant: "outline" })}
            >
              <HardHat className="size-4" aria-hidden="true" /> Work Invoice
            </Link>
            <Link
              to="/sales/new?docType=proforma_invoice"
              className={buttonVariants({ variant: "outline" })}
            >
              <FileText className="size-4" aria-hidden="true" /> Proforma
            </Link>
            <Link
              to="/sales/new?docType=quotation"
              className={buttonVariants({ variant: "outline" })}
            >
              <ClipboardList className="size-4" aria-hidden="true" /> Quotation
            </Link>
            <Link
              to="/sales/new?docType=delivery_challan"
              className={buttonVariants({ variant: "outline" })}
            >
              <Truck className="size-4" aria-hidden="true" /> E-Way Bill
            </Link>
          </div>
        }
      />

      {actionError && (
        <p
          role="alert"
          className="rounded border border-destructive p-2 text-sm text-destructive"
        >
          {actionError}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <SearchInput
          aria-label="Search sales documents"
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          placeholder={t("sales.searchPlaceholder")}
          className="min-h-11"
          wrapperClassName="min-w-0 flex-[1_1_100%] sm:max-w-md sm:basis-64"
        />
        <DateRangePicker
          from={dateFrom}
          to={dateTo}
          onChange={(from, to) => {
            setDateFrom(from);
            setDateTo(to);
            setOffset(0);
          }}
        />
        <label className="flex min-h-11 items-center gap-1.5 text-xs font-medium">
          <input
            type="checkbox"
            checked={agentOnly}
            onChange={(e) => {
              setAgentOnly(e.target.checked);
              setOffset(0);
            }}
          />
          {t("sales.createdByAssistant")}
        </label>
        <select
          aria-label="Filter by status"
          value={status}
          onChange={(e) => {
            setStatus(e.target.value as SalesListFilters["status"]);
            setOffset(0);
          }}
          className="min-h-11 shrink-0 rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="all">All statuses</option>
          <option value="draft">Draft</option>
          <option value="issued">Issued</option>
          <option value="cancelled">Cancelled</option>
        </select>
        <select
          aria-label="Filter by workflow status"
          value={workflowFilter}
          onChange={(e) => {
            setWorkflowFilter(e.target.value);
            setOffset(0);
          }}
          className="min-h-11 shrink-0 rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="all">All workflow statuses</option>
          <option value="sent">Sent</option>
          <option value="accepted">Accepted</option>
          <option value="rejected">Rejected</option>
          <option value="expired">Expired</option>
          <option value="paid">Paid</option>
          <option value="converted">Converted</option>
          <option value="superseded">Superseded</option>
        </select>
        <select
          aria-label="Filter by project"
          value={projectId}
          onChange={(e) => {
            setProjectId(e.target.value);
            setOffset(0);
          }}
          className="min-h-11 shrink-0 rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="">All projects</option>
          {(Array.isArray(projectsQuery.data) ? projectsQuery.data : []).map((project) => (
            <option key={project.id} value={project.id}>
              {project.name}
            </option>
          ))}
        </select>
      </div>

      <div className="rounded-lg border border-border">
        <button
          type="button"
          className="flex w-full items-center gap-2 px-3 py-2 text-left text-sm font-medium"
          aria-expanded={pendingReturnsOpen}
          aria-controls="pending-returns-panel"
          onClick={() => setPendingReturnsOpen((open) => !open)}
        >
          {pendingReturnsOpen ? (
            <ChevronDown className="size-4" aria-hidden="true" />
          ) : (
            <ChevronRight className="size-4" aria-hidden="true" />
          )}
          {t("documentWorkflow.action.pendingReturns")}
          {pendingReturnsOpen && pendingReturns.length > 0 && (
            <span className="rounded-full bg-muted px-2 py-0.5 text-xs">
              {pendingReturns.length}
            </span>
          )}
        </button>
        {pendingReturnsOpen && (
          <div
            id="pending-returns-panel"
            className="border-t border-border p-3"
          >
            {pendingReturnsQuery.isPending ? (
              <p role="status" className="m-0 text-sm">
                Loading pending returns…
              </p>
            ) : pendingReturnsQuery.isError ? (
              <p role="alert" className="m-0 text-sm text-destructive">
                Unable to load pending returns.
              </p>
            ) : pendingReturns.length === 0 ? (
              <p className="m-0 text-sm text-muted-foreground">
                No returnable challans are past their expected return date.
              </p>
            ) : (
              <ul className="m-0 list-none space-y-1 p-0 text-sm">
                {pendingReturns.map((pending) => (
                  <li key={pending.id} className="flex flex-wrap gap-2">
                    <Link
                      to={`/sales/${pending.id}`}
                      className="font-medium text-primary underline underline-offset-2"
                    >
                      {pending.doc_number ?? "Draft challan"}
                    </Link>
                    <span>{pending.party_name}</span>
                    <span className="text-muted-foreground">
                      Expected{" "}
                      {formatDate(pending.expected_return_date)}
                    </span>
                    <span className="font-medium text-destructive">
                      {pending.days_overdue} days overdue
                    </span>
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
        <div className="space-y-2">
          <div className="diagnostic text-center">
            <p>{t("sales.empty")}</p>
            <Link
              to="/sales/new"
              className="inline-flex min-h-11 items-center rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground"
            >
              {t("sales.newInvoice")}
            </Link>
          </div>
          <TablePagination
            total={total}
            offset={offset}
            pageSize={PAGE_SIZE}
            onPageChange={setOffset}
          />
        </div>
      ) : (
        <>
          <div
            tabIndex={0}
            ref={scrollRef}
            className="table-scroll max-h-135 overflow-auto rounded-lg border border-border"
          >
            <table className="w-full min-w-[42rem] text-left text-sm">
              <thead className="sticky top-0 z-10 border-b bg-muted">
                {table.getHeaderGroups().map((hg) => (
                  <tr key={hg.id}>
                    <TableSelectAll selection={selection} />
                    {hg.headers.map((header) => {
                      const sortKey = sortableHeaders[header.column.id];
                      return sortKey ? (
                        <SortableTableHeading
                          key={header.id}
                          direction={sortBy === sortKey ? sortDir : undefined}
                          onSort={() => toggleSort(sortKey)}
                          className="font-semibold"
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
                      key={item.id}
                      ref={(el) => {
                        rowRefs.current[vRow.index] = el;
                      }}
                      tabIndex={0}
                      onClick={(event) => {
                        if (
                          event.target instanceof Element &&
                          event.target.closest(
                            ".register-selection-cell, .invoice-preview-trigger",
                          )
                        )
                          return;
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
                      <TableSelectRow
                        selection={selection}
                        rowId={item.id}
                        label={`Select ${item.doc_number ?? `draft for ${item.party_name_snapshot}`}`}
                        className="register-selection-cell"
                      />
                      {row.getAllCells().map((cell) => (
                        <td key={cell.id} className="px-3 py-1">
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
          />
        </>
      )}
      {previewInvoiceId &&
        previewInvoiceQuery.data?.id === previewInvoiceId && (
          <InvoicePrintPreviewDialog
            open={previewOpen}
            onOpenChange={(nextOpen) => {
              setPreviewOpen(nextOpen);
              if (!nextOpen) setPreviewInvoiceId(undefined);
            }}
            invoice={previewInvoiceQuery.data}
            scope={scope}
            sidebarMode
          />
        )}
    </section>
  );
}
