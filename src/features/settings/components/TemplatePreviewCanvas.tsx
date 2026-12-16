// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  useEffect,
  useRef,
  useState,
  type PointerEvent,
  type RefObject,
} from "react";
import { XIcon, ZoomInIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { DynamicDocumentTemplateRenderer } from "@/features/sales/components/InvoicePreviewLayouts";
import {
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
  resolveDefaultTitleForDoc,
  type InvoiceDesignTemplate,
} from "@/features/sales/pdf/template-model";
import type {
  BusinessProfileDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";

const sampleBusiness: BusinessProfileDto = {
  id: "sample-business",
  legal_name: "Sample Trading Co.",
  registration_type: "regular",
  einvoice_applicable: false,
  hsn_min_digits: 4,
  turnover_10cr_or_more: false,
  gstin: "27AAPFU0939F1ZV",
  address_line1: "12 Market Road",
  city: "Pune",
  state_code: "27",
  pincode: "411001",
  email: "sales@example.com",
  bank_name: "Example Bank",
  bank_account_no: "000000000001",
  invoice_terms: "Payment due within 30 days.",
};

const sampleTax = { cgst: "0.00", sgst: "0.00", igst: "180.00", cess: "0.00" };
const sampleHsn = {
  hsn_sac: "8471",
  gst_rate_bps: 1800,
  cess_bps: 0,
  taxable_value: "1000.00",
  total_tax: "180.00",
  ...sampleTax,
};
const sampleInvoice: SalesInvoiceDto = {
  id: "sample-invoice",
  doc_type: "sales_invoice",
  series_id: "sample-series",
  doc_number: "SAMPLE-001",
  doc_date: "2026-06-15",
  due_date: "2026-07-15",
  financial_year_id: "sample-year",
  business_id: sampleBusiness.id,
  party_id: "sample-buyer",
  buyer_type: "registered",
  supply_type: "b2b",
  supplier_gstin: sampleBusiness.gstin,
  supplier_state_code: "27",
  supplier_registration_type: "regular",
  party_name_snapshot: "Example Retail Co.",
  party_gstin_snapshot: "29BGLPS1234A1Z5",
  party_billing_address_snapshot: "100 Market Road, Bengaluru 560001",
  party_billing_state_code_snapshot: "29",
  party_shipping_address_snapshot: "Warehouse 3, Whitefield, Bengaluru",
  party_shipping_state_code_snapshot: "29",
  place_of_supply_state_code: "29",
  document_kind: "tax_invoice",
  tax_regime: "inter_state_igst",
  is_reverse_charge: false,
  round_off_enabled: false,
  received_now: "0.00",
  settled_amount: "0.00",
  balance_due: "1180.00",
  total_gross: "1000.00",
  total_discount: "0.00",
  total_taxable: "1000.00",
  total_cgst: sampleTax.cgst,
  total_sgst: sampleTax.sgst,
  total_igst: sampleTax.igst,
  total_cess: sampleTax.cess,
  total_tax: sampleHsn.total_tax,
  round_off: "0.00",
  grand_total: "1180.00",
  amount_in_words: "Rupees One Thousand One Hundred Eighty Only",
  hsn_summary: [{ ...sampleHsn, total_quantity: "2" }],
  status: "issued",
  created_at: "2026-06-15T10:00:00Z",
  updated_at: "2026-06-15T10:00:00Z",
  workflow_status: "issued",
  workflow_expired: false,
  allowed_workflow_transitions: [],
  has_successor: false,
  commercial: null,
  created_by_agent: false,
  lines: [
    {
      id: "sample-line",
      line_no: 1,
      item_id: "sample-item",
      item_name_snapshot: "USB Barcode Scanner",
      item_sku_snapshot: "SCANNER-01",
      hsn_sac_snapshot: sampleHsn.hsn_sac,
      unit_code_snapshot: "NOS",
      unit_conversion_ratio_thousandths: 1000,
      base_quantity_thousandths: 0,
      is_service_snapshot: false,
      quantity: "2",
      unit_price: "500.00",
      discount_kind: "none",
      discount_value: 0,
      discount_amount: "0.00",
      gross: "1000.00",
      taxable_value: sampleHsn.taxable_value,
      gst_rate_bps: sampleHsn.gst_rate_bps,
      cess_bps: 0,
      tax_inclusive: false,
      treatment: "taxable",
      total_tax: sampleHsn.total_tax,
      line_total: "1180.00",
      is_optional: false,
      packages: null,
      gross_weight: null,
      net_weight: null,
      batch_no: null,
      serial_no: null,
      expiry_date: null,
      condition_note: null,
      ...sampleTax,
      price_source: null,
      price_list_id: null,
      scheme_id: null,
      scheme_label: null,
      discount_detail: [],
    },
  ],
};
const stateNames = { "27": "Maharashtra", "29": "Karnataka" };
const sampleMeta = emptyTemplateMeta({
  destination: "Bengaluru",
  order_no: "PO-001",
  terms_text: "Payment due within 30 days.",
  buyer_email: "purchasing@example.com",
});
const sampleDocument = mapSalesDtoToPrintable(
  sampleInvoice,
  sampleBusiness,
  sampleMeta,
);
const PAGE_WIDTH = 794;
const PAGE_PADDING = 16;
const ZOOM_STEP = 1.25;
const MAX_ZOOM = 4;
const DOUBLE_TAP_MS = 350;
const TAP_SLOP = 8;
const ZOOM_CURSOR = `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cg fill='none' stroke-linecap='round'%3E%3Cpath d='M14 14l6 6M5 9h8M9 5v8' stroke='white' stroke-width='4'/%3E%3Ccircle cx='9' cy='9' r='7' stroke='white' stroke-width='4'/%3E%3Cpath d='M14 14l6 6M6 9h6M9 6v6' stroke='black' stroke-width='2'/%3E%3Ccircle cx='9' cy='9' r='7' stroke='black' stroke-width='2'/%3E%3C/g%3E%3C/svg%3E") 9 9, zoom-in`;

function clampZoom(zoom: number): number {
  return Math.min(MAX_ZOOM, Math.max(1, zoom));
}

export function TemplatePreviewCanvas({
  design,
  accentColor,
  viewportRef,
  selectionDisabled,
  onSelect,
  onClose,
}: {
  design: InvoiceDesignTemplate;
  accentColor: string;
  viewportRef: RefObject<HTMLDivElement | null>;
  selectionDisabled: boolean;
  onSelect: () => void;
  onClose: () => void;
}) {
  const [fitScale, setFitScale] = useState(1);
  const [zoom, setZoom] = useState(1);
  const [dragging, setDragging] = useState(false);
  const drag = useRef<{
    pointerId: number;
    x: number;
    y: number;
    left: number;
    top: number;
  } | null>(null);
  const press = useRef<{
    pointerId: number;
    x: number;
    y: number;
    time: number;
  } | null>(null);
  const lastTap = useRef<{
    x: number;
    y: number;
    time: number;
    type: string;
  } | null>(null);

  useEffect(() => {
    const viewport = viewportRef.current;
    if (!viewport) return;
    const fit = () => {
      const availableWidth = viewport.clientWidth - PAGE_PADDING * 2;
      if (availableWidth > 0)
        setFitScale(Math.min(1, availableWidth / PAGE_WIDTH));
    };
    fit();
    const observer =
      typeof ResizeObserver === "undefined" ? null : new ResizeObserver(fit);
    observer?.observe(viewport);

    // Chromium delivers trackpad pinch as a Ctrl+wheel event.
    const handleWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      event.preventDefault();
      const step = event.deltaMode === 0 ? 0.01 : 0.12;
      setZoom((current) => clampZoom(current * Math.exp(-event.deltaY * step)));
    };
    viewport.addEventListener("wheel", handleWheel, { passive: false });
    return () => {
      observer?.disconnect();
      viewport.removeEventListener("wheel", handleWheel);
    };
  }, [viewportRef]);

  function startPan(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0 || !event.isPrimary) {
      press.current = null;
      lastTap.current = null;
      return;
    }
    press.current = {
      pointerId: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      time: event.timeStamp,
    };
    const viewport = viewportRef.current;
    if (!viewport || event.pointerType === "touch") return;
    if (
      viewport.scrollWidth <= viewport.clientWidth &&
      viewport.scrollHeight <= viewport.clientHeight
    )
      return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      pointerId: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      left: viewport.scrollLeft,
      top: viewport.scrollTop,
    };
    setDragging(true);
  }

  function movePan(event: PointerEvent<HTMLDivElement>) {
    const down = press.current;
    if (
      down?.pointerId === event.pointerId &&
      Math.hypot(event.clientX - down.x, event.clientY - down.y) > TAP_SLOP
    ) {
      press.current = null;
      lastTap.current = null;
    }
    const start = drag.current;
    if (start?.pointerId !== event.pointerId) return;
    viewportRef.current?.scrollTo({
      left: start.left + start.x - event.clientX,
      top: start.top + start.y - event.clientY,
    });
  }

  function stopPan(event: PointerEvent<HTMLDivElement>) {
    if (drag.current?.pointerId !== event.pointerId) return;
    drag.current = null;
    setDragging(false);
  }

  function finishPointer(event: PointerEvent<HTMLDivElement>) {
    stopPan(event);
    const down = press.current;
    if (down?.pointerId !== event.pointerId) return;
    press.current = null;
    if (
      event.timeStamp - down.time > DOUBLE_TAP_MS ||
      Math.hypot(event.clientX - down.x, event.clientY - down.y) > TAP_SLOP
    ) {
      lastTap.current = null;
      return;
    }
    const previous = lastTap.current;
    if (
      previous &&
      previous.type === event.pointerType &&
      event.timeStamp - previous.time <= DOUBLE_TAP_MS &&
      Math.hypot(event.clientX - previous.x, event.clientY - previous.y) <=
        TAP_SLOP
    ) {
      lastTap.current = null;
      if (zoom === 1) {
        setZoom(2);
      } else {
        setZoom(1);
        viewportRef.current?.scrollTo({ left: 0, top: 0 });
      }
      return;
    }
    lastTap.current = {
      x: event.clientX,
      y: event.clientY,
      time: event.timeStamp,
      type: event.pointerType,
    };
  }

  return (
    <>
      <div
        ref={viewportRef}
        tabIndex={0}
        role="region"
        aria-label="Scrollable template preview"
        className="min-h-0 flex-1 touch-pan-x touch-pan-y overflow-auto overscroll-contain bg-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
        style={{ cursor: dragging ? "grabbing" : ZOOM_CURSOR }}
      >
        <div
          onPointerDown={startPan}
          onPointerMove={movePan}
          onPointerUp={finishPointer}
          onPointerCancel={(event) => {
            stopPan(event);
            press.current = null;
            lastTap.current = null;
          }}
          onLostPointerCapture={stopPan}
          className="min-h-full w-max min-w-full pb-20 select-none"
          style={{ paddingInline: PAGE_PADDING, paddingTop: PAGE_PADDING }}
        >
          <div
            className="mx-auto min-h-[1123px] bg-white p-6 text-slate-900 shadow-sm"
            style={{ width: PAGE_WIDTH, zoom: fitScale * zoom }}
          >
            <DynamicDocumentTemplateRenderer
              design={design}
              doc={sampleDocument}
              rawSalesInvoice={sampleInvoice}
              business={sampleBusiness}
              stateNames={stateNames}
              docTitle={resolveDefaultTitleForDoc(
                sampleDocument.docType,
                sampleDocument.documentKind,
                design,
              )}
              copyBadge="SAMPLE"
              accentColor={accentColor}
              safeLogo={null}
              safeSignature={null}
              logoMode="default"
              signatureMode="default"
              qrImgSrc={null}
              meta={sampleMeta}
              editMode={false}
            />
          </div>
        </div>
      </div>
      <div className="pointer-events-none absolute inset-x-0 bottom-5 flex justify-center gap-3">
        <Button
          type="button"
          size="icon"
          aria-label="Zoom in"
          title="Zoom in"
          disabled={zoom >= MAX_ZOOM}
          onClick={() => setZoom((current) => clampZoom(current * ZOOM_STEP))}
          className="pointer-events-auto size-11 rounded-full p-0 shadow-md shadow-black/30"
        >
          <ZoomInIcon aria-hidden="true" className="size-5" />
        </Button>
        <Button
          type="button"
          disabled={selectionDisabled}
          onClick={onSelect}
          className="pointer-events-auto h-11 bg-success px-5 text-success-foreground shadow-md shadow-black/30 hover:bg-success/90"
        >
          Select
        </Button>
        <Button
          type="button"
          size="icon"
          aria-label="Close preview"
          title="Close preview"
          onClick={onClose}
          className="pointer-events-auto size-11 rounded-full bg-red-700 p-0 text-white shadow-md shadow-black/30 hover:bg-red-800"
        >
          <XIcon aria-hidden="true" className="size-5" />
        </Button>
      </div>
    </>
  );
}
