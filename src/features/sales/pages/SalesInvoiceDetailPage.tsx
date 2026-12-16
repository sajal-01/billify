// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { BackLink, PageActions } from "@/components/common/PageActions";
import { SelectAllLines } from "@/components/common/SelectAllLines";
import { useLineSelection } from "@/components/common/useLineSelection";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
import { Button, buttonVariants } from "@/components/ui/button";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  FileUp,
  Printer,
  Receipt,
  Send,
  Layers2,
  CreditCardMinus,
  CreditCardPlus,
  FileXCorner,
  PencilLine,
  ScanSearch,
  RefreshCw,
  Truck,
  Link2,
} from "lucide-react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useReveal } from "@/lib/animation";
import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { useQuery } from "@tanstack/react-query";
import { useUIStore } from "@/stores/ui-store";
import {
  useCancelSalesInvoice,
  useDuplicateSalesInvoice,
  useIssueSalesInvoice,
  useSalesInvoiceDetail,
} from "@/features/sales/api/sales-api";
import {
  useAdvanceReceiptCandidates,
  useConvertDocument,
  useDocumentLinks,
  useDocumentWorkflow,
  useLinkAdvanceReceipt,
  useMarkChallanDelivered,
  useReviseQuotation,
  useTransitionDocument,
  type ConversionSelection,
} from "@/features/documents/api/workflow-api";
import { WorkflowStatusBadge } from "@/features/documents/components/WorkflowStatusBadge";
import { IssueConfirmDialog } from "@/features/documents/components/IssueConfirmDialog";
import { DocumentLineage } from "@/features/documents/components/DocumentLineage";
import {
  ConversionDialog,
  formatQuantityThousandths,
  remainingQuantityString,
  sumConvertedQuantities,
  type ConversionTarget,
} from "@/features/documents/components/ConversionDialog";
import { GstPortalExport } from "@/features/sales/components/GstPortalExport";
import { EinvoiceRegistrationPanel } from "@/features/sales/components/EinvoiceRegistrationPanel";
import { InvoicePrintPreviewDialog } from "@/features/sales/components/InvoicePrintPreviewDialog";
import { Share2 } from "lucide-react";
import { ShareDocumentDialog } from "@/features/sharing/components/ShareDocumentDialog";
import { usePartyDetail } from "@/features/parties/api/parties-api";
import { useBusinessSettings } from "@/features/setup/api/setup-api";
import {
  documentShareMessage,
  type ReminderLanguage,
} from "@/features/reminders/reminder-templates";
import { RecordReceiptDialog } from "@/features/payments/components/RecordReceiptDialog";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function nowLocalDateTimeInput(): string {
  const d = new Date();
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const COMMERCIAL_DOC_TYPES = new Set([
  "quotation",
  "proforma_invoice",
  "delivery_challan",
]);

/** Source types that can convert selected lines/quantities. */
const PARTIAL_CONVERSION_DOC_TYPES = new Set([
  "quotation",
  "proforma_invoice",
  "delivery_challan",
]);

const TERMINAL_WORKFLOW_STATUSES = new Set([
  "paid",
  "converted",
  "rejected",
  "expired",
  "cancelled",
  "billed",
  "superseded",
]);

const TRANSITION_ACTION_KEYS: Record<string, string> = {
  sent: "send",
  accepted: "accept",
  rejected: "reject",
  paid: "markPaid",
  delivered: "markDelivered",
  returned: "returnDocument",
  approved: "approve",
  closed: "close",
};

const CONFIRM_TRANSITION_STATUSES = new Set([
  "paid",
  "delivered",
  "returned",
  "closed",
]);

const CONVERSION_TARGETS: Record<
  string,
  ReadonlyArray<{ docType: string; labelKey: string }>
> = {
  quotation: [
    { docType: "proforma_invoice", labelKey: "documentTypes.PROFORMA" },
    { docType: "sales_invoice", labelKey: "documentTypes.SALES_TAX_INVOICE" },
    {
      docType: "construction_invoice",
      labelKey: "documentTypes.CONSTRUCTION_INVOICE",
    },
  ],
  proforma_invoice: [
    { docType: "sales_invoice", labelKey: "documentTypes.SALES_TAX_INVOICE" },
  ],
  delivery_challan: [
    { docType: "sales_invoice", labelKey: "documentTypes.SALES_TAX_INVOICE" },
  ],
};

function transitionConsequence(status: string): string {
  switch (status) {
    case "paid":
      return "This marks the document as paid. It does not create or change any ledger entry.";
    case "delivered":
      return "This records that the goods reached the receiver. Confirm the goods were delivered before continuing.";
    case "returned":
      return "This marks the goods as returned. Stock and ledger postings are not changed by this status.";
    case "closed":
      return "This closes the document. No further commercial transitions will be available.";
    default:
      return "This changes the commercial status of the document.";
  }
}

export function SalesInvoiceDetailPage() {
  const { invoiceId } = useParams();
  const navigate = useNavigate();
  const { t } = useTranslation();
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
  const convertMutation = useConvertDocument(scope);
  const transitionMutation = useTransitionDocument(scope);
  const reviseMutation = useReviseQuotation(scope);
  const deliverMutation = useMarkChallanDelivered(scope);
  const linkAdvanceMutation = useLinkAdvanceReceipt(scope);

  const [cancelOpen, setCancelOpen] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const partyQuery = usePartyDetail(scope, detailQuery.data?.party_id);
  const businessQuery = useBusinessSettings(scope);
  const [issueConfirmManual, setIssueConfirmManual] = useState(false);
  const [searchParams, setSearchParams] = useSearchParams();
  const [previewSidebarOpen, setPreviewSidebarOpen] = useState(false);
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [cancelReason, setCancelReason] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [cancelFieldErr, setCancelFieldErr] = useState<string | null>(null);
  const [transitionTarget, setTransitionTarget] = useState<string | null>(null);
  const [deliverOpen, setDeliverOpen] = useState(false);
  const [receiverName, setReceiverName] = useState("");
  const [ackAt, setAckAt] = useState(nowLocalDateTimeInput());
  const [deliverErr, setDeliverErr] = useState<string | null>(null);
  const [advanceOpen, setAdvanceOpen] = useState(false);
  const [conversionTarget, setConversionTarget] = useState<string | null>(null);
  const [constructionProjectId, setConstructionProjectId] = useState("");
  const [constructionWorkOrderId, setConstructionWorkOrderId] = useState("");
  const [constructionBillType, setConstructionBillType] = useState("running");

  const isConstructionConversion = conversionTarget === "construction_invoice";
  // Project and work-order lists are only needed for the construction target,
  // so they stay idle for every other conversion flow.
  const projectsQuery = useQuery({
    queryKey: ["document-workflow", "conversion-projects"],
    queryFn: () => unwrapCommand(commands.listProjects(null)),
    enabled: isConstructionConversion,
  });
  const workOrdersQuery = useQuery({
    queryKey: [
      "document-workflow",
      "conversion-work-orders",
      constructionProjectId,
    ],
    queryFn: () =>
      unwrapCommand(
        commands.listWorkOrders({
          project_id: constructionProjectId || null,
        }),
      ),
    enabled: isConstructionConversion && Boolean(constructionProjectId),
  });

  function resetConstructionSelection() {
    setConstructionProjectId("");
    setConstructionWorkOrderId("");
    setConstructionBillType("running");
  }

  const selection = useLineSelection(
    detailQuery.data?.id,
    detailQuery.data?.lines,
  );
  const [lineDirection, setLineDirection] = useState<SortDirection>("asc");

  const docData = detailQuery.data;
  const linksQuery = useDocumentLinks(
    docData?.doc_type ?? "",
    docData?.id ?? "",
    Boolean(docData),
  );
  const isCommercialDoc = docData
    ? COMMERCIAL_DOC_TYPES.has(docData.doc_type)
    : false;
  const workflowQuery = useDocumentWorkflow(
    docData?.doc_type ?? "",
    docData?.id ?? "",
    Boolean(
      docData &&
        isCommercialDoc &&
        docData.allowed_workflow_transitions.length === 0,
    ),
  );
  const canLinkAdvanceReceipt = Boolean(
    docData?.doc_type === "proforma_invoice" &&
      !docData.has_successor &&
      (docData.workflow_status === "draft" ||
        docData.workflow_status === "sent"),
  );
  const advanceCandidatesQuery = useAdvanceReceiptCandidates(
    scope,
    docData?.party_id ?? "",
    advanceOpen && canLinkAdvanceReceipt,
  );

  if (detailQuery.isPending) {
    return <p role="status">Loading document…</p>;
  }
  if (detailQuery.isError || !detailQuery.data) {
    return (
      <div role="alert" className="diagnostic space-y-3">
        <p>Unable to load sales document.</p>
        <PageActions backTo="/sales" />
      </div>
    );
  }

  const doc = detailQuery.data;
  // P13: the assistant can only request issuing. Its deep link opens this page
  // with ?confirmIssue=1, so the confirmation is derived from the URL rather
  // than set from an effect.
  const issueConfirmOpen =
    issueConfirmManual ||
    (doc.status === "draft" && searchParams.get("confirmIssue") === "1");

  const transitionStatuses = (
    doc.allowed_workflow_transitions.length > 0
      ? doc.allowed_workflow_transitions
      : (workflowQuery.data?.allowed_transitions ?? [])
  ).filter(
    (status) =>
      Boolean(TRANSITION_ACTION_KEYS[status]) &&
      !(doc.doc_type === "delivery_challan" && status === "delivered"),
  );
  const showEditLink =
    doc.status === "draft" ||
    (doc.status === "issued" &&
      COMMERCIAL_DOC_TYPES.has(doc.doc_type) &&
      !TERMINAL_WORKFLOW_STATUSES.has(doc.workflow_status));
  const showRevise =
    doc.doc_type === "quotation" &&
    (doc.status === "draft" || doc.status === "issued") &&
    !doc.has_successor &&
    !TERMINAL_WORKFLOW_STATUSES.has(doc.workflow_status);
  const showMarkDelivered =
    doc.doc_type === "delivery_challan" &&
    ["issued", "partially_billed", "billed"].includes(doc.workflow_status);
  const conversionTargets = CONVERSION_TARGETS[doc.doc_type] ?? [];
  const workflowExpired =
    doc.workflow_expired || Boolean(workflowQuery.data?.expired);
  const receiverAck = doc.commercial;
  const showEinvoicePanel =
    scope !== null &&
    doc.id === invoiceId &&
    doc.business_id === scope.businessId &&
    doc.financial_year_id === scope.financialYearId &&
    (doc.status === "issued" || doc.status === "cancelled") &&
    (doc.doc_type === "sales_invoice" ||
      doc.doc_type === "credit_note" ||
      doc.doc_type === "debit_note") &&
    doc.document_kind === "tax_invoice" &&
    doc.supplier_registration_type === "regular";

  // Already-converted quantities come from the persisted line links, so the
  // dialog offers only what remains and the lineage can show partial progress.
  const convertedTotals = sumConvertedQuantities(
    linksQuery.data ?? [],
    doc.doc_type,
    doc.id,
  );
  const conversionSourceLines = doc.lines.map((line) => ({
    line_no: line.line_no,
    item_name: line.item_name_snapshot,
    unit_code: line.unit_code_snapshot,
    quantity: line.quantity,
    already_converted_quantity: formatQuantityThousandths(
      convertedTotals.get(line.id) ?? 0n,
    ),
    is_optional: line.is_optional,
  }));
  const lineageRemainingLines = doc.lines.map((line) => ({
    line_no: line.line_no,
    item_name: line.item_name_snapshot,
    remaining_quantity: remainingQuantityString(
      line.quantity,
      formatQuantityThousandths(convertedTotals.get(line.id) ?? 0n),
    ),
  }));
  const conversionDialogTargets: ConversionTarget[] = conversionTargets.map(
    (target) => ({
      doc_type: target.docType,
      label: t(target.labelKey),
    }),
  );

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

  async function handleConvert(
    targetDocType: string,
    selection?: ConversionSelection,
  ) {
    if (!financialYearId) return;
    setActionError(null);
    try {
      const converted = await convertMutation.mutateAsync({
        source_doc_type: doc.doc_type,
        source_doc_id: doc.id,
        target_doc_type: targetDocType,
        target_doc_date: todayISO(),
        target_financial_year_id: financialYearId,
        line_numbers: [],
        lock_quoted_prices: doc.commercial?.lock_quoted_prices ?? false,
        ...(selection ? { line_quantities: selection.lines } : {}),
        ...(targetDocType === "construction_invoice"
          ? {
              construction: {
                project_id: constructionProjectId,
                work_order_id: constructionWorkOrderId,
                bill_type: constructionBillType,
              },
            }
          : {}),
      });
      setConversionTarget(null);
      resetConstructionSelection();
      // Refresh the source so its workflow status and remaining quantities
      // reflect the new links before the user comes back.
      await detailQuery.refetch().catch(() => undefined);
      void navigate(`/sales/${converted}/edit`);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError
          ? err.message
          : "Unable to convert this document.",
      );
    }
  }

  function handleStartConversion(targetDocType: string) {
    setActionError(null);
    // A construction invoice always needs a project and work order, so it
    // opens the picker even for a single-line document.
    if (targetDocType === "construction_invoice") {
      setConversionTarget(targetDocType);
      return;
    }
    // Multi-line commercial documents get the partial picker; a single-line
    // document keeps the one-click full conversion with an empty selection.
    if (
      PARTIAL_CONVERSION_DOC_TYPES.has(doc.doc_type) &&
      doc.lines.length > 1
    ) {
      setConversionTarget(targetDocType);
      return;
    }
    void handleConvert(targetDocType);
  }

  async function performTransition(status: string) {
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
          : "Unable to change the document status.",
      );
    }
  }

  function handleTransition(status: string) {
    if (CONFIRM_TRANSITION_STATUSES.has(status)) {
      setTransitionTarget(status);
      return;
    }
    void performTransition(status);
  }

  async function handleRevise() {
    setActionError(null);
    try {
      const revised = await reviseMutation.mutateAsync(doc.id);
      void navigate(`/sales/${revised.id}/edit`);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError
          ? err.message
          : "Unable to revise this quotation.",
      );
    }
  }

  async function handleDeliver() {
    setDeliverErr(null);
    setActionError(null);
    if (!receiverName.trim()) {
      setDeliverErr("Enter the name of the person who received the goods.");
      return;
    }
    const ackTimestamp = ackAt.length === 16 ? `${ackAt}:00` : ackAt;
    try {
      await deliverMutation.mutateAsync({
        id: doc.id,
        receiverName: receiverName.trim(),
        ackAt: ackTimestamp,
      });
      setDeliverOpen(false);
    } catch (err: unknown) {
      setDeliverErr(
        err instanceof IpcError
          ? err.message
          : "Unable to record delivery for this challan.",
      );
    }
  }

  async function handleLinkAdvance(paymentId: string) {
    setActionError(null);
    try {
      await linkAdvanceMutation.mutateAsync({
        proformaId: doc.id,
        paymentId,
      });
      setAdvanceOpen(false);
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError
          ? err.message
          : "Unable to link the advance receipt.",
      );
    }
  }

  async function handleIssueDraft(): Promise<boolean> {
    setActionError(null);
    try {
      await issueMutation.mutateAsync(doc.id);
      return true;
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Unable to issue document.",
      );
      return false;
    }
  }

  function clearIssueConfirmParam() {
    if (searchParams.get("confirmIssue") !== "1") return;
    const next = new URLSearchParams(searchParams);
    next.delete("confirmIssue");
    setSearchParams(next, { replace: true });
  }

  async function confirmIssue() {
    if (await handleIssueDraft()) {
      setIssueConfirmManual(false);
      clearIssueConfirmParam();
    }
  }

  return (
    <section
      ref={pageRef}
      aria-label={doc.doc_number ?? "Draft document"}
      className="sales-detail-reveal min-w-0 space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-3 pb-6 print:hidden">
        <div className="flex min-w-0 flex-1 flex-wrap items-center justify-start gap-2">
          {doc.status === "issued" && (
            <Button
              type="button"
              onClick={() => setCancelOpen(true)}
              variant="destructive"
            >
              <FileXCorner size={20} aria-hidden="true" />
              Discard
            </Button>
          )}
          {showEditLink && (
            <Link
              to={`/sales/${doc.id}/edit`}
              className={buttonVariants({ variant: "outline" })}
            >
              <PencilLine className="me-2" size={20} aria-hidden="true" />
              {doc.status === "draft" ? "Edit draft" : "Edit document"}
            </Link>
          )}
          {doc.status === "draft" && (
            <Button
              type="button"
              disabled={issueMutation.isPending}
              onClick={() => {
                setIssueConfirmManual(true);
              }}
              variant="default"
            >
              <Send size={20} aria-hidden="true" /> Issue now
            </Button>
          )}
          {doc.status === "issued" && (
            <>
              {doc.doc_type === "sales_invoice" && (
                <>
                  <Button
                    type="button"
                    onClick={() => setReceiptOpen(true)}
                    variant="success"
                  >
                    <Receipt size={20} aria-hidden="true" />
                    Record Receipt
                  </Button>
                  <Button
                    type="button"
                    onClick={() =>
                      void navigate(
                        `/sales/new?docType=credit_note&linkedInvoiceId=${doc.id}`,
                      )
                    }
                    variant="info"
                  >
                    <CreditCardPlus size={20} aria-hidden="true" />
                    Credit Note
                  </Button>
                  <Button
                    type="button"
                    onClick={() =>
                      void navigate(
                        `/sales/new?docType=debit_note&linkedInvoiceId=${doc.id}`,
                      )
                    }
                    variant="warning"
                  >
                    <CreditCardMinus size={20} aria-hidden="true" />
                    Debit Note
                  </Button>
                </>
              )}
            </>
          )}
          {transitionStatuses.map((status) => (
            <Button
              key={status}
              type="button"
              variant="outline"
              disabled={transitionMutation.isPending}
              onClick={() => handleTransition(status)}
            >
              <RefreshCw size={18} aria-hidden="true" />
              {t(`documentWorkflow.action.${TRANSITION_ACTION_KEYS[status]}`)}
            </Button>
          ))}
          {showRevise && (
            <Button
              type="button"
              variant="outline"
              disabled={reviseMutation.isPending}
              onClick={() => {
                void handleRevise();
              }}
            >
              <RefreshCw size={18} aria-hidden="true" />
              {t("documentWorkflow.action.revise")}
            </Button>
          )}
          {showMarkDelivered && (
            <Button
              type="button"
              variant="success"
              disabled={deliverMutation.isPending}
              onClick={() => {
                setDeliverErr(null);
                setAckAt(nowLocalDateTimeInput());
                setDeliverOpen(true);
              }}
            >
              <Truck size={18} aria-hidden="true" />
              {t("documentWorkflow.action.markDelivered")}
            </Button>
          )}
          {canLinkAdvanceReceipt && (
            <Button
              type="button"
              variant="outline"
              disabled={linkAdvanceMutation.isPending}
              onClick={() => setAdvanceOpen(true)}
            >
              <Link2 size={18} aria-hidden="true" />
              {t("documentWorkflow.action.linkAdvanceReceipt")}
            </Button>
          )}
          {conversionTargets.length > 0 && (
            <DropdownMenu>
              <DropdownMenuTrigger
                className={buttonVariants({ variant: "default" })}
                aria-label="Convert document"
              >
                <FileUp className="size-4" aria-hidden="true" />
                {t("documentWorkflow.action.convertTo", {
                  target: "",
                }).trim()}
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start">
                {conversionTargets.map((target) => (
                  <DropdownMenuItem
                    key={target.docType}
                    disabled={convertMutation.isPending}
                    onClick={() => {
                      handleStartConversion(target.docType);
                    }}
                  >
                    {t("documentWorkflow.action.convertTo", {
                      target: t(target.labelKey),
                    })}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          )}
          <Button
            type="button"
            onClick={() => setShareOpen(true)}
            variant="outline"
          >
            <Share2 size={16} aria-hidden="true" />
            {t("sharing.share")}
          </Button>
          <Button
            type="button"
            onClick={() => setPreviewOpen(true)}
            variant="outline"
          >
            <Printer size={16} aria-hidden="true" />
            Print
          </Button>
          <Button
            type="button"
            disabled={duplicateMutation.isPending}
            onClick={() => {
              void handleDuplicate();
            }}
            variant="secondary"
          >
            <Layers2 size={20} aria-hidden="true" />
            Duplicate
          </Button>
        </div>
        <BackLink to="/sales" className="ms-auto" />
      </div>

      {actionError && (
        <p
          role="alert"
          className="rounded border border-destructive p-2 text-sm text-destructive"
        >
          {actionError}
        </p>
      )}

      <DocumentLineage
        docType={doc.doc_type}
        docId={doc.id}
        scope={scope}
        remainingLines={lineageRemainingLines}
      />

      <div className="min-w-0 overflow-hidden rounded-xl border border-border bg-card">
        <div className="grid min-w-0 md:grid-cols-[minmax(0,7fr)_minmax(0,13fr)]">
          <div className="min-w-0 p-4 sm:p-5">
            <div className="mb-2 flex flex-wrap items-center gap-3">
              <h1 className="m-0 wrap-break-words">
                {doc.doc_number ?? "Draft Document"}
              </h1>
              <WorkflowStatusBadge
                status={doc.workflow_status}
                fallbackStatus={doc.status}
                expired={workflowExpired}
              />
              <button
                type="button"
                className="rounded cursor-pointer flex border-dashed  border-foreground items-center gap-x-1 py-0!  text-base text-foreground"
                aria-label={`Preview invoice ${doc.doc_number ?? "draft"}`}
                title="Preview invoice"
                onClick={() => setPreviewSidebarOpen(true)}
              >
                <ScanSearch
                  aria-hidden="true"
                  size={25}
                  className="text-red-600 dark:text-red-400"
                />
                <span>Preview</span>
              </button>
            </div>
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
              {doc.created_by_agent && (
                <span
                  className="inline-flex items-center rounded border border-border bg-muted px-2 py-1 text-xs font-medium text-muted-foreground"
                  title={t("documentWorkflow.action.createdByAssistant")}
                >
                  {t("documentWorkflow.action.createdByAssistant")}
                </span>
              )}
              {doc.is_reverse_charge && (
                <span className="rounded border border-warning px-2 py-1">
                  Reverse Charge
                </span>
              )}
            </div>
          </div>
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
                embedded
              />
            )}
        </div>

        {showEinvoicePanel && scope && (
          <div className="border-t border-border p-4 sm:p-5">
            <EinvoiceRegistrationPanel
              invoiceId={doc.id}
              businessId={scope.businessId}
              financialYearId={scope.financialYearId}
              grandTotal={doc.grand_total}
              readOnly={doc.status === "cancelled"}
            />
          </div>
        )}

        {doc.status === "cancelled" && (
          <div
            role="status"
            className="border-t border-destructive/40 p-4 text-sm"
          >
            <strong>Cancelled:</strong> {doc.cancel_reason}
          </div>
        )}

        <div className="grid gap-0 border-t border-border sm:grid-cols-2">
          <div className="min-w-0 border-b border-border p-4 sm:border-e sm:border-b-0 sm:p-5">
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

          <div className="min-w-0 p-4 sm:p-5">
            <h2>Document details</h2>
            <dl>
              <dt>Date</dt>
              <dd>{formatDate(doc.doc_date)}</dd>
              <dt>Due date</dt>
              <dd>{doc.due_date ? formatDate(doc.due_date) : "—"}</dd>
              <dt>Tax regime</dt>
              <dd>{doc.tax_regime.replace(/_/g, " ")}</dd>
              {doc.commercial?.valid_until && (
                <>
                  <dt>Valid until</dt>
                  <dd>{formatDate(doc.commercial.valid_until)}</dd>
                </>
              )}
              {receiverAck?.receiver_name && (
                <>
                  <dt>Received by</dt>
                  <dd>{receiverAck.receiver_name}</dd>
                </>
              )}
              {receiverAck?.receiver_ack_at && (
                <>
                  <dt>Received at</dt>
                  <dd>
                    {formatDate(receiverAck.receiver_ack_at.slice(0, 10))}
                  </dd>
                </>
              )}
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

        <div className="min-w-0 border-t border-border p-4 sm:p-5">
          <div
            tabIndex={0}
            className="table-scroll overflow-x-auto rounded-lg border border-border"
          >
            <table className="w-full text-left text-sm">
              <thead className="border-b bg-muted">
                <tr>
                  <th scope="col" className="w-10 p-2 text-center">
                    <SelectAllLines
                      all={selection.all}
                      mixed={selection.mixed}
                      disabled={doc.lines.length === 0}
                      onChange={selection.setAll}
                    />
                  </th>
                  <SortableTableHeading
                    direction={lineDirection}
                    onSort={() =>
                      setLineDirection(lineDirection === "asc" ? "desc" : "asc")
                    }
                  >
                    #
                  </SortableTableHeading>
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
              <tbody key={doc.id}>
                {[...doc.lines]
                  .sort((a, b) =>
                    lineDirection === "asc"
                      ? a.line_no - b.line_no
                      : b.line_no - a.line_no,
                  )
                  .map((line) => (
                    <tr
                      key={line.id}
                      className="border-b has-checked:bg-primary/5"
                    >
                      <td className="p-2 text-center">
                        <input
                          type="checkbox"
                          checked={selection.has(line.id)}
                          onChange={(event) =>
                            selection.setLine(
                              line.id,
                              event.currentTarget.checked,
                            )
                          }
                          aria-label={`Select line ${line.line_no}: ${line.item_name_snapshot}`}
                          className="size-4 cursor-pointer align-middle accent-primary"
                        />
                      </td>
                      <td className="p-2">{line.line_no}</td>
                      <td className="p-2">
                        {line.item_id ? (
                          <Link
                            to={`/inventory/${encodeURIComponent(line.item_id)}`}
                            className="text-primary underline underline-offset-2"
                          >
                            {line.item_name_snapshot}
                          </Link>
                        ) : (
                          line.item_name_snapshot
                        )}
                      </td>
                      <td className="p-2 font-mono">
                        {line.hsn_sac_snapshot || "—"}
                      </td>
                      <td className="p-2">
                        {formatQuantity(line.quantity)}{" "}
                        {line.unit_code_snapshot}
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
        </div>

        <div
          className={`grid min-w-0 items-start gap-0 border-t border-border ${doc.notes ? "md:grid-cols-[minmax(0,1fr)_minmax(0,28rem)]" : "md:grid-cols-[minmax(0,28rem)] md:justify-end"}`}
        >
          {doc.notes && (
            <div className="min-w-0 border-b border-border p-4 md:border-e md:border-b-0 md:p-5">
              <h2>Notes</h2>
              <p className="m-0 wrap-anywhere whitespace-pre-wrap">
                {doc.notes}
              </p>
            </div>
          )}

          <div
            className={`min-w-0 space-y-1 p-4 text-sm md:p-5 [&>div>span:last-child]:text-end ${doc.notes ? "md:col-start-2" : "md:max-w-md"}`}
          >
            <div className="flex justify-between gap-2">
              <span>Taxable value</span>
              <span>{formatINR(doc.total_taxable)}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span>CGST</span>
              <span>{formatINR(doc.total_cgst)}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span>SGST / UTGST</span>
              <span>{formatINR(doc.total_sgst)}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span>IGST</span>
              <span>{formatINR(doc.total_igst)}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span>Cess</span>
              <span>{formatINR(doc.total_cess)}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span>Round-off</span>
              <span>{formatINR(doc.round_off)}</span>
            </div>
            <div className="flex justify-between gap-2 border-t border-border pt-2 text-base font-semibold">
              <span>Grand Total</span>
              <span>{formatINR(doc.grand_total)}</span>
            </div>
            <div className="pt-1 text-xs font-medium text-muted-foreground">
              {doc.amount_in_words}
            </div>
          </div>
        </div>
      </div>

      <ConversionDialog
        open={conversionTarget !== null}
        onOpenChange={(open) => {
          if (!open) {
            setConversionTarget(null);
            resetConstructionSelection();
          }
        }}
        sourceDocType={doc.doc_type}
        sourceDocNumber={doc.doc_number}
        sourceLines={conversionSourceLines}
        allowedTargets={conversionDialogTargets}
        defaultTargetType={conversionTarget ?? undefined}
        onConfirm={(selection, targetDocType) =>
          handleConvert(targetDocType, selection)
        }
        isPending={convertMutation.isPending}
        error={actionError}
        construction={
          conversionTarget === "construction_invoice"
            ? {
                projects: (projectsQuery.data ?? []).map((project) => ({
                  id: project.id,
                  label: project.name,
                })),
                workOrders: (workOrdersQuery.data ?? []).map((workOrder) => ({
                  id: workOrder.id,
                  label: workOrder.wo_no,
                })),
                projectId: constructionProjectId,
                workOrderId: constructionWorkOrderId,
                billType: constructionBillType,
                onProjectChange: (id) => {
                  setConstructionProjectId(id);
                  setConstructionWorkOrderId("");
                },
                onWorkOrderChange: setConstructionWorkOrderId,
                onBillTypeChange: setConstructionBillType,
              }
            : undefined
        }
      />

      <InvoicePrintPreviewDialog
        open={previewOpen}
        onOpenChange={setPreviewOpen}
        invoice={doc}
        scope={scope}
      />
      <ShareDocumentDialog
        open={shareOpen}
        onOpenChange={setShareOpen}
        scope={scope}
        document={{ kind: "sales_invoice", invoice: doc }}
        partyName={doc.party_name_snapshot}
        partyPhone={partyQuery.data?.phone ?? null}
        partyEmail={partyQuery.data?.email ?? null}
        initialMessage={documentShareMessage({
          documentLabel: t("documentTypes.SALES_TAX_INVOICE"),
          documentNumber: doc.doc_number,
          partyName: doc.party_name_snapshot,
          amount: formatINR(doc.grand_total),
          businessName:
            businessQuery.data?.profile.trade_name?.trim() ||
            businessQuery.data?.profile.legal_name ||
            "Business",
          language: "en" as ReminderLanguage,
        })}
        subject={`Invoice ${doc.doc_number ?? ""}`.trim()}
      />
      <InvoicePrintPreviewDialog
        open={previewSidebarOpen}
        onOpenChange={setPreviewSidebarOpen}
        invoice={doc}
        scope={scope}
        sidebarMode
      />

      <RecordReceiptDialog
        open={receiptOpen}
        onOpenChange={setReceiptOpen}
        scope={scope}
        defaultPartyId={doc.party_id}
        defaultInvoiceId={doc.id}
        defaultAmount={doc.grand_total}
      />

      <Dialog open={cancelOpen} onOpenChange={setCancelOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Cancel issued invoice</DialogTitle>
            <DialogDescription>
              Document number {doc.doc_number} will remain reserved and cannot
              be reused. Provide a cancellation reason.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div>
              <label
                htmlFor="cancel_reason"
                className="block text-sm font-medium"
              >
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
                      TRANSITION_ACTION_KEYS[transitionTarget] ?? ""
                    }`,
                  )
                : "Confirm status change"}
            </DialogTitle>
            <DialogDescription>
              {transitionTarget
                ? transitionConsequence(transitionTarget)
                : "Confirm this status change."}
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
              type="button"
              disabled={transitionMutation.isPending}
              onClick={() => {
                if (transitionTarget) {
                  void performTransition(transitionTarget);
                }
              }}
            >
              {transitionMutation.isPending ? "Saving…" : "Confirm"}
            </Button>
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={deliverOpen} onOpenChange={setDeliverOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>{t("documentWorkflow.action.markDelivered")}</DialogTitle>
            <DialogDescription>
              Record the receiver acknowledgement for{" "}
              {doc.doc_number ?? "this challan"}. The issued document is not
              edited.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div>
              <label
                htmlFor="challan_receiver_name"
                className="block text-sm font-medium"
              >
                {t("documentWorkflow.action.receiverName")} *
              </label>
              <input
                id="challan_receiver_name"
                value={receiverName}
                onChange={(event) => setReceiverName(event.target.value)}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
            </div>
            <div>
              <label
                htmlFor="challan_ack_at"
                className="block text-sm font-medium"
              >
                Received at *
              </label>
              <input
                id="challan_ack_at"
                type="datetime-local"
                value={ackAt}
                onChange={(event) => setAckAt(event.target.value)}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
            </div>
            {deliverErr && (
              <p role="alert" className="text-sm text-destructive">
                {deliverErr}
              </p>
            )}
            <div className="flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                onClick={() => setDeliverOpen(false)}
              >
                Cancel
              </Button>
              <Button
                type="button"
                disabled={deliverMutation.isPending}
                onClick={() => {
                  void handleDeliver();
                }}
              >
                {deliverMutation.isPending ? "Saving…" : "Confirm delivery"}
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={advanceOpen} onOpenChange={setAdvanceOpen}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>
              {t("documentWorkflow.action.linkAdvanceReceipt")}
            </DialogTitle>
            <DialogDescription>
              Select a posted receipt from {doc.party_name_snapshot}. Linking
              it moves the proforma to Paid.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2">
            {advanceCandidatesQuery.isPending ? (
              <p role="status" className="text-sm">
                Loading receipts…
              </p>
            ) : (advanceCandidatesQuery.data?.items ?? []).length === 0 ? (
              <p className="text-sm text-muted-foreground">
                No posted receipts for this party. Record an advance receipt
                first.
              </p>
            ) : (
              <ul className="max-h-80 space-y-2 overflow-y-auto">
                {(advanceCandidatesQuery.data?.items ?? []).map((receipt) => (
                  <li key={receipt.id}>
                    <Button
                      type="button"
                      variant="outline"
                      className="h-auto w-full justify-between gap-3 py-2 text-left"
                      disabled={linkAdvanceMutation.isPending}
                      onClick={() => {
                        void handleLinkAdvance(receipt.id);
                      }}
                    >
                      <span className="font-medium">{receipt.doc_number}</span>
                      <span className="text-xs text-muted-foreground">
                        {formatDate(receipt.payment_date)} · {receipt.mode} ·{" "}
                        {formatINR(receipt.amount)}
                      </span>
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </DialogContent>
      </Dialog>
      <IssueConfirmDialog
        open={issueConfirmOpen}
        onOpenChange={(open) => {
          setIssueConfirmManual(open);
          if (!open) clearIssueConfirmParam();
        }}
        onConfirm={confirmIssue}
        isPending={issueMutation.isPending}
        error={actionError}
      />
    </section>
  );
}
