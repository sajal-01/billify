// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { CornerDownRight } from "lucide-react";
import { type QueryScope } from "@/lib/ipc/query-keys";
import { useDocumentLinks } from "@/features/documents/api/workflow-api";
import { useSalesInvoiceDetail } from "@/features/sales/api/sales-api";
import { usePurchaseBillDetail } from "@/features/purchases/api/purchases-api";
import type { DocumentLinkDto } from "@/types/generated/bindings";
import { parseQuantityThousandths } from "@/features/documents/components/ConversionDialog";

const SALES_DOC_TYPES = new Set([
  "sales_invoice",
  "quotation",
  "proforma_invoice",
  "delivery_challan",
  "credit_note",
  "debit_note",
]);

const PURCHASE_DOC_TYPES = new Set([
  "purchase_order",
  "purchase_bill",
  "purchase_return",
]);

function isKnownDocumentType(docType: string): boolean {
  return SALES_DOC_TYPES.has(docType) || PURCHASE_DOC_TYPES.has(docType);
}

function routeFor(docType: string, id: string): string | null {
  if (SALES_DOC_TYPES.has(docType)) return `/sales/${encodeURIComponent(id)}`;
  if (PURCHASE_DOC_TYPES.has(docType)) {
    return `/purchases/${encodeURIComponent(id)}`;
  }
  return null;
}

function humanType(docType: string): string {
  return docType.replace(/_/g, " ");
}

/**
 * Resolves a document number from the detail command. Only used for the
 * source side of a link, where the link DTO stores just the target number.
 * Hooks are always called; passing an empty id disables the query.
 */
function useResolvedDocumentNumber(
  docType: string,
  id: string,
  scope: QueryScope | null,
): string | null {
  const isSales = SALES_DOC_TYPES.has(docType);
  const isPurchase = PURCHASE_DOC_TYPES.has(docType);
  const salesQuery = useSalesInvoiceDetail(
    isSales ? scope : null,
    isSales ? id : undefined,
  );
  const purchaseQuery = usePurchaseBillDetail(
    isPurchase ? scope : null,
    isPurchase ? id : undefined,
  );
  return salesQuery.data?.doc_number ?? purchaseQuery.data?.doc_number ?? null;
}

type LineageEntryProps = {
  link: DocumentLinkDto;
  currentType: string;
  currentId: string;
  scope: QueryScope | null;
};

function LineageEntry({
  link,
  currentType,
  currentId,
  scope,
}: LineageEntryProps) {
  const { t } = useTranslation();
  const isCurrentSource =
    link.source_doc_id === currentId && link.source_doc_type === currentType;
  const isCurrentTarget =
    link.target_doc_id === currentId && link.target_doc_type === currentType;

  const sourceType = link.source_doc_type;
  const sourceId = link.source_doc_id;
  // A link that does not touch the current document is an ancestor/descendant
  // step in the chain (for example QT -> PI while viewing INV), so its source
  // number is resolved too.
  const needsSourceNumber = !isCurrentSource;
  const resolvedSourceNumber = useResolvedDocumentNumber(
    needsSourceNumber ? sourceType : "",
    needsSourceNumber ? sourceId : "",
    scope,
  );

  // Ancestor/descendant edge: render it as "QT-0012 → PI-0007" so the whole
  // chain is visible, not just the direct source.
  if (!isCurrentSource && !isCurrentTarget) {
    if (!isKnownDocumentType(sourceType)) return null;
    if (!isKnownDocumentType(link.target_doc_type)) return null;
    const sourceNumber = resolvedSourceNumber ?? humanType(sourceType);
    const targetNumber =
      link.target_doc_number ?? humanType(link.target_doc_type);
    const sourceHref = routeFor(sourceType, sourceId);
    const targetHref = routeFor(link.target_doc_type, link.target_doc_id);
    return (
      <li className="min-w-0">
        <span
          className="inline-flex min-h-9 items-center gap-1 rounded-md border border-border bg-muted px-2 py-1 text-xs font-medium text-muted-foreground"
          aria-label={`${sourceNumber} to ${targetNumber}`}
        >
          {sourceHref ? (
            <Link
              to={sourceHref}
              className="text-primary underline underline-offset-2"
            >
              {sourceNumber}
            </Link>
          ) : (
            <span>{sourceNumber}</span>
          )}
          <span aria-hidden="true">→</span>
          {targetHref ? (
            <Link
              to={targetHref}
              className="text-primary underline underline-offset-2"
            >
              {targetNumber}
            </Link>
          ) : (
            <span>{targetNumber}</span>
          )}
        </span>
      </li>
    );
  }

  // Skip non-document links (for example an advance receipt attached to a
  // proforma) and links that do not touch this document.
  if (isCurrentTarget && !isKnownDocumentType(sourceType)) return null;
  if (isCurrentSource && !isKnownDocumentType(link.target_doc_type)) return null;

  const otherType = isCurrentSource ? link.target_doc_type : sourceType;
  const otherId = isCurrentSource ? link.target_doc_id : sourceId;
  const number = isCurrentSource
    ? (link.target_doc_number ?? humanType(otherType))
    : (resolvedSourceNumber ?? humanType(otherType));
  const href = routeFor(otherType, otherId);

  const label = isCurrentSource
    ? `→ ${number}`
    : t("documentWorkflow.action.viewSource", { number });

  const content = (
    <span className="inline-flex items-center gap-1">
      {!isCurrentSource && (
        <CornerDownRight aria-hidden="true" className="size-3.5" />
      )}
      <span>{label}</span>
    </span>
  );

  return (
    <li className="min-w-0">
      {href ? (
        <Link
          to={href}
          className="inline-flex min-h-9 items-center rounded-md border border-border bg-background px-2 py-1 text-xs font-medium text-primary underline underline-offset-2 hover:bg-muted"
          aria-label={
            isCurrentSource
              ? `Converted to ${number}`
              : t("documentWorkflow.action.viewSource", { number })
          }
          title={
            isCurrentSource
              ? `Converted to ${number}`
              : t("documentWorkflow.action.viewSource", { number })
          }
        >
          {content}
        </Link>
      ) : (
        <span className="inline-flex min-h-9 items-center rounded-md border border-border bg-muted px-2 py-1 text-xs font-medium text-muted-foreground">
          {content}
        </span>
      )}
    </li>
  );
}

export type LineageRemainingLine = {
  line_no: number;
  item_name: string;
  remaining_quantity: string;
};

type DocumentLineageProps = {
  docType: string;
  docId: string;
  scope: QueryScope | null;
  className?: string;
  /**
   * Remaining quantity per source line. When present and the document is the
   * source of a link, a "Partially converted" chip and a collapsible
   * remaining-quantity list are shown.
   */
  remainingLines?: LineageRemainingLine[];
};

/**
 * Compact source/target strip. Source links read "From QT-0012"; target links
 * read "→ PI-0007". Only known sales/purchase document routes are linked.
 */
export function DocumentLineage({
  docType,
  docId,
  scope,
  className,
  remainingLines = [],
}: DocumentLineageProps) {
  const { t } = useTranslation();
  const linksQuery = useDocumentLinks(docType, docId);
  const links = Array.isArray(linksQuery.data) ? linksQuery.data : [];

  if (links.length === 0) return null;

  const isSourceOfLink = links.some(
    (link) =>
      link.source_doc_id === docId && link.source_doc_type === docType,
  );
  const linesWithRemaining = remainingLines.filter((line) => {
    const value = parseQuantityThousandths(line.remaining_quantity);
    return value !== null && value > 0n;
  });
  const partiallyConverted = isSourceOfLink && linesWithRemaining.length > 0;

  return (
    <nav aria-label="Document lineage" className={className}>
      <div className="flex flex-wrap items-center gap-2">
        {(links.length > 0 || partiallyConverted) && (
          <ul className="flex flex-wrap items-center gap-2">
            {links.map((link) => (
              <LineageEntry
                key={link.id}
                link={link}
                currentType={docType}
                currentId={docId}
                scope={scope}
              />
            ))}
          </ul>
        )}
        {partiallyConverted && (
          <span className="inline-flex min-h-9 items-center rounded-md border border-warning/40 bg-warning/15 px-2 py-1 text-xs font-medium text-warning-foreground dark:text-warning">
            {t("documentWorkflow.conversion.partiallyConverted")}
          </span>
        )}
      </div>
      {partiallyConverted && (
        <details className="mt-1 text-xs">
          <summary className="cursor-pointer text-muted-foreground">
            {t("documentWorkflow.conversion.remainingQuantity")}
          </summary>
          <ul className="mt-1 space-y-0.5">
            {linesWithRemaining.map((line) => (
              <li key={line.line_no}>
                <span className="font-medium">#{line.line_no}</span>{" "}
                {line.item_name}: {line.remaining_quantity}
              </li>
            ))}
          </ul>
        </details>
      )}
    </nav>
  );
}
