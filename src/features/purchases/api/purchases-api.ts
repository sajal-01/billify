// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { type QueryScope } from "@/lib/ipc/query-keys";
import {
  commands,
  type CommercialDetailsDto_Deserialize,
  type ExportPurchasePdfInput,
  type GenerateRcmSelfInvoiceInput,
  type LastPoRateDto,
  type ListPurchaseBillsInput,
  type PurchaseBillInput,
  type RcmSelfInvoiceExportInput,
} from "@/types/generated/bindings";
import { formatINR } from "@/lib/format";
import { purchasesKeys } from "@/features/purchases/api/query-keys";
import { paymentsKeys } from "@/features/payments/api/query-keys";
import { inventoryKeys } from "@/features/inventory/api/query-keys";

export type PurchaseListFilters = {
  docType: "all" | "purchase_bill" | "purchase_order" | "purchase_return";
  status: "all" | "draft" | "posted" | "cancelled";
  vendorId: string;
  dateFrom: string;
  dateTo: string;
  search: string;
  sortBy:
    | "bill_date"
    | "vendor_invoice_no"
    | "vendor_name"
    | "grand_total"
    | "eligible_itc"
    | "vendor_payable"
    | "status";
  sortDir: "asc" | "desc";
  limit: number;
  offset: number;
};

export function toListPurchaseInput(
  scope: QueryScope | null,
  filters: PurchaseListFilters,
): ListPurchaseBillsInput {
  return {
    financial_year_id: scope?.financialYearId ?? null,
    doc_type: filters.docType,
    status: filters.status,
    vendor_id: filters.vendorId.trim() || null,
    date_from: filters.dateFrom.trim() || null,
    date_to: filters.dateTo.trim() || null,
    search: filters.search.trim() || null,
    sort_by: filters.sortBy,
    sort_dir: filters.sortDir,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function usePurchaseBillsList(
  scope: QueryScope | null,
  filters: PurchaseListFilters,
) {
  return useQuery({
    queryKey: scope
      ? purchasesKeys.list(scope, filters)
      : [...purchasesKeys.all, "unscoped", filters],
    queryFn: () =>
      unwrapCommand(
        commands.listPurchaseBills(toListPurchaseInput(scope, filters)),
      ),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function usePurchaseBillDetail(
  scope: QueryScope | null,
  id: string | undefined,
) {
  return useQuery({
    queryKey:
      scope && id
        ? purchasesKeys.detail(scope, id)
        : [...purchasesKeys.all, "detail-unscoped", id ?? ""],
    queryFn: () => unwrapCommand(commands.getPurchaseBill(id ?? "")),
    enabled: scope !== null && Boolean(id),
  });
}

export function useVendorInvoiceDuplicateCheck(params: {
  vendorId: string;
  financialYearId: string | null;
  vendorInvoiceNo: string;
  docType: string;
  excludeId: string | null;
}) {
  const trimmedNo = params.vendorInvoiceNo.trim();
  return useQuery({
    queryKey: [
      ...purchasesKeys.all,
      "dup-check",
      params.vendorId,
      params.financialYearId,
      trimmedNo,
      params.docType,
      params.excludeId,
    ],
    queryFn: () =>
      unwrapCommand(
        commands.checkVendorInvoiceDuplicate(
          params.vendorId,
          params.financialYearId ?? "",
          trimmedNo,
          params.docType,
          params.excludeId,
        ),
      ),
    enabled: Boolean(
      params.vendorId &&
        params.financialYearId &&
        trimmedNo.length > 0 &&
        params.docType !== "purchase_order",
    ),
  });
}

export function useCreatePurchaseDraft(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: PurchaseBillInput) =>
      unwrapCommand(commands.createPurchaseDraft(input)),
    onSuccess: (created) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, created.id), created);
      }
    },
  });
}

export function useUpdatePurchaseDraft(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: PurchaseBillInput }) =>
      unwrapCommand(commands.updatePurchaseDraft(id, input)),
    onSuccess: (updated) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, updated.id), updated);
      }
    },
  });
}

export function useLastPoRates(vendorId: string, itemIds: string[]) {
  const uniqueItemIds = Array.from(
    new Set(itemIds.map((id) => id.trim()).filter(Boolean)),
  ).sort();
  return useQuery({
    queryKey: [
      ...purchasesKeys.all,
      "last-po-rates",
      vendorId.trim(),
      uniqueItemIds,
    ],
    queryFn: () =>
      unwrapCommand(commands.lastPoRates(vendorId.trim(), uniqueItemIds)),
    enabled: Boolean(vendorId.trim()) && uniqueItemIds.length > 0,
    staleTime: 5 * 60_000,
  });
}

const PO_HINT_MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

/** `YYYY-MM-DD` -> `DD MMM YYYY`; leaves unexpected input untouched. */
export function formatPoHintDate(value: string): string {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return value;
  const monthIndex = parseInt(value.slice(5, 7), 10) - 1;
  const month = PO_HINT_MONTHS[monthIndex];
  return month
    ? `${value.slice(8, 10)} ${month} ${value.slice(0, 4)}`
    : value;
}

/**
 * Read-only vendor history hint for a purchase-order line. Never feeds the
 * price input; it only tells the buyer what was agreed last time.
 */
export function formatLastPoRateHint(rate: LastPoRateDto): string {
  let money: string;
  try {
    money = formatINR(rate.unit_price);
  } catch {
    money = `₹${rate.unit_price}`;
  }
  const parts = [
    `Last PO rate ${money} on ${formatPoHintDate(rate.po_date)}`,
  ];
  if (
    rate.average_lead_time_days !== null &&
    rate.average_lead_time_days !== undefined
  ) {
    parts.push(`typical lead time ${rate.average_lead_time_days} days`);
  }
  return parts.join(" · ");
}

export function useSavePurchaseCommercialDetails(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      id,
      details,
    }: {
      id: string;
      details: CommercialDetailsDto_Deserialize;
    }) =>
      unwrapCommand(
        commands.saveCommercialDetails({
          doc_type: "purchase_order",
          id,
          details,
        }),
      ),
    onSuccess: (_saved, variables) => {
      if (scope) {
        void qc.invalidateQueries({
          queryKey: purchasesKeys.detail(scope, variables.id),
        });
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
      }
    },
  });
}

export function usePostPurchaseBill(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.postPurchaseBill(id, null)),
    onSuccess: (posted) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, posted.id), posted);
        void qc.invalidateQueries({ queryKey: paymentsKeys.all });
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useCancelPurchaseBill(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) =>
      unwrapCommand(commands.cancelPurchaseBill(id, reason, null)),
    onSuccess: (cancelled) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, cancelled.id), cancelled);
        void qc.invalidateQueries({ queryKey: paymentsKeys.all });
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useDuplicatePurchaseAsDocType(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceId,
      targetDocType,
      targetBillDate,
      targetFinancialYearId,
    }: {
      sourceId: string;
      targetDocType: string | null;
      targetBillDate: string;
      targetFinancialYearId: string;
    }) =>
      unwrapCommand(
        commands.duplicatePurchaseAsDocType(
          sourceId,
          targetDocType,
          targetBillDate,
          targetFinancialYearId,
        ),
      ),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
      }
    },
  });
}

export function useExportPurchasePdf() {
  return useMutation({
    mutationFn: (input: ExportPurchasePdfInput) =>
      unwrapCommand(commands.exportPurchasePdf(input)),
  });
}

export function useRcmSelfInvoice(purchaseBillId: string, enabled = true) {
  return useQuery({
    queryKey: ["purchases", "rcm-self-invoice", purchaseBillId],
    queryFn: () =>
      unwrapCommand(commands.findRcmSelfInvoiceForBill(purchaseBillId)),
    enabled: enabled && purchaseBillId.length > 0,
  });
}

export function useGenerateRcmSelfInvoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: GenerateRcmSelfInvoiceInput) =>
      unwrapCommand(commands.generateRcmSelfInvoice(input, "user")),
    onSuccess: (invoice) => {
      void qc.invalidateQueries({
        queryKey: ["purchases", "rcm-self-invoice", invoice.source_purchase_bill_id],
      });
      void qc.invalidateQueries({ queryKey: purchasesKeys.all });
    },
  });
}

export function useExportRcmSelfInvoiceJson() {
  return useMutation({
    mutationFn: (input: RcmSelfInvoiceExportInput) =>
      unwrapCommand(commands.exportRcmSelfInvoiceJson(input)),
  });
}
