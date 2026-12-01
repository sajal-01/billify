// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useRef, useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useCancelSalesInvoice,
  useDuplicateSalesAsDocType,
  useDuplicateSalesInvoice,
  useIssueSalesInvoice,
  useSalesInvoiceDetail,
} from "@/features/sales/api/sales-api";
import { GstPortalExport } from "@/features/sales/components/GstPortalExport";
import { InvoicePrintPreviewDialog } from "@/features/sales/components/InvoicePrintPreviewDialog";
import { RecordReceiptDialog } from "@/features/payments/components/RecordReceiptDialog";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function SalesInvoiceDetailPage() {
  const { invoiceId } = useParams();
  const navigate = useNavigate();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".sales-detail-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const detailQuery = useSalesInvoiceDetail(scope, invoiceId);
  const issueMutation = useIssueSalesInvoice(scope);
  const cancelMutation = useCancelSalesInvoice(scope);
  const duplicateMutation = useDuplicateSalesInvoice(scope);
  const convertMutation = useDuplicateSalesAsDocType(scope);

  const [cancelOpen, setCancelOpen] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [cancelReason, setCancelReason] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [cancelFieldErr, setCancelFieldErr] = useState<string | null>(null);

  if (detailQuery.isPending) {
    return <p role="status">Loading document…</p>;
  }
  if (detailQuery.isError || !detailQuery.data) {
    return (
      <div role="alert" className="diagnostic space-y-3">
        <p>Unable to load sales document.</p>
        <Link to="/sales">Back to sales</Link>
      </div>
    );
  }

  const doc = detailQuery.data;

  async function handleCancel() {
    setCancelFieldErr(null);
    setActionError(null);
    if (!cancelReason.trim()) {
      setCancelFieldErr("Cancellation reason is required.");
      return;
    }
    try {
      await cancelMutation.mutateAsync({
        id: doc.id,
        reason: cancelReason.trim(),
      });
      setCancelOpen(false);
      setCancelReason("");
    } catch (err: unknown) {
      setCancelFieldErr(
        err instanceof IpcError ? err.message : "Unable to cancel document.",
      );
    }
  }

  async function handleDuplicate() {
    if (!financialYearId) return;
    setActionError(null);
    try {
      const dup = await duplicateMutation.mutateAsync({
        sourceId: doc.id,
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

  async function handleConvertToInvoice() {
    if (!financialYearId) return;
    setActionError(null);
    try {
      const converted = await convertMutation.mutateAsync({
        sourceId: doc.id,
        targetDocType: "sales_invoice",
        targetDocDate: todayISO(),
        targetFinancialYearId: financialYearId,
      });
      void navigate(`/sales/${converted.id}/edit`);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError
          ? err.message
          : "Unable to convert to tax invoice.",
      );
    }
  }

  async function handleIssueDraft() {
    setActionError(null);
    try {
      await issueMutation.mutateAsync(doc.id);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Unable to issue document.",
      );
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label={doc.doc_number ?? "Draft document"}
      className="sales-detail-reveal space-y-4"
    >
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <Link to="/sales" className="text-sm text-primary underline">
            ← Back to sales
          </Link>
          <h1 className="mt-1 mb-1">
            {doc.doc_number ?? "Draft Document"}
          </h1>
          <div className="flex flex-wrap gap-2 text-xs font-medium">
            <span className="rounded border border-border bg-muted px-2 py-1 uppercase">
              {doc.doc_type.replace(/_/g, " ")}
            </span>
            <span className="rounded border border-border px-2 py-1 uppercase">
              {doc.document_kind.replace(/_/g, " ")}
            </span>
            <span
              className={`rounded border px-2 py-1 uppercase ${
                doc.status === "issued"
                  ? "border-success text-success"
                  : doc.status === "cancelled"
                    ? "border-destructive text-destructive"
                    : "border-border text-muted-foreground"
              }`}
            >
              {doc.status}
            </span>
            {doc.is_reverse_charge && (
              <span className="rounded border border-warning px-2 py-1">
                Reverse Charge
              </span>
            )}
          </div>
        </div>

        <div className="flex flex-wrap gap-2">
          {doc.status === "draft" && (
            <>
              <Link
                to={`/sales/${doc.id}/edit`}
                className="inline-flex min-h-11 min-w-11 items-center rounded-lg border border-border px-3 py-2 text-sm"
              >
                Edit draft
              </Link>
              <button
                type="button"
                disabled={issueMutation.isPending}
                onClick={() => {
                  void handleIssueDraft();
                }}
                className="min-h-11 min-w-11 bg-primary text-primary-foreground"
              >
                Issue now
              </button>
            </>
          )}
          {doc.status === "issued" && (
            <>
              {doc.doc_type === "sales_invoice" && (
                <>
                  <button
                    type="button"
                    onClick={() => setReceiptOpen(true)}
                    className="min-h-11 min-w-11 bg-primary text-primary-foreground"
                  >
                    Record receipt
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      void navigate(
                        `/sales/new?docType=credit_note&linkedInvoiceId=${doc.id}`,
                      )
                    }
                    className="min-h-11 min-w-11"
                  >
                    Create credit note
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      void navigate(
                        `/sales/new?docType=debit_note&linkedInvoiceId=${doc.id}`,
                      )
                    }
                    className="min-h-11 min-w-11"
                  >
                    Create debit note
                  </button>
                </>
              )}
              <button
                type="button"
                onClick={() => setCancelOpen(true)}
                className="min-h-11 min-w-11 text-destructive"
              >
                Cancel invoice
              </button>
            </>
          )}
          {(doc.doc_type === "quotation" ||
            doc.doc_type === "proforma_invoice" ||
            doc.doc_type === "delivery_challan") && (
            <button
              type="button"
              disabled={convertMutation.isPending}
              onClick={() => {
                void handleConvertToInvoice();
              }}
              className="min-h-11 min-w-11 bg-primary text-primary-foreground"
            >
              Convert to Tax Invoice
            </button>
          )}
          <button
            type="button"
            onClick={() => setPreviewOpen(true)}
            className="min-h-11 min-w-11"
          >
            Print / PDF
          </button>
          <button
            type="button"
            disabled={duplicateMutation.isPending}
            onClick={() => {
              void handleDuplicate();
            }}
            className="min-h-11 min-w-11"
          >
            Duplicate as draft
          </button>
        </div>
      </div>

      {actionError && (
        <p role="alert" className="rounded border border-destructive p-2 text-sm text-destructive">
          {actionError}
        </p>
      )}

      {scope &&
        doc.business_id === scope.businessId &&
        doc.financial_year_id === scope.financialYearId &&
        doc.id === invoiceId &&
        doc.status === "issued" &&
        doc.doc_type === "sales_invoice" &&
        doc.document_kind === "tax_invoice" &&
        doc.supplier_registration_type === "regular" &&
        doc.buyer_type === "registered" && (
          <GstPortalExport
            key={JSON.stringify([
              scope.businessId,
              scope.financialYearId,
              doc.id,
            ])}
            scope={scope}
            invoiceId={doc.id}
            supportsRoadExport={
              doc.lines.length > 0 &&
              doc.lines.every((line) => !line.is_service_snapshot)
            }
          />
        )}

      {doc.status === "cancelled" && (
        <div role="status" className="rounded-md border border-destructive p-3 text-sm">
          <strong>Cancelled:</strong> {doc.cancel_reason}
        </div>
      )}

      <div className="grid gap-4 sm:grid-cols-2">
        <div className="diagnostic">
          <h2>Party snapshot</h2>
          <dl>
            <dt>Party</dt>
            <dd>{doc.party_name_snapshot}</dd>
            <dt>GSTIN</dt>
            <dd>{doc.party_gstin_snapshot ?? "Unregistered"}</dd>
            <dt>Billing address</dt>
            <dd>{doc.party_billing_address_snapshot ?? "—"}</dd>
            <dt>Place of supply</dt>
            <dd>State {doc.place_of_supply_state_code}</dd>
          </dl>
        </div>

        <div className="diagnostic">
          <h2>Document details</h2>
          <dl>
            <dt>Date</dt>
            <dd>{formatDate(doc.doc_date)}</dd>
            <dt>Due date</dt>
            <dd>{doc.due_date ? formatDate(doc.due_date) : "—"}</dd>
            <dt>Tax regime</dt>
            <dd>{doc.tax_regime.replace(/_/g, " ")}</dd>
            {doc.linked_invoice_id && (
              <>
                <dt>Linked invoice</dt>
                <dd>
                  <Link
                    to={`/sales/${doc.linked_invoice_id}`}
                    className="text-primary underline"
                  >
                    View original invoice
                  </Link>
                </dd>
              </>
            )}
          </dl>
        </div>
      </div>

      <div className="overflow-x-auto rounded-lg border border-border">
        <table className="w-full text-left text-sm">
          <thead className="border-b bg-muted">
            <tr>
              <th className="p-2">#</th>
              <th className="p-2">Item</th>
              <th className="p-2">HSN/SAC</th>
              <th className="p-2">Qty</th>
              <th className="p-2">Rate</th>
              <th className="p-2">Discount</th>
              <th className="p-2">Taxable</th>
              <th className="p-2">GST</th>
              <th className="p-2 text-right">Line Total</th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line) => (
              <tr key={line.id} className="border-b">
                <td className="p-2">{line.line_no}</td>
                <td className="p-2">{line.item_name_snapshot}</td>
                <td className="p-2 font-mono">{line.hsn_sac_snapshot || "—"}</td>
                <td className="p-2">
                  {formatQuantity(line.quantity)} {line.unit_code_snapshot}
                </td>
                <td className="p-2">{formatINR(line.unit_price)}</td>
                <td className="p-2">{formatINR(line.discount_amount)}</td>
                <td className="p-2">{formatINR(line.taxable_value)}</td>
                <td className="p-2">
                  {formatINR(line.total_tax)} (
                  {(line.gst_rate_bps / 100).toFixed(
                    line.gst_rate_bps % 100 === 0 ? 0 : 2,
                  )}
                  %)
                </td>
                <td className="p-2 text-right font-medium">
                  {formatINR(line.line_total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="diagnostic ml-auto max-w-md space-y-1 text-sm">
        <div className="flex justify-between">
          <span>Taxable value</span>
          <span>{formatINR(doc.total_taxable)}</span>
        </div>
        <div className="flex justify-between">
          <span>CGST</span>
          <span>{formatINR(doc.total_cgst)}</span>
        </div>
        <div className="flex justify-between">
          <span>SGST / UTGST</span>
          <span>{formatINR(doc.total_sgst)}</span>
        </div>
        <div className="flex justify-between">
          <span>IGST</span>
          <span>{formatINR(doc.total_igst)}</span>
        </div>
        <div className="flex justify-between">
          <span>Cess</span>
          <span>{formatINR(doc.total_cess)}</span>
        </div>
        <div className="flex justify-between">
          <span>Round-off</span>
          <span>{formatINR(doc.round_off)}</span>
        </div>
        <div className="flex justify-between border-t border-border pt-2 text-base font-semibold">
          <span>Grand Total</span>
          <span>{formatINR(doc.grand_total)}</span>
        </div>
        <div className="pt-1 text-xs font-medium text-muted-foreground">
          {doc.amount_in_words}
        </div>
      </div>

      <InvoicePrintPreviewDialog
        open={previewOpen}
        onOpenChange={setPreviewOpen}
        invoice={doc}
        scope={scope}
      />

      <RecordReceiptDialog
        open={receiptOpen}
        onOpenChange={setReceiptOpen}
        scope={scope}
        defaultPartyId={doc.party_id}
        defaultInvoiceId={doc.id}
        defaultAmount={doc.grand_total}
      />

      {doc.notes && (
        <div className="diagnostic">
          <h2>Notes</h2>
          <p className="m-0">{doc.notes}</p>
        </div>
      )}

      <Dialog open={cancelOpen} onOpenChange={setCancelOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Cancel issued invoice</DialogTitle>
            <DialogDescription>
              Document number {doc.doc_number} will remain reserved and cannot be
              reused. Provide a cancellation reason.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div>
              <label htmlFor="cancel_reason" className="block text-sm font-medium">
                Cancellation reason *
              </label>
              <textarea
                id="cancel_reason"
                rows={3}
                value={cancelReason}
                onChange={(e) => setCancelReason(e.target.value)}
                className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
              />
              {cancelFieldErr && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {cancelFieldErr}
                </p>
              )}
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setCancelOpen(false)}
                className="min-h-11"
              >
                Keep invoice
              </button>
              <button
                type="button"
                disabled={cancelMutation.isPending}
                onClick={() => {
                  void handleCancel();
                }}
                className="min-h-11 bg-destructive text-destructive-foreground"
              >
                {cancelMutation.isPending ? "Cancelling…" : "Confirm cancel"}
              </button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}
