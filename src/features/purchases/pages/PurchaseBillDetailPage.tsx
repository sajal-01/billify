// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { PageActions } from "@/components/common/PageActions";
import { SelectAllLines } from "@/components/common/SelectAllLines";
import { useLineSelection } from "@/components/common/useLineSelection";
import { SortableTableHeading, type SortDirection } from "@/components/ui/sortable-table-heading";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Banknote,
  CircleX,
  FileMinus,
  FileUp,
  Pencil,
  Printer,
  RefreshCw,
  Send,
} from "lucide-react";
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
  usePostPurchaseBill,
  usePurchaseBillDetail,
} from "@/features/purchases/api/purchases-api";
import {
  useConvertDocument,
  useDocumentWorkflow,
  useTransitionDocument,
} from "@/features/documents/api/workflow-api";
import { WorkflowStatusBadge } from "@/features/documents/components/WorkflowStatusBadge";
import { DocumentLineage } from "@/features/documents/components/DocumentLineage";
import { InvoicePrintPreviewDialog } from "@/features/sales/components/InvoicePrintPreviewDialog";
import { RecordReceiptDialog } from "@/features/payments/components/RecordReceiptDialog";
import { RcmSelfInvoicePanel } from "@/features/purchases/components/RcmSelfInvoicePanel";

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

const PO_TRANSITION_ACTION_KEYS: Record<string, string> = {
  approved: "approve",
  sent: "send",
  closed: "close",
};

function poTransitionConsequence(status: string): string {
  switch (status) {
    case "approved":
      return "This approves the purchase order internally. No stock or ledger entry is created.";
    case "sent":
      return "This marks the order as sent to the vendor. No stock or ledger entry is created.";
    case "closed":
      return "This closes the purchase order. No further commercial transitions will be available.";
    default:
      return "This changes the commercial status of the purchase order.";
  }
}

/**
 * Line shape shared with the document conversion dialog. Mirrors the derived
 * purchase-order tracking line so the dialog can default to the pending
 * quantity and disable fully-received lines.
 */
export type PurchaseConversionSourceLine = {
  line_no: number;
  item_name: string;
  ordered_qty: string;
  received_qty: string;
  pending_qty: string;
  over_received: boolean;
};

export type PurchaseConversionTarget = {
  docType: string;
  label: string;
};

export type PurchaseConversionSelection = {
  lines: Array<{ line_no: number; quantity: string }>;
};

/** Exact quantity comparison without floating point; `null` means malformed. */
function quantityThousandths(value: string): bigint | null {
  const trimmed = value.trim();
  if (!/^(?:0|[1-9]\d*)(?:\.\d{1,3})?$/.test(trimmed)) return null;
  const [whole, fraction = ""] = trimmed.split(".");
  return BigInt(whole) * 1000n + BigInt(fraction.padEnd(3, "0"));
}

function quantityGreaterThan(value: string, limit: string): boolean {
  const left = quantityThousandths(value);
  const right = quantityThousandths(limit);
  return left !== null && right !== null && left > right;
}

type PurchaseConversionDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sourceLines: PurchaseConversionSourceLine[];
  allowedTargets: PurchaseConversionTarget[];
  onConfirm: (selection: PurchaseConversionSelection) => void;
  submitting: boolean;
  error: string | null;
};

/**
 * Purchase-side conversion dialog. This is the local implementation used until
 * the shared `src/features/documents/components/ConversionDialog` is in the
 * tree; its props match that component (`sourceLines`, `allowedTargets`,
 * `onConfirm(selection)`), so the call site swaps over without changing state.
 */
export function PurchaseConversionDialog({
  open,
  onOpenChange,
  sourceLines,
  allowedTargets,
  onConfirm,
  submitting,
  error,
}: PurchaseConversionDialogProps) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState<ReadonlySet<number>>(() => {
    const next = new Set<number>();
    for (const line of sourceLines) {
      if (quantityGreaterThan(line.pending_qty, "0")) next.add(line.line_no);
    }
    return next;
  });
  const [quantities, setQuantities] = useState<Record<number, string>>(() => {
    const next: Record<number, string> = {};
    for (const line of sourceLines) {
      if (quantityGreaterThan(line.pending_qty, "0")) {
        next[line.line_no] = line.pending_qty;
      }
    }
    return next;
  });
  const [lineErrors, setLineErrors] = useState<Record<number, string>>({});
  const [formError, setFormError] = useState<string | null>(null);

  const overReceiptLines = sourceLines.filter(
    (line) =>
      selected.has(line.line_no) &&
      quantityGreaterThan(
        quantities[line.line_no] ?? "",
        line.ordered_qty,
      ),
  );

  function toggleLine(lineNo: number, checked: boolean) {
    setSelected((current) => {
      const next = new Set(current);
      if (checked) next.add(lineNo);
      else next.delete(lineNo);
      return next;
    });
    setLineErrors((current) => {
      if (!(lineNo in current)) return current;
      const next = { ...current };
      delete next[lineNo];
      return next;
    });
    setFormError(null);
  }

  function setQuantity(lineNo: number, value: string) {
    setQuantities((current) => ({ ...current, [lineNo]: value }));
    setLineErrors((current) => {
      if (!(lineNo in current)) return current;
      const next = { ...current };
      delete next[lineNo];
      return next;
    });
    setFormError(null);
  }

  function handleSubmit() {
    const nextErrors: Record<number, string> = {};
    const lines: PurchaseConversionSelection["lines"] = [];
    for (const line of sourceLines) {
      if (!selected.has(line.line_no)) continue;
      const raw = (quantities[line.line_no] ?? "").trim();
      const quantity = quantityThousandths(raw);
      if (quantity === null || quantity <= 0n) {
        nextErrors[line.line_no] = "Enter a quantity greater than zero.";
        continue;
      }
      // Over-receipt (more than ordered) is a warning the backend tolerates.
      // Quantities between pending and ordered are a partial-conversion error.
      if (
        !quantityGreaterThan(raw, line.ordered_qty) &&
        quantityGreaterThan(raw, line.pending_qty)
      ) {
        nextErrors[line.line_no] = t(
          "documentWorkflow.conversion.overRemaining",
          { remaining: formatQuantity(line.pending_qty) },
        );
        continue;
      }
      lines.push({ line_no: line.line_no, quantity: raw });
    }
    setLineErrors(nextErrors);
    if (Object.keys(nextErrors).length > 0) {
      setFormError(null);
      return;
    }
    if (lines.length === 0) {
      setFormError(t("documentWorkflow.conversion.nothingSelected"));
      return;
    }
    setFormError(null);
    onConfirm({ lines });
  }

  const targetLabel = allowedTargets[0]?.label ?? "Vendor Bill";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            {t("documentWorkflow.conversion.title", { target: targetLabel })}
          </DialogTitle>
          <DialogDescription>
            {t("documentWorkflow.conversion.description")}
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          {formError && (
            <p role="alert" className="text-sm text-destructive">
              {formError}
            </p>
          )}
          {error && (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          )}
          {overReceiptLines.length > 0 && (
            <p
              role="status"
              className="rounded-md border border-warning p-2 text-sm text-warning"
            >
              Receiving more than the ordered quantity. The backend applies the
              configured tolerance and records a warning; submission is still
              allowed.
            </p>
          )}
          <div className="table-scroll overflow-x-auto rounded border border-border">
            <table className="w-full text-left text-sm">
              <caption className="sr-only">Lines to convert</caption>
              <thead className="border-b border-border bg-muted text-xs uppercase text-muted-foreground">
                <tr>
                  <th scope="col" className="w-10 p-2">
                    <span className="sr-only">Select</span>
                  </th>
                  <th scope="col" className="p-2">
                    #
                  </th>
                  <th scope="col" className="p-2">
                    Item
                  </th>
                  <th scope="col" className="p-2 text-right">
                    Ordered
                  </th>
                  <th scope="col" className="p-2 text-right">
                    Received
                  </th>
                  <th scope="col" className="p-2 text-right">
                    {t("documentWorkflow.conversion.remaining")}
                  </th>
                  <th scope="col" className="p-2">
                    {t("documentWorkflow.conversion.quantity")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {sourceLines.map((line) => {
                  const fullyReceived = !quantityGreaterThan(
                    line.pending_qty,
                    "0",
                  );
                  const lineError = lineErrors[line.line_no];
                  return (
                    <tr
                      key={line.line_no}
                      className="border-b border-border last:border-b-0"
                    >
                      <td className="p-2 text-center">
                        <input
                          type="checkbox"
                          checked={selected.has(line.line_no)}
                          disabled={fullyReceived}
                          onChange={(event) =>
                            toggleLine(line.line_no, event.currentTarget.checked)
                          }
                          aria-label={`Select line ${line.line_no}: ${line.item_name}`}
                          className="size-4 cursor-pointer align-middle accent-primary disabled:cursor-not-allowed"
                        />
                      </td>
                      <td className="p-2">{line.line_no}</td>
                      <td className="p-2">
                        <div className="font-medium">{line.item_name}</div>
                        {fullyReceived && (
                          <div className="text-xs text-muted-foreground">
                            Fully received
                          </div>
                        )}
                        {line.over_received && (
                          <div className="text-xs text-warning">
                            Already over-received; tolerance applies.
                          </div>
                        )}
                      </td>
                      <td className="p-2 text-right">
                        {formatQuantity(line.ordered_qty)}
                      </td>
                      <td className="p-2 text-right">
                        {formatQuantity(line.received_qty)}
                      </td>
                      <td className="p-2 text-right">
                        {formatQuantity(line.pending_qty)}
                      </td>
                      <td className="p-2">
                        <Input
                          type="text"
                          inputMode="decimal"
                          value={quantities[line.line_no] ?? ""}
                          disabled={
                            fullyReceived || !selected.has(line.line_no)
                          }
                          aria-label={`Convert quantity for line ${line.line_no}`}
                          aria-invalid={Boolean(lineError) || undefined}
                          onChange={(event) =>
                            setQuantity(line.line_no, event.currentTarget.value)
                          }
                        />
                        {lineError && (
                          <p
                            role="alert"
                            className="mt-1 text-xs text-destructive"
                          >
                            {lineError}
                          </p>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <div className="flex justify-end gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => onOpenChange(false)}
            >
              Cancel
            </Button>
            <Button
              aria-busy={submitting}
              type="button"
              disabled={submitting}
              onClick={handleSubmit}
            >
              {submitting
                ? "Creating…"
                : t("documentWorkflow.conversion.confirm")}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

export function PurchaseBillDetailPage() {
  const { billId } = useParams();
  const navigate = useNavigate();
  const { t } = useTranslation();
  const pageRef = useRef<HTMLElement | null>(null);


  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const detailQuery = usePurchaseBillDetail(scope, billId);
  useReveal(
    pageRef,
    "pageEnter",
    ".purchase-detail-reveal",
    detailQuery.isSuccess,
  );
  const postMutation = usePostPurchaseBill(scope);
  const cancelMutation = useCancelPurchaseBill(scope);
  const convertMutation = useConvertDocument(scope);
  const transitionMutation = useTransitionDocument(scope);

  const [cancelOpen, setCancelOpen] = useState(false);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [convertOpen, setConvertOpen] = useState(false);
  const [cancelReason, setCancelReason] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [cancelFieldErr, setCancelFieldErr] = useState<string | null>(null);
  const [transitionTarget, setTransitionTarget] = useState<string | null>(null);

  const selection = useLineSelection(detailQuery.data?.id, detailQuery.data?.lines);
  const [lineDirection, setLineDirection] = useState<SortDirection>("asc");

  const isPurchaseOrder = detailQuery.data?.doc_type === "purchase_order";
  const workflowQuery = useDocumentWorkflow(
    isPurchaseOrder ? "purchase_order" : "",
    detailQuery.data?.id ?? "",
    Boolean(isPurchaseOrder),
  );

  if (detailQuery.isPending) {
    return <p role="status">Loading purchase document…</p>;
  }
  if (detailQuery.isError || !detailQuery.data) {
    return (
      <div role="alert" className="diagnostic space-y-3">
        <p>Unable to load purchase document.</p>
      </div>
    );
  }

  const doc = detailQuery.data;

  const poTransitions = (workflowQuery.data?.allowed_transitions ?? []).filter(
    (status) => Boolean(PO_TRANSITION_ACTION_KEYS[status]),
  );
  const poTracking = doc.po_tracking;
  const poLines = poTracking?.po_lines ?? [];
  const conversionTargets: PurchaseConversionTarget[] = [
    { docType: "purchase_bill", label: "Vendor Bill" },
  ];

  async function performPoTransition(status: string) {
    setActionError(null);
    try {
      await transitionMutation.mutateAsync({
        doc_type: doc.doc_type,
        id: doc.id,
        to_status: status,
        note: null,
      });
      setTransitionTarget(null);
    } catch (err: unknown) {
      setTransitionTarget(null);
      setActionError(
        err instanceof IpcError
          ? err.message
          : "Unable to change the purchase order status.",
      );
    }
  }

  async function handleConvertPoToBill(selection?: PurchaseConversionSelection) {
    if (!financialYearId) return;
    setActionError(null);
    try {
      const created = await convertMutation.mutateAsync({
        source_doc_type: "purchase_order",
        source_doc_id: doc.id,
        target_doc_type: "purchase_bill",
        target_doc_date: todayISO(),
        target_financial_year_id: financialYearId,
        // Per-line quantities keep partial receipts exact. With no selection
        // the backend converts every line at its full remaining quantity.
        line_numbers: [],
        ...(selection ? { line_quantities: selection.lines } : {}),
        lock_quoted_prices: false,
      });
      setConvertOpen(false);
      await Promise.all([detailQuery.refetch(), workflowQuery.refetch()]);
      void navigate(`/purchases/${created}/edit`);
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
      <PageActions>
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
            <>
              {poTransitions.map((status) => (
                <Button
                  key={status}
                  type="button"
                  variant="outline"
                  disabled={transitionMutation.isPending}
                  className="min-h-11 min-w-11"
                  onClick={() => setTransitionTarget(status)}
                >
                  <RefreshCw className="size-4" aria-hidden="true" />
                  {t(
                    `documentWorkflow.action.${PO_TRANSITION_ACTION_KEYS[status]}`,
                  )}
                </Button>
              ))}
              <Button
                type="button"
                disabled={convertMutation.isPending}
                onClick={() => {
                  setActionError(null);
                  if (poLines.length > 0) {
                    setConvertOpen(true);
                  } else {
                    void handleConvertPoToBill();
                  }
                }}
                className="min-h-11 min-w-11"
              >
                <FileUp className="size-4" aria-hidden="true" /> Convert to Purchase Bill
              </Button>
            </>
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

      <DocumentLineage docType={doc.doc_type} docId={doc.id} scope={scope} />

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
            <WorkflowStatusBadge
              status={doc.workflow_status}
              fallbackStatus={doc.status}
            />
            {doc.is_reverse_charge && (
              <span className="rounded border border-warning px-2 py-1">
                Reverse Charge (RCM)
              </span>
            )}
          </div>
        </div>

        <RcmSelfInvoicePanel bill={doc} />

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

        {poTracking && (
          <section
            aria-label="Purchase order tracking"
            className="diagnostic my-0 space-y-3 text-sm"
          >
            <h2 className="m-0 text-sm font-semibold">
              Purchase order tracking
            </h2>
            <dl className="grid gap-x-4 gap-y-1 sm:grid-cols-2 lg:grid-cols-3">
              <div>
                <dt className="text-xs text-muted-foreground">
                  Delivery location
                </dt>
                <dd className="m-0">{poTracking.delivery_location ?? "—"}</dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">
                  Expected delivery
                </dt>
                <dd className="m-0">
                  {poTracking.expected_delivery_date
                    ? formatDate(poTracking.expected_delivery_date)
                    : "—"}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">
                  Vendor quote
                </dt>
                <dd className="m-0">
                  {poTracking.vendor_quote_ref ?? "—"}
                  {poTracking.vendor_quote_date
                    ? ` · ${formatDate(poTracking.vendor_quote_date)}`
                    : ""}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">Indent no</dt>
                <dd className="m-0">{poTracking.indent_no ?? "—"}</dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">Cost centre</dt>
                <dd className="m-0">{poTracking.cost_centre ?? "—"}</dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">
                  Payment terms
                </dt>
                <dd className="m-0">
                  {poTracking.advance_percent}% advance
                  {poTracking.net_days != null
                    ? ` · ${poTracking.net_days} days`
                    : ""}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">
                  Delivery terms
                </dt>
                <dd className="m-0">
                  {[
                    poTracking.freight_paid_by,
                    poTracking.packing_terms,
                    poTracking.insurance_terms,
                  ]
                    .filter(Boolean)
                    .join(" · ") || "—"}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">
                  Quality / test certificate
                </dt>
                <dd className="m-0">
                  {poTracking.quality_requirements ?? "—"}
                  {poTracking.test_certificate_required
                    ? " · Test certificate required"
                    : ""}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted-foreground">Approval</dt>
                <dd className="m-0">
                  {poTracking.approved_by ?? "—"}
                  {poTracking.approved_on
                    ? ` · ${formatDate(poTracking.approved_on)}`
                    : ""}
                </dd>
              </div>
            </dl>

            {poLines.length > 0 && (
              <div className="table-scroll overflow-x-auto rounded border border-border">
                <table className="w-full text-left text-sm">
                  <caption className="sr-only">
                    Ordered, received and pending quantities
                  </caption>
                  <thead className="border-b border-border bg-muted text-xs uppercase text-muted-foreground">
                    <tr>
                      <th scope="col" className="p-2">
                        #
                      </th>
                      <th scope="col" className="p-2">
                        Item
                      </th>
                      <th scope="col" className="p-2">
                        Vendor part
                      </th>
                      <th scope="col" className="p-2">
                        Required by
                      </th>
                      <th scope="col" className="p-2 text-right">
                        Ordered
                      </th>
                      <th scope="col" className="p-2 text-right">
                        Received
                      </th>
                      <th scope="col" className="p-2 text-right">
                        Pending
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {poLines.map((line) => (
                      <tr key={line.line_id} className="border-b border-border">
                        <td className="p-2">{line.line_no}</td>
                        <td className="p-2">{line.item_name}</td>
                        <td className="p-2">
                          {line.vendor_part_code ?? "—"}
                        </td>
                        <td className="p-2">
                          {line.required_by_date
                            ? formatDate(line.required_by_date)
                            : "—"}
                        </td>
                        <td className="p-2 text-right">
                          {formatQuantity(line.ordered_qty)}
                        </td>
                        <td className="p-2 text-right">
                          {formatQuantity(line.received_qty)}
                        </td>
                        <td className="p-2 text-right">
                          {formatQuantity(line.pending_qty)}
                          {line.over_received && (
                            <span className="ml-2 rounded border border-destructive px-1 py-0.5 text-[10px] text-destructive">
                              Over-received
                            </span>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>
        )}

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

      <Dialog
        open={transitionTarget !== null}
        onOpenChange={(open) => {
          if (!open) setTransitionTarget(null);
        }}
      >
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              {transitionTarget
                ? t(
                    `documentWorkflow.action.${
                      PO_TRANSITION_ACTION_KEYS[transitionTarget] ?? ""
                    }`,
                  )
                : "Confirm purchase order status"}
            </DialogTitle>
            <DialogDescription>
              {transitionTarget
                ? poTransitionConsequence(transitionTarget)
                : "Confirm this purchase order status change."}
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => setTransitionTarget(null)}
            >
              Cancel
            </Button>
            <Button
              aria-busy={transitionMutation.isPending}
              type="button"
              disabled={transitionMutation.isPending}
              onClick={() => {
                if (transitionTarget) {
                  void performPoTransition(transitionTarget);
                }
              }}
            >
              {transitionMutation.isPending ? "Saving…" : "Confirm"}
            </Button>
          </div>
        </DialogContent>
      </Dialog>

      {poLines.length > 0 && convertOpen && (
        <PurchaseConversionDialog
          open={convertOpen}
          onOpenChange={(open) => {
            setConvertOpen(open);
            if (open) setActionError(null);
          }}
          sourceLines={poLines}
          allowedTargets={conversionTargets}
          onConfirm={(selection) => {
            void handleConvertPoToBill(selection);
          }}
          submitting={convertMutation.isPending}
          error={actionError}
        />
      )}
    </section>
  );
}
