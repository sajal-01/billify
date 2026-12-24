// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { Download, ExternalLink, Printer, RefreshCw, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { unwrapCommand } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { useUIStore } from "@/stores/ui-store";
import { useBusinessSettings, useStates } from "@/features/setup/api/setup-api";
import { PrintLayoutRenderer } from "@/features/sales/components/PrintLayoutRenderer";
import {
  legacyLayoutIds,
  printLayoutRegistry,
  type PrintLayoutId,
} from "@/features/sales/components/printLayoutRegistry";
import {
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
  resolveDefaultTitleForDoc,
} from "@/features/sales/pdf/template-model";
import { generateSalesInvoicePdfBytes } from "@/features/sales/pdf/pdf-generator";
import type { DocumentRef } from "../lib/transcript";
import {
  commands,
  type PaymentDto,
  type PurchaseBillDto,
  type SalesInvoiceDto,
} from "@/types/generated/bindings";

const SALES_TYPES = new Set([
  "sales_invoice",
  "credit_note",
  "debit_note",
  "quotation",
  "proforma_invoice",
  "delivery_challan",
  "sales_order",
  "construction_invoice",
]);

function defaultLayoutFor(docType: string): PrintLayoutId {
  switch (docType) {
    case "quotation":
      return legacyLayoutIds.quotation;
    case "proforma_invoice":
      return legacyLayoutIds.proforma_invoice;
    case "delivery_challan":
      return legacyLayoutIds.delivery_challan;
    case "purchase_order":
      return legacyLayoutIds.purchase_order;
    default:
      return legacyLayoutIds.tax_gst_bill;
  }
}

function editorHref(doc: DocumentRef): string | null {
  if (SALES_TYPES.has(doc.docType) && doc.docType !== "purchase_order") {
    return `/sales/${doc.id}`;
  }
  if (
    doc.docType === "purchase_bill" ||
    doc.docType === "purchase_order" ||
    doc.docType === "purchase_return"
  ) {
    return `/purchases/${doc.id}`;
  }
  if (doc.docType === "payment") return `/payments/${doc.id}`;
  return null;
}

const DOC_LABEL: Record<string, string> = {
  sales_invoice: "Sales Invoice",
  credit_note: "Credit Note",
  debit_note: "Debit Note",
  quotation: "Quotation",
  proforma_invoice: "Proforma Invoice",
  delivery_challan: "Delivery Challan",
  sales_order: "Sales Order",
  purchase_bill: "Vendor Bill",
  purchase_order: "Purchase Order",
  purchase_return: "Purchase Return",
  payment: "Payment",
};

/**
 * Right-hand document preview panel for the full-screen chat (Stage 4B).
 *
 * Loads the record through the existing get commands and renders it with the
 * same `PrintLayoutRenderer` the printed PDF uses. All record text is rendered
 * as React text: no HTML injection, no iframe, no remote content.
 */
export function DocumentPreviewPane({
  document,
  onClose,
  onWidthChange,
  width,
}: {
  document: DocumentRef;
  onClose: () => void;
  onWidthChange: (width: number) => void;
  width: number;
}) {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const businessQuery = useBusinessSettings(scope);
  const statesQuery = useStates();
  const isSales = SALES_TYPES.has(document.docType);
  const isPurchase =
    document.docType === "purchase_bill" ||
    document.docType === "purchase_order" ||
    document.docType === "purchase_return";
  const isPayment = document.docType === "payment";

  const [layoutId, setLayoutId] = useState<PrintLayoutId>(() =>
    defaultLayoutFor(document.docType),
  );
  const [downloading, setDownloading] = useState(false);
  const [downloadError, setDownloadError] = useState<string | null>(null);
  const [changed, setChanged] = useState(false);
  const initialUpdatedAt = useRef<string | null>(null);
  const dragRef = useRef<{ startX: number; startWidth: number } | null>(null);
  const paneRef = useRef<HTMLElement>(null);

  const salesQuery = useQuery({
    queryKey: ["wally-preview", "sales", document.id],
    queryFn: () => unwrapCommand(commands.getSalesInvoice(document.id)),
    enabled: isSales,
    staleTime: 0,
    refetchInterval: 3000,
  });
  const purchaseQuery = useQuery({
    queryKey: ["wally-preview", "purchase", document.id],
    queryFn: () => unwrapCommand(commands.getPurchaseBill(document.id)),
    enabled: isPurchase,
    staleTime: 0,
    refetchInterval: 3000,
  });
  const paymentQuery = useQuery({
    queryKey: ["wally-preview", "payment", document.id],
    queryFn: () => unwrapCommand(commands.getPayment(document.id)),
    enabled: isPayment,
    staleTime: 0,
    refetchInterval: 3000,
  });

  const updatedAt =
    salesQuery.data?.updated_at ??
    purchaseQuery.data?.updated_at ??
    paymentQuery.data?.updated_at ??
    null;
  useEffect(() => {
    if (!updatedAt) return;
    if (initialUpdatedAt.current === null) {
      initialUpdatedAt.current = updatedAt;
    } else if (initialUpdatedAt.current !== updatedAt) {
      setChanged(true);
    }
  }, [updatedAt]);

  // Esc closes the panel when focus is inside it.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    const node = paneRef.current;
    node?.addEventListener("keydown", onKeyDown);
    return () => node?.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  // Draggable divider.
  useEffect(() => {
    const onMove = (event: PointerEvent) => {
      if (!dragRef.current) return;
      const next = Math.min(
        Math.max(dragRef.current.startWidth + (dragRef.current.startX - event.clientX), 280),
        760,
      );
      onWidthChange(next);
    };
    const onUp = () => {
      dragRef.current = null;
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [onWidthChange]);

  const stateNames = useMemo(() => {
    const map: Record<string, string> = {};
    for (const state of statesQuery.data ?? []) {
      map[state.code] = state.name;
    }
    return map;
  }, [statesQuery.data]);

  const sales = salesQuery.data;
  const business = businessQuery.data?.profile;
  const printable = useMemo(() => {
    if (!sales || !business) return null;
    return mapSalesDtoToPrintable(sales, business, emptyTemplateMeta());
  }, [sales, business]);

  const status = sales?.status ?? purchaseQuery.data?.status ?? paymentQuery.data?.status;
  const isLoading =
    (isSales && salesQuery.isPending) ||
    (isPurchase && purchaseQuery.isPending) ||
    (isPayment && paymentQuery.isPending);
  const error =
    salesQuery.error ?? purchaseQuery.error ?? paymentQuery.error ?? null;

  const layoutOptions = Object.keys(printLayoutRegistry) as PrintLayoutId[];
  const href = editorHref(document);
  const title = document.title || DOC_LABEL[document.docType] || document.docType;

  const downloadPdf = async () => {
    if (!sales || !business) return;
    setDownloading(true);
    setDownloadError(null);
    try {
      const bytes = await generateSalesInvoicePdfBytes({
        invoice: sales,
        business,
        stateNames,
        template: "a4",
        copyLabel: "original",
        design: printLayoutRegistry[layoutId].design,
        documentTitle: resolveDefaultTitleForDoc(
          sales.doc_type,
          sales.document_kind,
          printLayoutRegistry[layoutId].design,
        ),
        logoDataUrl: business.logo_data_url,
        meta: emptyTemplateMeta(),
      });
      await commands.exportSalesInvoicePdf({
        invoice_id: sales.id,
        template: "a4",
        copy_label: "original",
        pdf_bytes: Array.from(bytes),
      });
    } catch (cause) {
      setDownloadError(
        cause instanceof Error ? cause.message : t("wally.preview.downloadFailed"),
      );
    } finally {
      setDownloading(false);
    }
  };

  return (
    <aside
      ref={paneRef}
      role="region"
      aria-label={t("wally.preview.region", { title })}
      className="flex h-full min-h-0 max-w-full flex-col border-s bg-background"
      style={{ width }}
      tabIndex={-1}
    >
      <header className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-2">
        <div className="flex min-w-0 flex-1 flex-col">
          <div className="flex items-center gap-2">
            <span className="truncate text-sm font-semibold">{title}</span>
            <span className="rounded-full bg-muted px-2 py-0.5 text-[10px] font-medium uppercase text-muted-foreground">
              {DOC_LABEL[document.docType] ?? document.docType}
            </span>
            {status && (
              <span className="rounded-full border px-2 py-0.5 text-[10px] capitalize">
                {status}
              </span>
            )}
            {changed && (
              <span
                className="inline-flex items-center gap-1 rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-medium text-amber-900"
                aria-live="polite"
              >
                <RefreshCw aria-hidden="true" className="size-3" />
                {t("wally.preview.changed")}
              </span>
            )}
          </div>
        </div>
        <div className="flex items-center gap-1">
          {href && (
            <Link
              to={href}
              aria-label={t("wally.preview.openEditor")}
              title={t("wally.preview.openEditor")}
              className="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground"
            >
              <ExternalLink aria-hidden="true" className="size-4" />
            </Link>
          )}
          {isSales && (
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={t("wally.preview.downloadPdf")}
              title={t("wally.preview.downloadPdf")}
              disabled={downloading || !sales}
              onClick={() => void downloadPdf()}
            >
              <Download aria-hidden="true" />
            </Button>
          )}
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t("wally.preview.print")}
            title={t("wally.preview.print")}
            onClick={() => window.print()}
          >
            <Printer aria-hidden="true" />
          </Button>
          <Select
            value={layoutId}
            onValueChange={(value) => {
              if (layoutOptions.includes(value as PrintLayoutId)) {
                setLayoutId(value as PrintLayoutId);
              }
            }}
          >
            <SelectTrigger
              className="h-8 w-[8.5rem] text-xs"
              aria-label={t("wally.preview.switchLayout")}
            >
              <SelectValue placeholder={t("wally.preview.switchLayout")} />
            </SelectTrigger>
            <SelectContent>
              {layoutOptions.map((id) => (
                <SelectItem key={id} value={id}>
                  {id}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t("wally.preview.close")}
            title={t("wally.preview.close")}
            onClick={onClose}
          >
            <X aria-hidden="true" />
          </Button>
        </div>
      </header>
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={t("wally.preview.resize")}
        className="absolute inset-y-0 start-0 w-1 cursor-col-resize opacity-0 hover:opacity-100"
        onPointerDown={(event) => {
          dragRef.current = {
            startX: event.clientX,
            startWidth: width,
          };
        }}
      />
      <div className="min-h-0 flex-1 overflow-auto p-3">
        {downloadError && (
          <p role="alert" className="mb-2 text-xs text-destructive">
            {downloadError}
          </p>
        )}
        {isLoading ? (
          <p className="text-sm text-muted-foreground" role="status">
            {t("wally.preview.loading")}
          </p>
        ) : error ? (
          <p role="alert" className="text-sm text-destructive">
            {error instanceof Error ? error.message : t("wally.preview.loadFailed")}
          </p>
        ) : isSales && sales && business && printable ? (
          <div className="mx-auto w-full max-w-[48rem] origin-top scale-[0.92] bg-white shadow-sm print:scale-100 print:shadow-none">
            <PrintLayoutRenderer
              layoutId={layoutId}
              doc={printable}
              business={business}
              stateNames={stateNames}
              docTitle={resolveDefaultTitleForDoc(
                sales.doc_type,
                sales.document_kind,
                printLayoutRegistry[layoutId].design,
              )}
              copyBadge=""
              accentColor="#1D4ED8"
              safeLogo={business.logo_data_url ?? null}
              safeSignature={null}
              logoMode="default"
              signatureMode="hidden"
              qrImgSrc={null}
              meta={emptyTemplateMeta()}
              rawSalesInvoice={sales}
            />
          </div>
        ) : (
          <PlainDetails
            doc={document}
            sales={sales}
            bill={purchaseQuery.data}
            payment={paymentQuery.data}
          />
        )}
      </div>
    </aside>
  );
}

/** Plain React-text details for records without a print layout. */
function PlainDetails({
  doc,
  sales,
  bill,
  payment,
}: {
  doc: DocumentRef;
  sales?: SalesInvoiceDto;
  bill?: PurchaseBillDto;
  payment?: PaymentDto;
}) {
  const { t } = useTranslation();
  const rows: [string, string][] = [];
  if (sales) {
    rows.push([t("wally.preview.number"), sales.doc_number ?? t("wally.preview.draft")]);
    rows.push([t("wally.preview.party"), sales.party_name_snapshot]);
    rows.push([t("wally.preview.date"), sales.doc_date]);
    rows.push([t("wally.preview.total"), `INR ${sales.grand_total}`]);
    rows.push([t("wally.preview.status"), sales.status]);
  } else if (bill) {
    rows.push([t("wally.preview.number"), bill.doc_number ?? t("wally.preview.draft")]);
    rows.push([t("wally.preview.party"), bill.vendor_name_snapshot]);
    rows.push([t("wally.preview.date"), bill.bill_date]);
    rows.push([t("wally.preview.total"), `INR ${bill.grand_total}`]);
    rows.push([t("wally.preview.status"), bill.status]);
  } else if (payment) {
    rows.push([t("wally.preview.number"), payment.doc_number]);
    rows.push([t("wally.preview.party"), payment.party_name]);
    rows.push([t("wally.preview.date"), payment.payment_date]);
    rows.push([t("wally.preview.total"), `INR ${payment.amount}`]);
    rows.push([t("wally.preview.status"), payment.status]);
  }
  return (
    <div className="flex flex-col gap-3">
      <p className="m-0 text-xs text-muted-foreground">
        {t("wally.preview.plainDetails")}
      </p>
      <dl className="grid grid-cols-[8rem_1fr] gap-x-3 gap-y-2 text-sm">
        {rows.map(([label, value]) => (
          <div key={label} className="contents">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="m-0 break-words">{value}</dd>
          </div>
        ))}
        {rows.length === 0 && (
          <div className="contents">
            <dt className="text-muted-foreground">{t("wally.preview.number")}</dt>
            <dd className="m-0 break-words">{doc.title}</dd>
          </div>
        )}
      </dl>
    </div>
  );
}

/** Wrapper that switches to an overlay sheet on narrow windows. */
export function PreviewPanelLayout({
  children,
  panel,
  open,
}: {
  children: React.ReactNode;
  panel: React.ReactNode;
  open: boolean;
}) {
  const [narrow, setNarrow] = useState(false);
  useEffect(() => {
    const query = window.matchMedia("(max-width: 900px)");
    const update = () => setNarrow(query.matches);
    update();
    query.addEventListener?.("change", update);
    return () => query.removeEventListener?.("change", update);
  }, []);
  return (
    <div className={cn("relative flex h-full min-h-0 w-full", open && !narrow && "gap-0")}>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
      {open &&
        (narrow ? (
          <div
            className="absolute inset-0 z-40 flex justify-end bg-black/30"
            role="dialog"
            aria-modal="true"
          >
            <div className="relative flex h-full w-[min(92vw,34rem)] flex-col bg-background shadow-xl motion-reduce:transition-none">
              {panel}
            </div>
          </div>
        ) : (
          <div className="relative flex h-full min-h-0 max-w-[55%] shrink-0">{panel}</div>
        ))}
    </div>
  );
}

export { printLayoutRegistry };
export const previewPaneWidth = { min: 280, max: 760, default: 420 };
