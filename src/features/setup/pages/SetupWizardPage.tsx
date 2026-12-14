// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { useNavigate } from "react-router";
import { PhoneInput } from "@/components";
import { IpcError } from "@/lib/ipc";
import { useCompleteSetup, useStates } from "@/features/setup/api/setup-api";
import {
  setupWizardSchema,
  type SetupWizardValues,
} from "@/features/setup/schemas/setup-schema";

const STEPS = [
  "Business",
  "Tax registration",
  "Address & bank",
  "Financial year & numbering",
  "Review",
] as const;

const STEP_FIELDS: readonly (readonly (keyof SetupWizardValues)[])[] = [
  ["legal_name", "trade_name", "phone", "email"],
  ["registration_type", "state_code", "gstin", "pan"],
  [
    "address_line1",
    "address_line2",
    "city",
    "pincode",
    "bank_name",
    "bank_account_no",
    "bank_ifsc",
    "bank_branch",
    "bank_upi_id",
    "invoice_terms",
    "invoice_footer",
  ],
  [
    "fy_label",
    "fy_start_date",
    "fy_end_date",
    "sales_invoice_prefix",
    "credit_note_prefix",
    "debit_note_prefix",
    "quotation_prefix",
    "purchase_invoice_prefix",
    "receipt_prefix",
    "payment_prefix",
  ],
  [],
];

function optNull(v: string | undefined): string | null {
  const t = (v ?? "").trim();
  return t.length > 0 ? t : null;
}

export function SetupWizardPage() {
  const navigate = useNavigate();
  const [step, setStep] = useState(0);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const statesQuery = useStates();
  const completeSetup = useCompleteSetup();

  const {
    register,
    handleSubmit,
    trigger,
    control,
    setValue,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<SetupWizardValues>({
    resolver: zodResolver(setupWizardSchema),
    defaultValues: {
      legal_name: "",
      trade_name: "",
      registration_type: "regular",
      gstin: "",
      pan: "",
      address_line1: "",
      address_line2: "",
      city: "",
      state_code: "27",
      pincode: "",
      phone: "",
      email: "",
      bank_name: "",
      bank_account_no: "",
      bank_ifsc: "",
      bank_branch: "",
      bank_upi_id: "",
      invoice_terms: "",
      invoice_footer: "",
      einvoice_applicable: false,
      turnover_10cr_or_more: false,
      hsn_min_digits: 4,
      fy_label: "2026-27",
      fy_start_date: "2026-04-01",
      fy_end_date: "2027-03-31",
      sales_invoice_prefix: "INV",
      credit_note_prefix: "CN",
      debit_note_prefix: "DN",
      quotation_prefix: "QT",
      purchase_invoice_prefix: "PINV",
      receipt_prefix: "RCPT",
      payment_prefix: "PAY",
    },
  });

  const values = useWatch({ control });
  const regType = values.registration_type ?? "regular";

  async function handleNext() {
    setSubmitError(null);
    const fieldsToValidate = STEP_FIELDS[step];
    if (fieldsToValidate && fieldsToValidate.length > 0) {
      const ok = await trigger([...fieldsToValidate]);
      if (!ok) return;
    }
    setStep((s) => Math.min(s + 1, STEPS.length - 1));
  }

  function handleBack() {
    setSubmitError(null);
    setStep((s) => Math.max(s - 1, 0));
  }

  async function onSubmit(data: SetupWizardValues) {
    setSubmitError(null);
    try {
      await completeSetup.mutateAsync({
        legal_name: data.legal_name.trim(),
        trade_name: optNull(data.trade_name),
        registration_type: data.registration_type,
        gstin: optNull(data.gstin)?.toUpperCase() ?? null,
        pan: optNull(data.pan)?.toUpperCase() ?? null,
        address_line1: optNull(data.address_line1),
        address_line2: optNull(data.address_line2),
        city: optNull(data.city),
        state_code: data.state_code.trim(),
        pincode: optNull(data.pincode),
        phone: optNull(data.phone),
        email: optNull(data.email),
        bank_name: optNull(data.bank_name),
        bank_account_no: optNull(data.bank_account_no),
        bank_ifsc: optNull(data.bank_ifsc)?.toUpperCase() ?? null,
        bank_branch: optNull(data.bank_branch),
        bank_upi_id: optNull(data.bank_upi_id),
        invoice_terms: optNull(data.invoice_terms),
        invoice_footer: optNull(data.invoice_footer),
        fy_label: data.fy_label.trim(),
        fy_start_date: data.fy_start_date.trim(),
        fy_end_date: data.fy_end_date.trim(),
        sales_invoice_prefix: data.sales_invoice_prefix.trim(),
        credit_note_prefix: data.credit_note_prefix.trim(),
        debit_note_prefix: data.debit_note_prefix.trim(),
        quotation_prefix: data.quotation_prefix.trim(),
        purchase_invoice_prefix: data.purchase_invoice_prefix.trim(),
        receipt_prefix: data.receipt_prefix.trim(),
        payment_prefix: data.payment_prefix.trim(),
      });
      void navigate("/", { replace: true });
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          let firstStepWithError: number | null = null;
          for (const [field, msg] of Object.entries(err.fields)) {
            const key = field as keyof SetupWizardValues;
            setError(key, { type: "server", message: msg });
            const idx = STEP_FIELDS.findIndex((list) => list.includes(key));
            if (idx >= 0 && (firstStepWithError === null || idx < firstStepWithError)) {
              firstStepWithError = idx;
            }
          }
          if (firstStepWithError !== null) setStep(firstStepWithError);
        }
      } else {
        setSubmitError("Unable to complete setup. Please try again.");
      }
    }
  }

  return (
    <section aria-label="Business setup wizard" className="mx-auto max-w-2xl space-y-6">
      <header>
        <h1>Business setup</h1>
        <p className="text-sm text-muted-foreground">
          Step {step + 1} of {STEPS.length}: {STEPS[step]}
        </p>
        <ol className="mt-3 flex flex-wrap gap-2" aria-label="Setup steps">
          {STEPS.map((label, idx) => (
            <li
              key={label}
              aria-current={idx === step ? "step" : undefined}
              className={`rounded-md border px-3 py-1.5 text-xs font-medium ${
                idx === step
                  ? "border-accent bg-accent text-accent-foreground"
                  : idx < step
                    ? "border-border bg-muted text-foreground"
                    : "border-border text-muted-foreground"
              }`}
            >
              {idx + 1}. {label}
            </li>
          ))}
        </ol>
      </header>

      {submitError && (
        <div role="alert" className="rounded-md border border-destructive p-3 text-sm text-destructive">
          {submitError}
        </div>
      )}

      <form
        onSubmit={(e) => {
          void handleSubmit(onSubmit)(e);
        }}
        noValidate
        className="space-y-4"
      >
        {step === 0 && (
          <div className="space-y-4">
            <div>
              <label htmlFor="legal_name" className="block text-sm font-medium">
                Legal name *
              </label>
              <input
                id="legal_name"
                type="text"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("legal_name")}
              />
              {errors.legal_name && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.legal_name.message}
                </p>
              )}
            </div>
            <div>
              <label htmlFor="trade_name" className="block text-sm font-medium">
                Trade name
              </label>
              <input
                id="trade_name"
                type="text"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("trade_name")}
              />
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <PhoneInput
                id="phone"
                value={values.phone ?? ""}
                onChange={(next) =>
                  setValue("phone", next, {
                    shouldDirty: true,
                    shouldValidate: true,
                  })
                }
                error={errors.phone?.message}
              />
              <div>
                <label htmlFor="email" className="block text-sm font-medium">
                  Email
                </label>
                <input
                  id="email"
                  type="email"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("email")}
                />
                {errors.email && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.email.message}
                  </p>
                )}
              </div>
            </div>
          </div>
        )}

        {step === 1 && (
          <div className="space-y-4">
            <div>
              <label htmlFor="registration_type" className="block text-sm font-medium">
                GST registration type *
              </label>
              <select
                id="registration_type"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("registration_type")}
              >
                <option value="regular">Regular</option>
                <option value="composition">Composition</option>
                <option value="unregistered">Unregistered</option>
              </select>
              {errors.registration_type && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.registration_type.message}
                </p>
              )}
            </div>
            <div>
              <label htmlFor="state_code" className="block text-sm font-medium">
                State / Union Territory *
              </label>
              <select
                id="state_code"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("state_code")}
              >
                {statesQuery.data ? (
                  statesQuery.data.map((st) => (
                    <option key={st.code} value={st.code}>
                      {st.code} — {st.name}
                    </option>
                  ))
                ) : (
                  <option value="27">27 — Maharashtra</option>
                )}
              </select>
              {errors.state_code && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.state_code.message}
                </p>
              )}
            </div>
            {regType !== "unregistered" && (
              <div>
                <label htmlFor="gstin" className="block text-sm font-medium">
                  GSTIN *
                </label>
                <input
                  id="gstin"
                  type="text"
                  maxLength={15}
                  placeholder="27AAPFU0939F1Z5"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                  {...register("gstin")}
                />
                {errors.gstin && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.gstin.message}
                  </p>
                )}
              </div>
            )}
            <div>
              <label htmlFor="pan" className="block text-sm font-medium">
                PAN
              </label>
              <input
                id="pan"
                type="text"
                maxLength={10}
                placeholder="AAPFU0939F"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                {...register("pan")}
              />
              {errors.pan && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.pan.message}
                </p>
              )}
            </div>
          </div>
        )}

        {step === 2 && (
          <div className="space-y-4">
            <div>
              <label htmlFor="address_line1" className="block text-sm font-medium">
                Address line 1
              </label>
              <input
                id="address_line1"
                type="text"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("address_line1")}
              />
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="city" className="block text-sm font-medium">
                  City
                </label>
                <input
                  id="city"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("city")}
                />
              </div>
              <div>
                <label htmlFor="pincode" className="block text-sm font-medium">
                  Pincode
                </label>
                <input
                  id="pincode"
                  type="text"
                  maxLength={6}
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("pincode")}
                />
                {errors.pincode && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.pincode.message}
                  </p>
                )}
              </div>
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="bank_name" className="block text-sm font-medium">
                  Bank name
                </label>
                <input
                  id="bank_name"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_name")}
                />
              </div>
              <div>
                <label htmlFor="bank_account_no" className="block text-sm font-medium">
                  Account number
                </label>
                <input
                  id="bank_account_no"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_account_no")}
                />
              </div>
              <div>
                <label htmlFor="bank_ifsc" className="block text-sm font-medium">
                  IFSC
                </label>
                <input
                  id="bank_ifsc"
                  type="text"
                  maxLength={11}
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                  {...register("bank_ifsc")}
                />
                {errors.bank_ifsc && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.bank_ifsc.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="bank_upi_id" className="block text-sm font-medium">
                  UPI ID
                </label>
                <input
                  id="bank_upi_id"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_upi_id")}
                />
              </div>
            </div>
            <div>
              <label htmlFor="invoice_terms" className="block text-sm font-medium">
                Invoice terms
              </label>
              <textarea
                id="invoice_terms"
                rows={2}
                className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("invoice_terms")}
              />
            </div>
          </div>
        )}

        {step === 3 && (
          <div className="space-y-4">
            <div className="grid gap-4 sm:grid-cols-3">
              <div>
                <label htmlFor="fy_label" className="block text-sm font-medium">
                  Financial year *
                </label>
                <input
                  id="fy_label"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("fy_label")}
                />
                {errors.fy_label && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.fy_label.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="fy_start_date" className="block text-sm font-medium">
                  Start date *
                </label>
                <input
                  id="fy_start_date"
                  type="text"
                  placeholder="2026-04-01"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("fy_start_date")}
                />
                {errors.fy_start_date && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.fy_start_date.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="fy_end_date" className="block text-sm font-medium">
                  End date *
                </label>
                <input
                  id="fy_end_date"
                  type="text"
                  placeholder="2027-03-31"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("fy_end_date")}
                />
                {errors.fy_end_date && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.fy_end_date.message}
                  </p>
                )}
              </div>
            </div>
            <div className="grid gap-4 sm:grid-cols-3">
              {(
                [
                  ["sales_invoice_prefix", "Sales invoice prefix"],
                  ["credit_note_prefix", "Credit note prefix"],
                  ["debit_note_prefix", "Debit note prefix"],
                  ["quotation_prefix", "Quotation prefix"],
                  ["purchase_invoice_prefix", "Purchase bill prefix"],
                  ["receipt_prefix", "Receipt prefix"],
                  ["payment_prefix", "Payment prefix"],
                ] as const
              ).map(([fieldName, label]) => (
                <div key={fieldName}>
                  <label htmlFor={fieldName} className="block text-sm font-medium">
                    {label} *
                  </label>
                  <input
                    id={fieldName}
                    type="text"
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                    {...register(fieldName)}
                  />
                  {errors[fieldName] && (
                    <p role="alert" className="mt-1 text-sm text-destructive">
                      {errors[fieldName]?.message}
                    </p>
                  )}
                </div>
              ))}
            </div>
          </div>
        )}

        {step === 4 && (
          <div className="diagnostic space-y-3" aria-label="Review setup">
            <h2>Review details</h2>
            <dl className="grid gap-2 sm:grid-cols-2">
              <div>
                <dt>Legal name</dt>
                <dd>{values.legal_name}</dd>
              </div>
              <div>
                <dt>Registration</dt>
                <dd>{values.registration_type}</dd>
              </div>
              <div>
                <dt>State code</dt>
                <dd>{values.state_code}</dd>
              </div>
              {values.gstin && (
                <div>
                  <dt>GSTIN</dt>
                  <dd>{values.gstin.toUpperCase()}</dd>
                </div>
              )}
              <div>
                <dt>Financial year</dt>
                <dd>
                  {values.fy_label} ({values.fy_start_date} to {values.fy_end_date})
                </dd>
              </div>
              <div>
                <dt>Invoice prefix</dt>
                <dd>{values.sales_invoice_prefix}</dd>
              </div>
            </dl>
          </div>
        )}

        <div className="flex items-center justify-between pt-2">
          <button
            type="button"
            onClick={handleBack}
            disabled={step === 0 || isSubmitting}
            className="inline-flex min-h-11 min-w-11 items-center justify-center gap-2"
          >
            <ArrowLeft aria-hidden="true" className="size-4" />
            Back
          </button>
          {step < STEPS.length - 1 ? (
            <button
              type="button"
              onClick={() => {
                void handleNext();
              }}
              className="inline-flex min-h-11 min-w-11 items-center justify-center gap-2 bg-primary text-primary-foreground"
            >
              Next
              <ArrowRight aria-hidden="true" className="size-4" />
            </button>
          ) : (
            <button
              type="submit"
              disabled={isSubmitting || completeSetup.isPending}
              className="inline-flex min-h-11 min-w-11 items-center justify-center gap-2 bg-primary text-primary-foreground"
            >
              <Check aria-hidden="true" className="size-4" />
              {isSubmitting || completeSetup.isPending
                ? "Completing setup…"
                : "Complete setup"}
            </button>
          )}
        </div>
      </form>
    </section>
  );
}
