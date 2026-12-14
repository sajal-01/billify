// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  type Control,
  type FieldErrors,
  type UseFormRegister,
  useWatch,
} from "react-hook-form";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { challanPurposes as challanPurposeConfig } from "@/features/documents/doc-type-config";
import {
  challanPurposeValues,
  consigneeTypes,
  deliveryBases,
  gstBases,
  proformaPurposes,
  type SalesInvoiceFormValues,
} from "@/features/sales/schemas/sales-schema";
import { formatINR } from "@/lib/format";

const proformaPurposeLabels: Record<
  (typeof proformaPurposes)[number],
  string
> = {
  advance_request: "Advance request",
  full_prepayment: "Full prepayment",
  export_customs: "Export / customs",
  internal_approval: "Internal approval",
  credit_support: "Credit or loan support",
};

const deliveryBasisLabels: Record<(typeof deliveryBases)[number], string> = {
  ex_works: "Ex-works",
  for_destination: "FOR destination",
  freight_extra: "Freight extra",
  other: "Other",
};

const gstBasisLabels: Record<(typeof gstBases)[number], string> = {
  extra: "GST extra",
  inclusive: "GST inclusive",
};

const challanPurposeLabels: Record<
  (typeof challanPurposeValues)[number],
  string
> = {
  supply_invoice_to_follow: "Supply — invoice to follow",
  job_work_out: "Job work — goods sent out",
  job_work_in: "Job work — goods received back",
  stock_transfer: "Stock transfer between locations",
  on_approval: "On approval / consignment / sample",
  sales_return: "Sales return",
  other: "Exhibition / own use / other",
};

const consigneeTypeLabels: Record<(typeof consigneeTypes)[number], string> = {
  party: "Party / customer",
  warehouse: "Warehouse",
  job_worker: "Job worker",
};

export interface CommercialDetailsPanelProps {
  control: Control<SalesInvoiceFormValues>;
  register: UseFormRegister<SalesInvoiceFormValues>;
  errors: FieldErrors<SalesInvoiceFormValues>;
  docType: SalesInvoiceFormValues["doc_type"];
  workflowStatus: string;
  revision: number;
  hasSuccessor: boolean;
  /** Consignment value is rendered from Rust preview totals; never computed here. */
  consignmentValue: string;
}

function ErrorText({ message }: { message?: string }) {
  if (!message) return null;
  return (
    <p role="alert" className="mt-1 text-sm text-destructive">
      {message}
    </p>
  );
}

function TextField({
  id,
  label,
  registerProps,
  error,
  className,
  textarea,
  inputMode,
  type = "text",
}: {
  id: string;
  label: string;
  registerProps: ReturnType<UseFormRegister<SalesInvoiceFormValues>>;
  error?: string;
  className?: string;
  textarea?: boolean;
  inputMode?: "text" | "decimal" | "numeric";
  type?: "text" | "number";
}) {
  const inputClass =
    "mt-1 w-full rounded-md border border-input bg-background px-3 py-2";
  return (
    <div className={className}>
      <label htmlFor={id} className="block text-sm font-medium">
        {label}
      </label>
      {textarea ? (
        <textarea
          id={id}
          rows={2}
          className={inputClass}
          aria-invalid={error ? true : undefined}
          {...registerProps}
        />
      ) : (
        <input
          id={id}
          type={type}
          inputMode={inputMode}
          className={`${inputClass} min-h-11`}
          aria-invalid={error ? true : undefined}
          {...registerProps}
        />
      )}
      <ErrorText message={error} />
    </div>
  );
}

export function CommercialDetailsPanel({
  control,
  register,
  errors,
  docType,
  workflowStatus,
  revision,
  hasSuccessor,
  consignmentValue,
}: CommercialDetailsPanelProps) {
  const challanPurpose = useWatch({ control, name: "challan_purpose" });

  const readOnlyNote = hasSuccessor ? (
    <p
      role="status"
      className="m-0 rounded border border-amber-300 bg-amber-50 px-3 py-2 text-sm text-amber-900"
    >
      This document has been converted. Its commercial terms are read-only, so
      the converted document keeps the original quoted terms.
    </p>
  ) : null;

  if (
    docType !== "proforma_invoice" &&
    docType !== "quotation" &&
    docType !== "delivery_challan"
  ) {
    return null;
  }

  const showStatus = docType === "proforma_invoice" || docType === "quotation";

  if (docType === "proforma_invoice") {
    return (
      <section
        aria-label="Proforma commercial details"
        className="space-y-3"
        data-testid="commercial-details-panel"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="m-0">Proforma details</h2>
          {showStatus && (
            <div className="flex items-center gap-2 text-xs">
              <span className="rounded-full border border-border bg-muted px-2 py-1 font-medium">
                Status: {workflowStatus.replace(/_/g, " ")}
              </span>
              <span className="rounded-full border border-border bg-muted px-2 py-1 font-medium">
                Revision {revision}
              </span>
            </div>
          )}
        </div>
        {readOnlyNote}
        <fieldset
          disabled={hasSuccessor}
          className="diagnostic grid gap-4 rounded-md border border-border p-4 sm:grid-cols-2 lg:grid-cols-4"
        >
          <legend className="px-1 text-sm font-semibold">
            Validity and purpose
          </legend>
          <div>
            <label htmlFor="valid_until" className="block text-sm font-medium">
              Valid until *
            </label>
            <FormDatePickerInput
              id="valid_until"
              className="mt-1 w-full"
              control={control}
              name="valid_until"
              disabled={hasSuccessor}
            />
            <ErrorText message={errors.valid_until?.message} />
          </div>
          <div>
            <label htmlFor="purpose" className="block text-sm font-medium">
              Purpose *
            </label>
            <select
              id="purpose"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              aria-invalid={errors.purpose ? true : undefined}
              {...register("purpose")}
            >
              <option value="">Select purpose…</option>
              {proformaPurposes.map((purpose) => (
                <option key={purpose} value={purpose}>
                  {proformaPurposeLabels[purpose]}
                </option>
              ))}
            </select>
            <ErrorText message={errors.purpose?.message} />
          </div>
          <TextField
            id="reference_quotation_id"
            label="Reference quotation / PO"
            registerProps={register("reference_quotation_id")}
            error={errors.reference_quotation_id?.message}
          />
          <TextField
            id="reference_text"
            label="Reference text"
            registerProps={register("reference_text")}
            error={errors.reference_text?.message}
          />

          <p className="col-span-full px-1 pt-2 text-sm font-semibold">
            Advance and payment
          </p>
          <TextField
            id="advance_requested"
            label="Advance requested (₹)"
            inputMode="decimal"
            registerProps={register("advance_requested")}
            error={errors.advance_requested?.message}
          />
          <TextField
            id="advance_requested_percent"
            label="Advance requested (%)"
            inputMode="decimal"
            registerProps={register("advance_requested_percent")}
            error={errors.advance_requested_percent?.message}
          />
          <div>
            <label
              htmlFor="advance_due_date"
              className="block text-sm font-medium"
            >
              Advance due date
            </label>
            <FormDatePickerInput
              id="advance_due_date"
              className="mt-1 w-full"
              control={control}
              name="advance_due_date"
              disabled={hasSuccessor}
            />
            <ErrorText message={errors.advance_due_date?.message} />
          </div>
          <TextField
            id="early_pay_discount_percent"
            label="Early-pay discount (%)"
            inputMode="decimal"
            registerProps={register("early_pay_discount_percent")}
            error={errors.early_pay_discount_percent?.message}
          />
          <TextField
            id="early_pay_within_days"
            label="Early-pay within (days)"
            inputMode="numeric"
            registerProps={register("early_pay_within_days")}
            error={errors.early_pay_within_days?.message}
          />
          <p className="m-0 self-end text-xs text-muted-foreground sm:col-span-2 lg:col-span-3">
            Payment instructions print from the business bank details. The UPI
            QR carries the advance requested, or the document total when no
            advance is set. Early-pay figures are display-only and never posted.
          </p>
        </fieldset>
      </section>
    );
  }

  if (docType === "quotation") {
    return (
      <section
        aria-label="Quotation commercial details"
        className="space-y-3"
        data-testid="commercial-details-panel"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="m-0">Quotation details</h2>
          {showStatus && (
            <div className="flex items-center gap-2 text-xs">
              <span className="rounded-full border border-border bg-muted px-2 py-1 font-medium">
                Status: {workflowStatus.replace(/_/g, " ")}
              </span>
              <span className="rounded-full border border-border bg-muted px-2 py-1 font-medium">
                Revision {revision}
              </span>
            </div>
          )}
        </div>
        {readOnlyNote}
        <fieldset
          disabled={hasSuccessor}
          className="diagnostic grid gap-4 rounded-md border border-border p-4 sm:grid-cols-2 lg:grid-cols-4"
        >
          <legend className="px-1 text-sm font-semibold">
            Validity and enquiry
          </legend>
          <div>
            <label htmlFor="valid_until" className="block text-sm font-medium">
              Valid until *
            </label>
            <FormDatePickerInput
              id="valid_until"
              className="mt-1 w-full"
              control={control}
              name="valid_until"
              disabled={hasSuccessor}
            />
            <ErrorText message={errors.valid_until?.message} />
          </div>
          <TextField
            id="enquiry_ref"
            label="Enquiry reference"
            registerProps={register("enquiry_ref")}
            error={errors.enquiry_ref?.message}
          />
          <div>
            <label htmlFor="enquiry_date" className="block text-sm font-medium">
              Enquiry date
            </label>
            <FormDatePickerInput
              id="enquiry_date"
              className="mt-1 w-full"
              control={control}
              name="enquiry_date"
              disabled={hasSuccessor}
            />
            <ErrorText message={errors.enquiry_date?.message} />
          </div>
          <TextField
            id="kind_attention"
            label="Kind attention"
            registerProps={register("kind_attention")}
            error={errors.kind_attention?.message}
          />
          <TextField
            id="subject"
            label="Subject"
            registerProps={register("subject")}
            error={errors.subject?.message}
          />
          <TextField
            id="project_name"
            label="Project / site"
            registerProps={register("project_name")}
            error={errors.project_name?.message}
          />

          <p className="col-span-full px-1 pt-2 text-sm font-semibold">
            Commercial terms
          </p>
          <TextField
            id="delivery_time"
            label="Delivery time"
            registerProps={register("delivery_time")}
            error={errors.delivery_time?.message}
          />
          <div>
            <label
              htmlFor="delivery_basis"
              className="block text-sm font-medium"
            >
              Delivery basis
            </label>
            <select
              id="delivery_basis"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              aria-invalid={errors.delivery_basis ? true : undefined}
              {...register("delivery_basis")}
            >
              <option value="">Not specified</option>
              {deliveryBases.map((basis) => (
                <option key={basis} value={basis}>
                  {deliveryBasisLabels[basis]}
                </option>
              ))}
            </select>
            <ErrorText message={errors.delivery_basis?.message} />
          </div>
          <TextField
            id="payment_terms_text"
            label="Payment terms"
            registerProps={register("payment_terms_text")}
            error={errors.payment_terms_text?.message}
          />
          <div>
            <label htmlFor="gst_basis" className="block text-sm font-medium">
              GST basis
            </label>
            <select
              id="gst_basis"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              aria-invalid={errors.gst_basis ? true : undefined}
              {...register("gst_basis")}
            >
              <option value="">Not specified</option>
              {gstBases.map((basis) => (
                <option key={basis} value={basis}>
                  {gstBasisLabels[basis]}
                </option>
              ))}
            </select>
            <ErrorText message={errors.gst_basis?.message} />
          </div>
          <TextField
            id="warranty_text"
            label="Warranty"
            textarea
            className="sm:col-span-2"
            registerProps={register("warranty_text")}
            error={errors.warranty_text?.message}
          />
          <TextField
            id="inclusions_text"
            label="Inclusions"
            textarea
            registerProps={register("inclusions_text")}
            error={errors.inclusions_text?.message}
          />
          <TextField
            id="exclusions_text"
            label="Exclusions"
            textarea
            registerProps={register("exclusions_text")}
            error={errors.exclusions_text?.message}
          />
          <label className="flex min-h-11 items-center gap-2 self-end text-sm sm:col-span-2">
            <input type="checkbox" {...register("lock_quoted_prices")} />
            Lock quoted prices when this quotation is converted
          </label>
        </fieldset>
      </section>
    );
  }

  // Delivery challan
  const purpose = challanPurpose ?? "";
  const purposeConfig = purpose
    ? challanPurposeConfig[purpose as keyof typeof challanPurposeConfig]
    : undefined;
  const returnable = purposeConfig?.returnable === true;

  return (
    <section
      aria-label="Delivery challan commercial details"
      className="space-y-3"
      data-testid="commercial-details-panel"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="m-0">Dispatch details</h2>
        <span className="text-xs text-muted-foreground">
          Purpose decides which fields are required and how stock moves.
        </span>
      </div>
      {readOnlyNote}
      <fieldset
        disabled={hasSuccessor}
        className="diagnostic grid gap-4 rounded-md border border-border p-4 sm:grid-cols-2 lg:grid-cols-4"
      >
        <div className="sm:col-span-2">
          <label htmlFor="challan_purpose" className="block text-sm font-medium">
            Purpose *
          </label>
          <select
            id="challan_purpose"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            aria-invalid={errors.challan_purpose ? true : undefined}
            {...register("challan_purpose")}
          >
            <option value="">Select purpose…</option>
            {challanPurposeValues.map((value) => (
              <option key={value} value={value}>
                {challanPurposeLabels[value]}
              </option>
            ))}
          </select>
          <ErrorText message={errors.challan_purpose?.message} />
        </div>
        <div>
          <label htmlFor="consignee_type" className="block text-sm font-medium">
            Consignee type
          </label>
          <select
            id="consignee_type"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            aria-invalid={errors.consignee_type ? true : undefined}
            {...register("consignee_type")}
          >
            <option value="">Not specified</option>
            {consigneeTypes.map((value) => (
              <option key={value} value={value}>
                {consigneeTypeLabels[value]}
              </option>
            ))}
          </select>
          <ErrorText message={errors.consignee_type?.message} />
        </div>

        <TextField
          id="reference_doc"
          label="Reference document"
          registerProps={register("reference_doc")}
          error={errors.reference_doc?.message}
        />
        <TextField
          id="ship_from_address"
          label={purpose === "stock_transfer" ? "Ship from *" : "Ship from"}
          textarea
          className="sm:col-span-2"
          registerProps={register("ship_from_address")}
          error={errors.ship_from_address?.message}
        />
        <TextField
          id="ship_to_address"
          label={purpose === "stock_transfer" ? "Ship to *" : "Ship to"}
          textarea
          className="sm:col-span-2"
          registerProps={register("ship_to_address")}
          error={errors.ship_to_address?.message}
        />

        {returnable && (
          <div>
            <label
              htmlFor="expected_return_date"
              className="block text-sm font-medium"
            >
              Expected return date *
            </label>
            <FormDatePickerInput
              id="expected_return_date"
              className="mt-1 w-full"
              control={control}
              name="expected_return_date"
              disabled={hasSuccessor}
            />
            <ErrorText message={errors.expected_return_date?.message} />
          </div>
        )}

        <TextField
          id="packages"
          label="Packages"
          inputMode="numeric"
          registerProps={register("packages")}
          error={errors.packages?.message}
        />
        <TextField
          id="gross_weight"
          label="Gross weight"
          inputMode="decimal"
          registerProps={register("gross_weight")}
          error={errors.gross_weight?.message}
        />
        <TextField
          id="net_weight"
          label="Net weight"
          inputMode="decimal"
          registerProps={register("net_weight")}
          error={errors.net_weight?.message}
        />
        {(!purposeConfig || purposeConfig.valueRequired !== false) && (
          <div>
            <span className="block text-sm font-medium">Consignment value</span>
            <p
              className="mt-1 min-h-11 rounded-md border border-border bg-muted px-3 py-2 text-sm"
              aria-live="polite"
            >
              {formatINR(consignmentValue || "0.00")}
            </p>
            <p className="mt-1 text-xs text-muted-foreground">
              Calculated from line totals by billing-core.
            </p>
          </div>
        )}
      </fieldset>
    </section>
  );
}

export interface SalesLineExtrasProps {
  control: Control<SalesInvoiceFormValues>;
  register: UseFormRegister<SalesInvoiceFormValues>;
  index: number;
  docType: SalesInvoiceFormValues["doc_type"];
  disabled?: boolean;
  lineErrors?: {
    packages?: { message?: string };
    gross_weight?: { message?: string };
    net_weight?: { message?: string };
  };
}

/**
 * Per-line extras. This row-level component registers only its own line, so
 * the parent form never needs to watch the whole document for it.
 */
export function SalesLineExtras({
  control,
  register,
  index,
  docType,
  disabled,
  lineErrors,
}: SalesLineExtrasProps) {
  if (docType !== "quotation" && docType !== "delivery_challan") return null;

  return (
    <div className="mt-2 space-y-2 border-t border-border pt-2">
      {docType === "quotation" && (
        <label className="flex min-h-11 items-center gap-2 text-sm">
          <input
            type="checkbox"
            disabled={disabled}
            {...register(`lines.${index}.is_optional`)}
          />
          Optional / alternative line — printed but excluded from totals and
          conversion
        </label>
      )}

      {docType === "delivery_challan" && (
        <details className="rounded-md border border-border p-2">
          <summary className="cursor-pointer text-xs font-medium">
            Dispatch extras
          </summary>
          <div className="mt-2 grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
            <div>
              <label
                htmlFor={`line_packages_${index}`}
                className="block text-xs font-medium"
              >
                Packages
              </label>
              <input
                id={`line_packages_${index}`}
                type="text"
                inputMode="numeric"
                disabled={disabled}
                aria-invalid={lineErrors?.packages ? true : undefined}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                {...register(`lines.${index}.packages`)}
              />
              {lineErrors?.packages && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {lineErrors.packages.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor={`line_gross_weight_${index}`}
                className="block text-xs font-medium"
              >
                Gross weight
              </label>
              <input
                id={`line_gross_weight_${index}`}
                type="text"
                inputMode="decimal"
                disabled={disabled}
                aria-invalid={lineErrors?.gross_weight ? true : undefined}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                {...register(`lines.${index}.gross_weight`)}
              />
              {lineErrors?.gross_weight && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {lineErrors.gross_weight.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor={`line_net_weight_${index}`}
                className="block text-xs font-medium"
              >
                Net weight
              </label>
              <input
                id={`line_net_weight_${index}`}
                type="text"
                inputMode="decimal"
                disabled={disabled}
                aria-invalid={lineErrors?.net_weight ? true : undefined}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                {...register(`lines.${index}.net_weight`)}
              />
              {lineErrors?.net_weight && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {lineErrors.net_weight.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor={`line_batch_${index}`}
                className="block text-xs font-medium"
              >
                Batch no.
              </label>
              <input
                id={`line_batch_${index}`}
                type="text"
                disabled={disabled}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                {...register(`lines.${index}.batch_no`)}
              />
            </div>
            <div>
              <label
                htmlFor={`line_serial_${index}`}
                className="block text-xs font-medium"
              >
                Serial no.
              </label>
              <input
                id={`line_serial_${index}`}
                type="text"
                disabled={disabled}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                {...register(`lines.${index}.serial_no`)}
              />
            </div>
            <div>
              <label
                htmlFor={`line_expiry_${index}`}
                className="block text-xs font-medium"
              >
                Expiry date
              </label>
              <FormDatePickerInput
                id={`line_expiry_${index}`}
                className="mt-1 w-full"
                control={control}
                name={`lines.${index}.expiry_date`}
                disabled={disabled}
              />
            </div>
            <div className="sm:col-span-2">
              <label
                htmlFor={`line_condition_${index}`}
                className="block text-xs font-medium"
              >
                Condition note
              </label>
              <input
                id={`line_condition_${index}`}
                type="text"
                disabled={disabled}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                {...register(`lines.${index}.condition_note`)}
              />
            </div>
          </div>
        </details>
      )}
    </div>
  );
}
