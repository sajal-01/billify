// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Questionnaire } from "@shadcn/react/questionnaire";
import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { useNavigate } from "react-router";
import { AppChromeHeader } from "@/app/layout/AppChromeHeader";
import { HeaderActions } from "@/app/layout/AppShell/AppShell";
import { PhoneInput } from "@/components";
import { FormDatePickerInput } from "@/components/ui/date-picker-input";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { ToastViewport } from "@/features/notifications/ToastViewport";
import {
  useUpdateStatus,
  useUpdateStatusBridge,
} from "@/features/updates/api/updates-api";
import { UpdateRequiredScreen } from "@/features/updates/components/UpdateRequiredScreen";
import { cn } from "@/lib/utils";
import { IpcError } from "@/lib/ipc";
import { useCompleteSetup, useStates } from "@/features/setup/api/setup-api";
import {
  isValidGstin,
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

const ITEMS = STEPS.map((name) => ({ name }));

const REGISTRATION_OPTIONS = [
  { value: "regular", label: "Regular" },
  { value: "composition", label: "Composition" },
  { value: "unregistered", label: "Unregistered" },
];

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
  useUpdateStatusBridge();
  const updateStatus = useUpdateStatus();
  if (updateStatus.data?.update_required === true) {
    return (
      <>
        <UpdateRequiredScreen />
        <ToastViewport />
      </>
    );
  }

  return (
    <div className="flex min-h-full flex-col bg-background">
      <AppChromeHeader>
        <HeaderActions setup />
      </AppChromeHeader>
      <main className="mx-auto w-full max-w-2xl px-5 py-10 sm:px-6 sm:py-16">
        <SetupQuestionnaire />
      </main>
    </div>
  );
}

function SetupQuestionnaire() {
  const navigate = useNavigate();
  const [step, setStep] = useState(0);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const autoFilledPan = useRef<string | null>(null);
  const statesQuery = useStates();
  const completeSetup = useCompleteSetup();

  const {
    register,
    handleSubmit,
    trigger,
    control,
    getValues,
    setValue,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<SetupWizardValues>({
    resolver: zodResolver(setupWizardSchema),
    mode: "onBlur",
    reValidateMode: "onBlur",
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
  const gstinField = regType !== "unregistered" ? register("gstin") : null;
  const panField = register("pan");
  const stateOptions = statesQuery.data?.length
    ? statesQuery.data.map(({ code, name }) => ({
        value: code,
        label: `${code} — ${name}`,
      }))
    : [{ value: "27", label: "27 — Maharashtra" }];

  async function handleNext() {
    setSubmitError(null);
    const fieldsToValidate = STEP_FIELDS[step];
    if (fieldsToValidate && fieldsToValidate.length > 0) {
      const ok = await trigger([...fieldsToValidate], { shouldFocus: true });
      if (!ok) return;
    }
    setStep((current) => (current === step ? step + 1 : current));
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
            if (
              idx >= 0 &&
              (firstStepWithError === null || idx < firstStepWithError)
            ) {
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
    <section aria-labelledby="setup-title" className="flex flex-col gap-6">
      <h1 id="setup-title">Business setup</h1>

      {submitError && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {submitError}
        </div>
      )}

      <Questionnaire.Root
        items={ITEMS}
        item={STEPS[step]}
        onItemChange={(name) => {
          const index = ITEMS.findIndex((item) => item.name === name);
          if (index >= 0 && !isSubmitting) {
            setSubmitError(null);
            setStep(index);
          }
        }}
        onKeyDown={(event) => {
          if (
            event.key !== "Enter" ||
            !(event.ctrlKey || event.metaKey) ||
            event.shiftKey ||
            event.altKey ||
            event.nativeEvent.isComposing
          )
            return;
          event.preventDefault();
          if (event.repeat || isSubmitting) return;
          if (step < STEPS.length - 1) void handleNext();
          else void handleSubmit(onSubmit)();
        }}
        className="flex min-w-0 flex-col gap-6"
      >
        <Questionnaire.Progress
          aria-label="Setup progress"
          render={(props, { current, total }) => (
            <div
              {...props}
              className="flex flex-col gap-2 text-sm text-muted-foreground"
            >
              <div aria-hidden="true" className="flex gap-2">
                {STEPS.map((label, index) => (
                  <span
                    key={label}
                    className={cn(
                      "h-1.5 flex-1 rounded-full",
                      index < current ? "bg-primary" : "bg-border",
                    )}
                  />
                ))}
              </div>
              Step {current} of {total}
            </div>
          )}
        />
        <Questionnaire.Item name={STEPS[0]} className="min-w-0 border-0 p-0">
          <Questionnaire.Title className="mb-4 text-xl font-semibold">
            {STEPS[0]}
          </Questionnaire.Title>
          <div className="space-y-4">
            <div>
              <label htmlFor="legal_name" className="block text-sm font-medium">
                Legal name *
              </label>
              <Input
                id="legal_name"
                aria-invalid={Boolean(errors.legal_name)}
                aria-describedby={
                  errors.legal_name ? "legal_name-error" : undefined
                }
                type="text"
                className="mt-1 min-h-11 w-full"
                {...register("legal_name")}
              />
              {errors.legal_name && (
                <p
                  id="legal_name-error"
                  role="alert"
                  className="mt-1 text-sm text-destructive"
                >
                  {errors.legal_name.message}
                </p>
              )}
            </div>
            <div>
              <label htmlFor="trade_name" className="block text-sm font-medium">
                Trade name
              </label>
              <Input
                id="trade_name"
                type="text"
                className="mt-1 min-h-11 w-full"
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
                  })
                }
                onBlur={() => void trigger("phone")}
                error={errors.phone?.message}
              />
              <div>
                <label htmlFor="email" className="block text-sm font-medium">
                  Email
                </label>
                <Input
                  id="email"
                  aria-invalid={Boolean(errors.email)}
                  aria-describedby={errors.email ? "email-error" : undefined}
                  type="email"
                  className="mt-1 min-h-11 w-full"
                  {...register("email")}
                />
                {errors.email && (
                  <p
                    id="email-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
                    {errors.email.message}
                  </p>
                )}
              </div>
            </div>
          </div>
        </Questionnaire.Item>

        <Questionnaire.Item name={STEPS[1]} className="min-w-0 border-0 p-0">
          <Questionnaire.Title className="mb-4 text-xl font-semibold">
            {STEPS[1]}
          </Questionnaire.Title>
          <div className="space-y-4">
            <div>
              <label
                htmlFor="registration_type"
                className="block text-sm font-medium"
              >
                GST registration type *
              </label>
              <Controller
                name="registration_type"
                control={control}
                render={({ field, fieldState }) => (
                  <Select
                    name={field.name}
                    value={field.value}
                    onValueChange={field.onChange}
                    items={REGISTRATION_OPTIONS}
                  >
                    <SelectTrigger
                      id="registration_type"
                      ref={field.ref}
                      onBlur={field.onBlur}
                      aria-invalid={fieldState.invalid || undefined}
                      className="mt-1 min-h-11 w-full"
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectGroup>
                        {REGISTRATION_OPTIONS.map(({ value, label }) => (
                          <SelectItem key={value} value={value}>
                            {label}
                          </SelectItem>
                        ))}
                      </SelectGroup>
                    </SelectContent>
                  </Select>
                )}
              />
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
              <Controller
                name="state_code"
                control={control}
                render={({ field, fieldState }) => (
                  <Select
                    name={field.name}
                    value={field.value}
                    onValueChange={(stateCode) => {
                      if (!stateCode) return;
                      field.onChange(stateCode);
                      if (
                        regType !== "unregistered" &&
                        getValues("gstin")?.trim()
                      ) {
                        void trigger("gstin");
                      }
                    }}
                    items={stateOptions}
                  >
                    <SelectTrigger
                      id="state_code"
                      ref={field.ref}
                      onBlur={field.onBlur}
                      aria-invalid={fieldState.invalid || undefined}
                      aria-describedby={
                        fieldState.invalid ? "state-code-error" : undefined
                      }
                      className="mt-1 min-h-11 w-full"
                    >
                      <SelectValue className="whitespace-normal" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectGroup>
                        {stateOptions.map(({ value, label }) => (
                          <SelectItem key={value} value={value}>
                            {label}
                          </SelectItem>
                        ))}
                      </SelectGroup>
                    </SelectContent>
                  </Select>
                )}
              />
              {errors.state_code && (
                <p
                  id="state-code-error"
                  role="alert"
                  className="mt-1 text-sm text-destructive"
                >
                  {errors.state_code.message}
                </p>
              )}
            </div>
            {gstinField && (
              <div>
                <label htmlFor="gstin" className="block text-sm font-medium">
                  GSTIN *
                </label>
                <Input
                  id="gstin"
                  aria-invalid={Boolean(errors.gstin)}
                  aria-describedby={errors.gstin ? "gstin-error" : undefined}
                  type="text"
                  maxLength={15}
                  placeholder="27AAPFU0939F1Z5"
                  className="mt-1 min-h-11 w-full uppercase"
                  {...gstinField}
                  onChange={(event) => {
                    void gstinField.onChange(event);
                    const gstin = event.currentTarget.value
                      .trim()
                      .toUpperCase();
                    const pan = getValues("pan") ?? "";
                    if (pan.trim() && pan !== autoFilledPan.current) return;

                    const derivedPan = isValidGstin(gstin)
                      ? gstin.slice(2, 12)
                      : "";
                    autoFilledPan.current = derivedPan || null;
                    if (pan !== derivedPan)
                      setValue("pan", derivedPan, { shouldDirty: true });
                  }}
                />
                {errors.gstin && (
                  <p
                    id="gstin-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
                    {errors.gstin.message}
                  </p>
                )}
              </div>
            )}
            <div>
              <label htmlFor="pan" className="block text-sm font-medium">
                PAN
              </label>
              <Input
                id="pan"
                aria-invalid={Boolean(errors.pan)}
                aria-describedby={errors.pan ? "pan-error" : undefined}
                type="text"
                maxLength={10}
                placeholder="AAPFU0939F"
                className="mt-1 min-h-11 w-full uppercase"
                {...panField}
                onChange={(event) => {
                  autoFilledPan.current = null;
                  void panField.onChange(event);
                }}
              />
              {errors.pan && (
                <p
                  id="pan-error"
                  role="alert"
                  className="mt-1 text-sm text-destructive"
                >
                  {errors.pan.message}
                </p>
              )}
            </div>
          </div>
        </Questionnaire.Item>

        <Questionnaire.Item name={STEPS[2]} className="min-w-0 border-0 p-0">
          <Questionnaire.Title className="mb-4 text-xl font-semibold">
            {STEPS[2]}
          </Questionnaire.Title>
          <div className="space-y-4">
            <div>
              <label
                htmlFor="address_line1"
                className="block text-sm font-medium"
              >
                Address line 1
              </label>
              <Input
                id="address_line1"
                type="text"
                className="mt-1 min-h-11 w-full"
                {...register("address_line1")}
              />
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="city" className="block text-sm font-medium">
                  City
                </label>
                <Input
                  id="city"
                  type="text"
                  className="mt-1 min-h-11 w-full"
                  {...register("city")}
                />
              </div>
              <div>
                <label htmlFor="pincode" className="block text-sm font-medium">
                  Pincode
                </label>
                <Input
                  id="pincode"
                  aria-invalid={Boolean(errors.pincode)}
                  aria-describedby={
                    errors.pincode ? "pincode-error" : undefined
                  }
                  type="text"
                  maxLength={6}
                  className="mt-1 min-h-11 w-full"
                  {...register("pincode")}
                />
                {errors.pincode && (
                  <p
                    id="pincode-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
                    {errors.pincode.message}
                  </p>
                )}
              </div>
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="bank_name"
                  className="block text-sm font-medium"
                >
                  Bank name
                </label>
                <Input
                  id="bank_name"
                  type="text"
                  className="mt-1 min-h-11 w-full"
                  {...register("bank_name")}
                />
              </div>
              <div>
                <label
                  htmlFor="bank_account_no"
                  className="block text-sm font-medium"
                >
                  Account number
                </label>
                <Input
                  id="bank_account_no"
                  type="text"
                  className="mt-1 min-h-11 w-full"
                  {...register("bank_account_no")}
                />
              </div>
              <div>
                <label
                  htmlFor="bank_ifsc"
                  className="block text-sm font-medium"
                >
                  IFSC
                </label>
                <Input
                  id="bank_ifsc"
                  aria-invalid={Boolean(errors.bank_ifsc)}
                  aria-describedby={
                    errors.bank_ifsc ? "bank_ifsc-error" : undefined
                  }
                  type="text"
                  maxLength={11}
                  className="mt-1 min-h-11 w-full uppercase"
                  {...register("bank_ifsc")}
                />
                {errors.bank_ifsc && (
                  <p
                    id="bank_ifsc-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
                    {errors.bank_ifsc.message}
                  </p>
                )}
              </div>
              <div>
                <label
                  htmlFor="bank_upi_id"
                  className="block text-sm font-medium"
                >
                  UPI ID
                </label>
                <Input
                  id="bank_upi_id"
                  type="text"
                  className="mt-1 min-h-11 w-full"
                  {...register("bank_upi_id")}
                />
              </div>
            </div>
            <div>
              <label
                htmlFor="invoice_terms"
                className="block text-sm font-medium"
              >
                Invoice terms
              </label>
              <Textarea
                id="invoice_terms"
                rows={2}
                className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("invoice_terms")}
              />
            </div>
          </div>
        </Questionnaire.Item>

        <Questionnaire.Item name={STEPS[3]} className="min-w-0 border-0 p-0">
          <Questionnaire.Title className="mb-4 text-xl font-semibold">
            {STEPS[3]}
          </Questionnaire.Title>
          <div className="space-y-4">
            <div className="grid gap-4 sm:grid-cols-3">
              <div>
                <label htmlFor="fy_label" className="block text-sm font-medium">
                  Financial year *
                </label>
                <Input
                  id="fy_label"
                  aria-invalid={Boolean(errors.fy_label)}
                  aria-describedby={
                    errors.fy_label ? "fy_label-error" : undefined
                  }
                  type="text"
                  className="mt-1 min-h-11 w-full"
                  {...register("fy_label")}
                />
                {errors.fy_label && (
                  <p
                    id="fy_label-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
                    {errors.fy_label.message}
                  </p>
                )}
              </div>
              <div>
                <label
                  htmlFor="fy_start_date"
                  className="block text-sm font-medium"
                >
                  Start date *
                </label>
                <FormDatePickerInput
                  id="fy_start_date"
                  aria-invalid={Boolean(errors.fy_start_date)}
                  aria-describedby={
                    errors.fy_start_date ? "fy_start_date-error" : undefined
                  }
                  className="mt-1 min-h-11 w-full"
                  control={control}
                  name="fy_start_date"
                />
                {errors.fy_start_date && (
                  <p
                    id="fy_start_date-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
                    {errors.fy_start_date.message}
                  </p>
                )}
              </div>
              <div>
                <label
                  htmlFor="fy_end_date"
                  className="block text-sm font-medium"
                >
                  End date *
                </label>
                <FormDatePickerInput
                  id="fy_end_date"
                  aria-invalid={Boolean(errors.fy_end_date)}
                  aria-describedby={
                    errors.fy_end_date ? "fy_end_date-error" : undefined
                  }
                  className="mt-1 min-h-11 w-full"
                  control={control}
                  name="fy_end_date"
                />
                {errors.fy_end_date && (
                  <p
                    id="fy_end_date-error"
                    role="alert"
                    className="mt-1 text-sm text-destructive"
                  >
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
                  <label
                    htmlFor={fieldName}
                    className="block text-sm font-medium"
                  >
                    {label} *
                  </label>
                  <Input
                    id={fieldName}
                    type="text"
                    className="mt-1 min-h-11 w-full"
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
        </Questionnaire.Item>

        <Questionnaire.Item name={STEPS[4]} className="min-w-0 border-0 p-0">
          <Questionnaire.Title className="mb-4 text-xl font-semibold">
            Review details
          </Questionnaire.Title>
          <div className="diagnostic space-y-3" aria-label="Review setup">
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
                  {values.fy_label} ({values.fy_start_date} to{" "}
                  {values.fy_end_date})
                </dd>
              </div>
              <div>
                <dt>Invoice prefix</dt>
                <dd>{values.sales_invoice_prefix}</dd>
              </div>
            </dl>
          </div>
        </Questionnaire.Item>

        <div className="flex items-center gap-2 pt-2">
          <Questionnaire.Previous
            render={<Button variant="outline" className="min-h-11" />}
            disabled={isSubmitting}
          >
            <ArrowLeft aria-hidden="true" data-icon="inline-start" />
            Back
          </Questionnaire.Previous>
          {/* React Hook Form validates these multi-field steps rather than a single answer per item. */}
          {step < STEPS.length - 1 ? (
            <Questionnaire.Next
              render={<Button className="ms-auto min-h-11" />}
              onClick={(event) => {
                event.preventDefault();
                void handleNext();
              }}
            >
              Next
              <ArrowRight aria-hidden="true" data-icon="inline-end" />
            </Questionnaire.Next>
          ) : (
            <Questionnaire.Submit
              type="button"
              render={<Button className="ms-auto min-h-11" />}
              aria-busy={isSubmitting || completeSetup.isPending}
              disabled={isSubmitting || completeSetup.isPending}
              onClick={() => void handleSubmit(onSubmit)()}
            >
              {!isSubmitting && !completeSetup.isPending && (
                <Check aria-hidden="true" data-icon="inline-start" />
              )}
              {isSubmitting || completeSetup.isPending
                ? "Completing setup…"
                : "Complete setup"}
            </Questionnaire.Submit>
          )}
        </div>
      </Questionnaire.Root>
    </section>
  );
}
