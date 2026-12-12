// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { PageActions } from "@/components/common/PageActions";
import { SelectAllLines } from "@/components/common/SelectAllLines";
import { useLineSelection } from "@/components/common/useLineSelection";
import { SortableTableHeading, type SortDirection } from "@/components/ui/sortable-table-heading";
import { Button } from "@/components/ui/button";
import { useRef, useState } from "react";
import { Banknote, CircleX, FileMinus, FileUp, Pencil, Printer, Send } from "lucide-react";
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
  useCancelPurchaseBill,
  useDuplicatePurchaseAsDocType,
  usePostPurchaseBill,
  usePurchaseBillDetail,
} from "@/features/purchases/api/purchases-api";
import { InvoicePrintPreviewDialog } from "@/features/sales/components/InvoicePrintPreviewDialog";
import { RecordReceiptDialog } from "@/features/payments/components/RecordReceiptDialog";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function itcLabel(code: string): string {
  switch (code) {
    case "eligible":
      return "Eligible ITC";
    case "blocked_17_5":
      return "Blocked u/s 17(5)";
    case "ineligible":
      return "Ineligible";
    default:
      return code;
  }
}

export function PurchaseBillDetailPage() {
  const { billId } = useParams();
  const navigate = useNavigate();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".purchase-detail-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const detailQuery = usePurchaseBillDetail(scope, billId);
  const postMutation = usePostPurchaseBill(scope);
  const cancelMutation = useCancelPurchaseBill(scope);
  const convertMutation = useDuplicatePurchaseAsDocType(scope);

  const [cancelOpen, setCancelOpen] = useState(false);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [cancelReason, setCancelReason] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [cancelFieldErr, setCancelFieldErr] = useState<string | null>(null);

  const selection = useLineSelection(detailQuery.data?.id, detailQuery.data?.lines);
  const [lineDirection, setLineDirection] = useState<SortDirection>("asc");

  if (detailQuery.isPending) {
    return <p role="status">Loading purchase document…</p>;
  }
  if (detailQuery.isError || !detailQuery.data) {
    return (
      <div role="alert" className="diagnostic space-y-3">
        <p>Unable to load purchase document.</p>
        <PageActions backTo="/purchases" />
      </div>
    );
  }

  const doc = detailQuery.data;

  async function handleConvertPoToBill() {
    if (!financialYearId) return;
    setActionError(null);
    try {
      const created = await convertMutation.mutateAsync({
        sourceId: doc.id,
        targetDocType: "purchase_bill",
        targetBillDate: todayISO(),
        targetFinancialYearId: financialYearId,
      });
      void navigate(`/purchases/${created.id}/edit`);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError
          ? err.message
          : "Unable to convert purchase order to bill.",
      );
    }
  }

  async function handlePostDraft() {
    setActionError(null);
    try {
      await postMutation.mutateAsync(doc.id);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Unable to post purchase bill.",
      );
    }
  }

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
        err instanceof IpcError
          ? err.message
          : "Unable to cancel purchase document.",
      );
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label={doc.doc_number ?? doc.vendor_invoice_no}
      className="purchase-detail-reveal space-y-4"
    >
      <PageActions backTo="/purchases">
          {doc.status === "posted" && (
            <Button
              type="button"
              onClick={() => setCancelOpen(true)}
              variant="destructive" className="min-h-11 min-w-11">
              <CircleX className="size-4" aria-hidden="true" /> Cancel
            </Button>
          )}
          {doc.status === "draft" && (
            <>
              <Link
                to={`/purchases/${doc.id}/edit`}
                className="inline-flex min-h-11 min-w-11 items-center rounded-lg border border-border px-3 py-2 text-sm"
              >
                <Pencil className="me-2 size-4" aria-hidden="true" /> Edit draft
              </Link>
              <Button
                type="button"
                disabled={postMutation.isPending}
                onClick={() => void handlePostDraft()}
                className="min-h-11 min-w-11"
              >
                <Send className="size-4" aria-hidden="true" /> Post bill
              </Button>
            </>
          )}
          {doc.status === "posted" && doc.doc_type === "purchase_bill" && (
            <>
              <Button
                type="button"
                onClick={() => setPaymentOpen(true)}
                variant="success" className="min-h-11 min-w-11">
                <Banknote className="size-4" aria-hidden="true" /> Record vendor payment
              </Button>
              <Button
                type="button"
                onClick={() =>
                  void navigate(
                    `/purchases/new?docType=purchase_return&linkedBillId=${doc.id}`,
                  )
                }
                variant="info" className="min-h-11 min-w-11">
                <FileMinus className="size-4" aria-hidden="true" /> Create purchase return
              </Button>
            </>
          )}
          {doc.doc_type === "purchase_order" && (
            <Button
              type="button"
              disabled={convertMutation.isPending}
              onClick={() => void handleConvertPoToBill()}
              className="min-h-11 min-w-11"
            >
              <FileUp className="size-4" aria-hidden="true" /> Convert to Purchase Bill
            </Button>
          )}
          <Button
            type="button"
            onClick={() => setPreviewOpen(true)}
            variant="outline" className="min-h-11 min-w-11">
            <Printer className="size-4" aria-hidden="true" /> Print / PDF
          </Button>
      </PageActions>

      {actionError && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {actionError}
        </div>
      )}

      {doc.status === "cancelled" && doc.cancel_reason && (
        <div
          role="note"
          className="rounded-md border border-destructive/50 p-3 text-sm"
        >
          <strong>Cancelled:</strong> {doc.cancel_reason}
        </div>
      )}

      <div className="min-w-0 space-y-4 rounded-xl border border-border bg-muted/40 p-3 sm:p-5 dark:bg-black/20">
        <div>
          <h1 className="mt-1 mb-1">
            {doc.doc_number ?? "Draft Purchase"} — {doc.vendor_invoice_no}
          </h1>
          <div className="flex flex-wrap gap-2 text-xs font-medium">
            <span className="rounded border border-border bg-muted px-2 py-1 uppercase">
              {doc.doc_type.replace(/_/g, " ")}
            </span>
            <span className="rounded border border-border px-2 py-1 uppercase">
              {doc.supplier_registration_type}
            </span>
            <span
              className={`rounded border px-2 py-1 uppercase ${
                doc.status === "posted"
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
                Reverse Charge (RCM)
              </span>
            )}
          </div>
        </div>

        {doc.linked_bill_id && (
          <div className="diagnostic my-0 text-sm">
            Linked original bill:{" "}
            <Link
              to={`/purchases/${doc.linked_bill_id}`}
              className="text-primary underline"
            >
              {doc.linked_bill_number ?? doc.linked_bill_id}
            </Link>
            {doc.return_reason && (
              <span className="ml-2 text-muted-foreground">
                ({doc.return_reason})
              </span>
            )}
          </div>
        )}

        <div className="grid gap-4 md:grid-cols-2">
          <div className="diagnostic my-0 space-y-1 text-sm">
            <h2 className="m-0 mb-2">Vendor &amp; Supply Details</h2>
            <p className="m-0 font-semibold">{doc.vendor_name_snapshot}</p>
            {doc.vendor_gstin_snapshot && (
              <p className="m-0 font-mono text-xs">
                GSTIN: {doc.vendor_gstin_snapshot}
              </p>
            )}
            {doc.vendor_address_snapshot && (
              <p className="m-0 text-muted-foreground">
                {doc.vendor_address_snapshot}
              </p>
            )}
            <p className="m-0 text-xs">
              Supplier Inv: <strong>{doc.vendor_invoice_no}</strong> dated{" "}
              {formatDate(doc.vendor_invoice_date)}
            </p>
            <p className="m-0 text-xs">
              Posting date: {formatDate(doc.bill_date)}
              {doc.due_date ? ` · Due ${formatDate(doc.due_date)}` : ""}
            </p>
            <p className="m-0 text-xs">
              Place of supply: {doc.place_of_supply_state_code} · Regime:{" "}
              {doc.tax_regime.replace(/_/g, " ")}
            </p>
          </div>

          <div className="diagnostic my-0 space-y-1 text-sm">
            <h2 className="m-0 mb-2">Amounts &amp; ITC Classification</h2>
            <div className="flex justify-between">
              <span>Taxable value</span>
              <span>{formatINR(doc.total_taxable)}</span>
            </div>
            <div className="flex justify-between">
              <span>CGST / SGST / IGST / Cess</span>
              <span>
                {formatINR(doc.total_cgst)} / {formatINR(doc.total_sgst)} /{" "}
                {formatINR(doc.total_igst)} / {formatINR(doc.total_cess)}
              </span>
            </div>
            <div className="flex justify-between text-success">
              <span>Eligible ITC (Table 4A)</span>
              <span>{formatINR(doc.eligible_itc)}</span>
            </div>
            <div className="flex justify-between text-destructive">
              <span>Blocked ITC u/s 17(5) (Table 4B(1))</span>
              <span>{formatINR(doc.blocked_itc_17_5)}</span>
            </div>
            <div className="flex justify-between text-muted-foreground">
              <span>Ineligible ITC (Table 4D)</span>
              <span>{formatINR(doc.ineligible_itc)}</span>
            </div>
            <div className="flex justify-between border-t border-border pt-2 font-semibold">
              <span>Grand Total (with GST)</span>
              <span>{formatINR(doc.grand_total)}</span>
            </div>
            <div className="flex justify-between font-semibold text-primary">
              <span>
                Vendor Payable{doc.is_reverse_charge ? " (Ex-GST RCM)" : ""}
              </span>
              <span>{formatINR(doc.vendor_payable)}</span>
            </div>
            <p className="m-0 pt-1 text-xs text-muted-foreground">
              {doc.amount_in_words}
            </p>
          </div>
        </div>

        <div tabIndex={0} className="table-scroll diagnostic my-0 overflow-x-auto p-0">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-border bg-muted text-xs uppercase text-muted-foreground">
              <tr>
                <th scope="col" className="w-10 p-3 text-center">
                  <SelectAllLines all={selection.all} mixed={selection.mixed} disabled={doc.lines.length === 0} onChange={selection.setAll} />
                </th>
                <SortableTableHeading direction={lineDirection} onSort={() => setLineDirection(lineDirection === "asc" ? "desc" : "asc")}>#</SortableTableHeading>
                <th className="p-3">Item / HSN</th>
                <th className="p-3">Qty</th>
                <th className="p-3">Rate</th>
                <th className="p-3">Taxable</th>
                <th className="p-3">Tax</th>
                <th className="p-3">Line Total</th>
                <th className="p-3">ITC</th>
              </tr>
            </thead>
            <tbody key={doc.id}>
              {[...doc.lines].sort((a, b) => lineDirection === "asc" ? a.line_no - b.line_no : b.line_no - a.line_no).map((line) => (
                <tr key={line.id} className="border-b border-border has-checked:bg-primary/5">
                  <td className="p-3 text-center">
                    <input
                      type="checkbox"
                      checked={selection.has(line.id)}
                      onChange={(event) => selection.setLine(line.id, event.currentTarget.checked)}
                      aria-label={`Select line ${line.line_no}: ${line.item_name_snapshot}`}
                      className="size-4 cursor-pointer align-middle accent-primary"
                    />
                  </td>
                  <td className="p-3">{line.line_no}</td>
                  <td className="p-3">
                    <div className="font-medium">
                      {line.item_id ? (
                        <Link to={`/inventory/${encodeURIComponent(line.item_id)}`} className="text-primary underline underline-offset-2">
                          {line.item_name_snapshot}
                        </Link>
                      ) : (
                        line.item_name_snapshot
                      )}
                    </div>
                    <div className="font-mono text-xs text-muted-foreground">
                      {line.hsn_sac_snapshot} · {line.treatment}
                    </div>
                  </td>
                  <td className="p-3">
                    {formatQuantity(line.quantity)} {line.unit_code_snapshot}
                  </td>
                  <td className="p-3">{formatINR(line.unit_price)}</td>
                  <td className="p-3">{formatINR(line.taxable_value)}</td>
                  <td className="p-3">{formatINR(line.total_tax)}</td>
                  <td className="p-3 font-medium">
                    {formatINR(line.line_total)}
                  </td>
                  <td className="p-3 text-xs">
                    <span
                      className={`inline-block rounded border px-2 py-0.5 font-medium ${
                        line.itc_eligibility === "eligible"
                          ? "border-success text-success"
                          : "border-destructive text-destructive"
                      }`}
                    >
                      {itcLabel(line.itc_eligibility)}
                    </span>
                    {line.itc_reason && (
                      <div className="mt-1 text-muted-foreground">
                        {line.itc_reason}
                      </div>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        {doc.notes && (
          <div className="diagnostic my-0 text-sm">
            <h3 className="m-0 mb-1 text-xs uppercase text-muted-foreground">
              Notes
            </h3>
            <p className="m-0 whitespace-pre-wrap">{doc.notes}</p>
          </div>
        )}
      </div>

      <Dialog open={cancelOpen} onOpenChange={setCancelOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Cancel posted purchase bill</DialogTitle>
            <DialogDescription>
              Reverses the vendor ledger and marks {doc.vendor_invoice_no} as
              cancelled. Provide an audit reason.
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
                className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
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
                Keep bill
              </button>
              <button
                type="button"
                disabled={cancelMutation.isPending}
                onClick={() => {
                  void handleCancel();
                }}
                className="min-h-11 bg-destructive text-destructive-foreground"
              >
                Confirm cancellation
              </button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      <RecordReceiptDialog
        open={paymentOpen}
        onOpenChange={setPaymentOpen}
        scope={scope}
        defaultPaymentType="payment"
        defaultPartyId={doc.vendor_id}
        defaultInvoiceId={doc.id}
        defaultAmount={doc.vendor_payable}
      />

      <InvoicePrintPreviewDialog
        open={previewOpen}
        onOpenChange={setPreviewOpen}
        purchaseBill={doc}
        scope={scope}
      />
    </section>
  );
}
