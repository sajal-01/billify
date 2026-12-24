// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import type { DocumentLinkDto } from "@/types/generated/bindings";
import type { ConversionSelection } from "@/features/documents/api/workflow-api";

export type { ConversionSelection } from "@/features/documents/api/workflow-api";

/** A source line offered for conversion. Quantities are decimal strings. */
export type ConversionSourceLine = {
  line_no: number;
  item_name: string;
  unit_code: string;
  quantity: string;
  /** Sum of `converted_qty` already recorded against this line. */
  already_converted_quantity?: string | null;
  /** Quotation optional/alternative lines start unchecked but stay selectable. */
  is_optional?: boolean;
};

export type ConversionTarget = {
  doc_type: string;
  label: string;
};

export type ConstructionConversionOption = {
  id: string;
  label: string;
};

/**
 * Selection state for converting a commercial document into a construction
 * invoice. The parent owns the state; the dialog only renders and reports
 * changes. A project and work order are required before the draft is created.
 */
export type ConstructionConversionProps = {
  projects: ReadonlyArray<ConstructionConversionOption>;
  workOrders: ReadonlyArray<ConstructionConversionOption>;
  projectId: string;
  workOrderId: string;
  billType: string;
  onProjectChange: (id: string) => void;
  onWorkOrderChange: (id: string) => void;
  onBillTypeChange: (value: string) => void;
};

/** Bill types offered for a construction invoice. Values match the backend. */
export const CONSTRUCTION_BILL_TYPES = [
  "running",
  "final",
  "advance",
  "material_supply",
  "variation",
] as const;

type ConversionDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sourceDocType?: string;
  sourceDocNumber?: string | null;
  sourceLines: ConversionSourceLine[];
  allowedTargets: ConversionTarget[];
  defaultTargetType?: string;
  onConfirm: (
    selection: ConversionSelection,
    targetDocType: string,
  ) => void | Promise<void>;
  isPending?: boolean;
  /** Backend error surfaced next to the confirmation button. */
  error?: string | null;
  /** Construction project/work-order picker, only for construction invoices. */
  construction?: ConstructionConversionProps;
};

type RowState = {
  checked: boolean;
  value: string;
};

const QTY_PATTERN = /^(\d+)(?:\.(\d{1,3}))?$/;

/**
 * Parse a decimal quantity string into integer thousandths. Returns `null` for
 * a malformed value. Empty input means zero, matching the Rust parser.
 */
export function parseQuantityThousandths(
  raw: string | null | undefined,
): bigint | null {
  const value = (raw ?? "").trim();
  if (!value) return 0n;
  const match = QTY_PATTERN.exec(value);
  if (!match) return null;
  const whole = BigInt(match[1] ?? "0");
  const fraction = BigInt((match[2] ?? "").padEnd(3, "0") || "0");
  return whole * 1000n + fraction;
}

/** Format integer thousandths back to a decimal quantity string. */
export function formatQuantityThousandths(value: bigint): string {
  const negative = value < 0n;
  const absolute = negative ? -value : value;
  const whole = absolute / 1000n;
  const fraction = absolute % 1000n;
  const body =
    fraction === 0n
      ? whole.toString()
      : `${whole}.${fraction.toString().padStart(3, "0").replace(/0+$/, "")}`;
  return negative ? `-${body}` : body;
}

/**
 * Remaining quantity in thousandths: source quantity minus everything already
 * converted, floored at zero. Never a floating-point subtraction.
 */
export function remainingQuantityThousandths(
  sourceQuantity: string | null | undefined,
  alreadyConvertedQuantity: string | null | undefined,
): bigint {
  const source = parseQuantityThousandths(sourceQuantity);
  const converted = parseQuantityThousandths(alreadyConvertedQuantity);
  if (source === null || converted === null) return 0n;
  const remaining = source - converted;
  return remaining > 0n ? remaining : 0n;
}

/** Remaining quantity as a decimal string for display and API input. */
export function remainingQuantityString(
  sourceQuantity: string | null | undefined,
  alreadyConvertedQuantity: string | null | undefined,
): string {
  return formatQuantityThousandths(
    remainingQuantityThousandths(sourceQuantity, alreadyConvertedQuantity),
  );
}

/**
 * Sum `converted_qty` per `source_line_id` for links whose source is this
 * document. Other links (for example the same line reached through another
 * document) are ignored.
 */
export function sumConvertedQuantities(
  links: ReadonlyArray<DocumentLinkDto>,
  sourceDocType: string,
  sourceDocId: string,
): Map<string, bigint> {
  const totals = new Map<string, bigint>();
  for (const link of links) {
    if (
      link.source_doc_type !== sourceDocType ||
      link.source_doc_id !== sourceDocId
    ) {
      continue;
    }
    for (const line of link.lines) {
      const converted = parseQuantityThousandths(line.converted_qty) ?? 0n;
      totals.set(
        line.source_line_id,
        (totals.get(line.source_line_id) ?? 0n) + converted,
      );
    }
  }
  return totals;
}

function buildDefaultRows(
  sourceLines: ReadonlyArray<ConversionSourceLine>,
): Record<number, RowState> {
  const rows: Record<number, RowState> = {};
  for (const line of sourceLines) {
    const remaining = remainingQuantityThousandths(
      line.quantity,
      line.already_converted_quantity,
    );
    rows[line.line_no] = {
      checked: remaining > 0n && !line.is_optional,
      value: formatQuantityThousandths(remaining),
    };
  }
  return rows;
}

function sourceSignature(sourceLines: ReadonlyArray<ConversionSourceLine>) {
  return sourceLines
    .map(
      (line) =>
        `${line.line_no}:${line.quantity}:${line.already_converted_quantity ?? ""}:${line.is_optional ? 1 : 0}`,
    )
    .join("|");
}

/**
 * Partial-conversion picker shared by sales documents and purchase orders.
 * The dialog never computes money; it only counts lines and compares quantity
 * thousandths against the remaining amount.
 *
 * The body is keyed by the source-line signature so opening the dialog or
 * loading fresh remaining quantities remounts it with clean defaults, without
 * needing a state-syncing effect.
 */
export function ConversionDialog(props: ConversionDialogProps) {
  const signature = sourceSignature(props.sourceLines);
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent className="sm:max-w-2xl">
        <ConversionDialogBody key={signature} {...props} />
      </DialogContent>
    </Dialog>
  );
}

function ConversionDialogBody({
  onOpenChange,
  sourceDocNumber,
  sourceLines,
  allowedTargets,
  defaultTargetType,
  onConfirm,
  isPending = false,
  error = null,
  construction,
}: ConversionDialogProps) {
  const { t } = useTranslation();
  const headingId = useId();
  const [rows, setRows] = useState<Record<number, RowState>>(() =>
    buildDefaultRows(sourceLines),
  );
  const [targetTypeState, setSelectedTargetType] = useState(
    () => defaultTargetType ?? allowedTargets[0]?.doc_type ?? "",
  );
  const [showNothingSelected, setShowNothingSelected] = useState(false);

  const activeTarget =
    allowedTargets.find((target) => target.doc_type === targetTypeState) ??
    allowedTargets.find(
      (target) => target.doc_type === defaultTargetType,
    ) ??
    allowedTargets[0];

  let selectedCount = 0;
  let convertibleCount = 0;
  let totalConverting = 0n;
  const lineErrors = new Map<number, string>();
  const firstSelectableLine = sourceLines.find(
    (line) =>
      remainingQuantityThousandths(
        line.quantity,
        line.already_converted_quantity,
      ) > 0n,
  )?.line_no;

  for (const line of sourceLines) {
    const remaining = remainingQuantityThousandths(
      line.quantity,
      line.already_converted_quantity,
    );
    if (remaining <= 0n) continue;
    convertibleCount += 1;
    const row = rows[line.line_no];
    if (!row?.checked) continue;
    const parsed = parseQuantityThousandths(row.value);
    if (parsed === null || parsed <= 0n) {
      lineErrors.set(line.line_no, "Enter a quantity greater than zero.");
      continue;
    }
    if (parsed > remaining) {
      lineErrors.set(
        line.line_no,
        t("documentWorkflow.conversion.overRemaining", {
          remaining: formatQuantityThousandths(remaining),
        }),
      );
      continue;
    }
    selectedCount += 1;
    totalConverting += parsed;
  }

  const hasLineErrors = lineErrors.size > 0;
  const isConstructionTarget =
    activeTarget?.doc_type === "construction_invoice";
  const constructionReady =
    !isConstructionTarget ||
    Boolean(construction?.projectId && construction?.workOrderId);
  const canConfirm =
    selectedCount > 0 &&
    !hasLineErrors &&
    !isPending &&
    Boolean(activeTarget) &&
    constructionReady;

  function setRow(lineNo: number, patch: Partial<RowState>) {
    setRows((current) => ({
      ...current,
      [lineNo]: {
        checked: current[lineNo]?.checked ?? false,
        value: current[lineNo]?.value ?? "",
        ...patch,
      },
    }));
  }

  function selectAllRemaining() {
    setRows(buildDefaultRows(sourceLines.map((line) => ({ ...line, is_optional: false }))));
    setShowNothingSelected(false);
  }

  function handleConfirm() {
    if (!activeTarget) return;
    if (selectedCount === 0 || hasLineErrors || !constructionReady) {
      setShowNothingSelected(selectedCount === 0);
      return;
    }
    const lines = sourceLines.flatMap((line) => {
      const row = rows[line.line_no];
      if (!row?.checked) return [];
      const parsed = parseQuantityThousandths(row.value);
      if (parsed === null || parsed <= 0n) return [];
      return [{ line_no: line.line_no, quantity: formatQuantityThousandths(parsed) }];
    });
    if (lines.length === 0) {
      setShowNothingSelected(true);
      return;
    }
    setShowNothingSelected(false);
    void onConfirm({ lines }, activeTarget.doc_type);
  }

  return (
    <>
      <DialogHeader>
        <DialogTitle id={headingId}>
          {t("documentWorkflow.conversion.title", {
            target: activeTarget?.label ?? "",
          })}
        </DialogTitle>
        <DialogDescription>
          {sourceDocNumber
            ? `${t("documentWorkflow.conversion.description")} (${sourceDocNumber})`
            : t("documentWorkflow.conversion.description")}
        </DialogDescription>
      </DialogHeader>

        {allowedTargets.length > 1 && (
          <div>
            <label
              htmlFor={`${headingId}-target`}
              className="block text-sm font-medium"
            >
              {t("documentWorkflow.action.convertTo", { target: "" }).trim()}
            </label>
            <select
              id={`${headingId}-target`}
              value={activeTarget?.doc_type ?? ""}
              onChange={(event) => setSelectedTargetType(event.target.value)}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            >
              {allowedTargets.map((target) => (
                <option key={target.doc_type} value={target.doc_type}>
                  {target.label}
                </option>
              ))}
            </select>
          </div>
        )}

        {isConstructionTarget && construction && (
          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label
                htmlFor={`${headingId}-construction-project`}
                className="block text-sm font-medium"
              >
                {t("documentWorkflow.conversion.constructionProject")}{" "}
                <span aria-hidden="true">*</span>
              </label>
              <select
                id={`${headingId}-construction-project`}
                value={construction.projectId}
                required
                aria-required="true"
                onChange={(event) =>
                  construction.onProjectChange(event.target.value)
                }
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                <option value="">
                  {t("documentWorkflow.conversion.constructionSelectProject")}
                </option>
                {construction.projects.map((project) => (
                  <option key={project.id} value={project.id}>
                    {project.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label
                htmlFor={`${headingId}-construction-work-order`}
                className="block text-sm font-medium"
              >
                {t("documentWorkflow.conversion.constructionWorkOrder")}{" "}
                <span aria-hidden="true">*</span>
              </label>
              <select
                id={`${headingId}-construction-work-order`}
                value={construction.workOrderId}
                required
                aria-required="true"
                disabled={!construction.projectId}
                onChange={(event) =>
                  construction.onWorkOrderChange(event.target.value)
                }
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 disabled:opacity-50"
              >
                <option value="">
                  {t(
                    "documentWorkflow.conversion.constructionSelectWorkOrder",
                  )}
                </option>
                {construction.workOrders.map((workOrder) => (
                  <option key={workOrder.id} value={workOrder.id}>
                    {workOrder.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label
                htmlFor={`${headingId}-construction-bill-type`}
                className="block text-sm font-medium"
              >
                {t("documentWorkflow.conversion.constructionBillType")}
              </label>
              <select
                id={`${headingId}-construction-bill-type`}
                value={construction.billType}
                onChange={(event) =>
                  construction.onBillTypeChange(event.target.value)
                }
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              >
                {CONSTRUCTION_BILL_TYPES.map((billType) => (
                  <option key={billType} value={billType}>
                    {t(
                      `documentWorkflow.conversion.constructionBillTypes.${billType}`,
                    )}
                  </option>
                ))}
              </select>
            </div>
          </div>
        )}

        {isConstructionTarget && !constructionReady && (
          <p role="status" className="text-sm text-destructive">
            {t("documentWorkflow.conversion.constructionSelectRequired")}
          </p>
        )}

        <div
          tabIndex={0}
          className="table-scroll max-h-80 overflow-auto rounded-lg border border-border"
        >
          <table className="w-full text-left text-sm">
            <thead className="sticky top-0 border-b bg-muted">
              <tr>
                <th scope="col" className="w-10 p-2 text-center">
                  <span className="sr-only">Select</span>
                </th>
                <th scope="col" className="p-2">
                  #
                </th>
                <th scope="col" className="p-2">
                  Item
                </th>
                <th scope="col" className="p-2">
                  Qty
                </th>
                <th scope="col" className="p-2">
                  {t("documentWorkflow.conversion.alreadyConverted")}
                </th>
                <th scope="col" className="p-2">
                  {t("documentWorkflow.conversion.remaining")}
                </th>
                <th scope="col" className="p-2">
                  {t("documentWorkflow.conversion.quantity")}
                </th>
              </tr>
            </thead>
            <tbody>
              {sourceLines.map((line) => {
                const remaining = remainingQuantityThousandths(
                  line.quantity,
                  line.already_converted_quantity,
                );
                const fullyConverted = remaining <= 0n;
                const row = rows[line.line_no] ?? {
                  checked: false,
                  value: "0",
                };
                const lineError = lineErrors.get(line.line_no);
                const errorId = `${headingId}-line-${line.line_no}-error`;
                return (
                  <tr
                    key={line.line_no}
                    className="border-b align-middle last:border-b-0"
                  >
                    <td className="p-2 text-center">
                      <input
                        type="checkbox"
                        checked={row.checked}
                        disabled={fullyConverted}
                        autoFocus={line.line_no === firstSelectableLine}
                        onChange={(event) =>
                          setRow(line.line_no, {
                            checked: event.currentTarget.checked,
                          })
                        }
                        aria-label={`Select line ${line.line_no}: ${line.item_name}`}
                        className="size-4 cursor-pointer align-middle accent-primary disabled:cursor-not-allowed"
                      />
                    </td>
                    <td className="p-2">{line.line_no}</td>
                    <td className="p-2">
                      <span className="flex flex-wrap items-center gap-1">
                        {line.item_name}
                        {line.is_optional && (
                          <span className="rounded border border-border bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                            {t("documentWorkflow.action.optionalLine")}
                          </span>
                        )}
                      </span>
                    </td>
                    <td className="p-2 whitespace-nowrap">
                      {formatQuantityThousandths(
                        parseQuantityThousandths(line.quantity) ?? 0n,
                      )}{" "}
                      {line.unit_code}
                    </td>
                    <td className="p-2 whitespace-nowrap">
                      {formatQuantityThousandths(
                        parseQuantityThousandths(
                          line.already_converted_quantity,
                        ) ?? 0n,
                      )}
                    </td>
                    <td className="p-2 whitespace-nowrap">
                      {fullyConverted ? (
                        <span className="text-muted-foreground">
                          {t("documentWorkflow.conversion.fullyConverted")}
                        </span>
                      ) : (
                        formatQuantityThousandths(remaining)
                      )}
                    </td>
                    <td className="p-2">
                      <input
                        type="text"
                        inputMode="decimal"
                        value={row.value}
                        disabled={fullyConverted || !row.checked}
                        aria-label={`${t("documentWorkflow.conversion.quantity")} ${line.line_no}`}
                        aria-invalid={Boolean(lineError)}
                        aria-describedby={lineError ? errorId : undefined}
                        onChange={(event) =>
                          setRow(line.line_no, { value: event.target.value })
                        }
                        className="min-h-9 w-24 rounded-md border border-input bg-background px-2 py-1 font-mono disabled:opacity-50"
                      />
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>

        <p aria-live="polite" className="text-sm text-muted-foreground">
          {`Converting ${selectedCount} of ${convertibleCount} lines`}
          {selectedCount > 0
            ? ` · ${formatQuantityThousandths(totalConverting)}`
            : ""}
        </p>

        {showNothingSelected && selectedCount === 0 && (
          <p role="alert" className="text-sm text-destructive">
            {t("documentWorkflow.conversion.nothingSelected")}
          </p>
        )}

        {hasLineErrors && (
          <ul role="alert" className="space-y-1 text-sm text-destructive">
            {[...lineErrors.entries()].map(([lineNo, message]) => (
              <li key={lineNo}>{message}</li>
            ))}
          </ul>
        )}

        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}

        <DialogFooter className="gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={convertibleCount === 0 || isPending}
            onClick={selectAllRemaining}
          >
            {t("documentWorkflow.conversion.selectAll")}
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={isPending}
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            aria-busy={isPending}
            type="button"
            disabled={!canConfirm}
            aria-disabled={!canConfirm}
            onClick={handleConfirm}
          >
            {isPending
              ? "Creating…"
              : t("documentWorkflow.conversion.confirm")}
          </Button>
        </DialogFooter>
    </>
  );
}
