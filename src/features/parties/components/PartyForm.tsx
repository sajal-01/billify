// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { PhoneInput } from "@/components";
import { useQuery } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { useStates } from "@/features/setup/api/setup-api";
import { isValidGstin } from "@/features/setup/schemas/setup-schema";
import {
  useCreateParty,
  usePartyDuplicateCheck,
  useUpdateParty,
} from "@/features/parties/api/parties-api";
import {
  usePartyReminderSettings,
  useSetReminderOptOut,
} from "@/features/sharing/api/sharing-api";
import {
  partyFormSchema,
  type PartyFormValues,
} from "@/features/parties/schemas/party-schema";
import type { PartyDto, PartyInput } from "@/types/generated/bindings";

function optNull(v: string | undefined): string | null {
  const t = (v ?? "").trim();
  return t.length > 0 ? t : null;
}

function toPartyInput(data: PartyFormValues): PartyInput {
  return {
    name: data.name.trim(),
    party_type: data.party_type,
    gstin: optNull(data.gstin)?.toUpperCase() ?? null,
    pan: optNull(data.pan)?.toUpperCase() ?? null,
    billing_address_line1: optNull(data.billing_address_line1),
    billing_address_line2: optNull(data.billing_address_line2),
    billing_city: optNull(data.billing_city),
    billing_state_code: optNull(data.billing_state_code),
    billing_pincode: optNull(data.billing_pincode),
    shipping_address_line1: optNull(data.shipping_address_line1),
    shipping_address_line2: optNull(data.shipping_address_line2),
    shipping_city: optNull(data.shipping_city),
    shipping_state_code: optNull(data.shipping_state_code),
    shipping_pincode: optNull(data.shipping_pincode),
    phone: optNull(data.phone),
    email: optNull(data.email),
    credit_days: data.credit_days ?? 0,
    credit_limit: data.credit_limit.trim() || "0.00",
    price_list_id: data.price_list_id?.trim() || null,
    opening_balance: data.opening_balance.trim() || "0.00",
    opening_balance_type: data.opening_balance_type,
  };
}

export type PartyFormProps = {
  initialParty?: PartyDto;
  defaultType?: "customer" | "vendor" | "both";
  compact?: boolean;
  onSuccess: (party: PartyDto, warnings: string[]) => void;
  onCancel?: () => void;
};

export function PartyForm({
  initialParty,
  defaultType = "customer",
  compact = false,
  onSuccess,
  onCancel,
}: PartyFormProps) {
  const priceListsQuery = useQuery({
    queryKey: ["pricing", "lists"],
    queryFn: () => unwrapCommand(commands.listPriceLists(false)),
  });

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const statesQuery = useStates();
  const createParty = useCreateParty(scope);
  const updateParty = useUpdateParty(scope);
  const [submitError, setSubmitError] = useState<string | null>(null);

  const {
    register,
    handleSubmit,
    control,
    getValues,
    setValue,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<PartyFormValues>({
    resolver: zodResolver(partyFormSchema),
    defaultValues: initialParty
      ? {
          name: initialParty.name,
          party_type:
            initialParty.party_type === "vendor" ||
            initialParty.party_type === "both"
              ? initialParty.party_type
              : "customer",
          gstin: initialParty.gstin ?? "",
          pan: initialParty.pan ?? "",
          billing_address_line1: initialParty.billing_address_line1 ?? "",
          billing_address_line2: initialParty.billing_address_line2 ?? "",
          billing_city: initialParty.billing_city ?? "",
          billing_state_code: initialParty.billing_state_code ?? "",
          billing_pincode: initialParty.billing_pincode ?? "",
          shipping_address_line1: initialParty.shipping_address_line1 ?? "",
          shipping_address_line2: initialParty.shipping_address_line2 ?? "",
          shipping_city: initialParty.shipping_city ?? "",
          shipping_state_code: initialParty.shipping_state_code ?? "",
          shipping_pincode: initialParty.shipping_pincode ?? "",
          phone: initialParty.phone ?? "",
          email: initialParty.email ?? "",
          credit_days: initialParty.credit_days,
          credit_limit: initialParty.credit_limit,
          price_list_id: initialParty.price_list_id ?? "",
          opening_balance: initialParty.opening_balance,
          opening_balance_type:
            initialParty.opening_balance_type === "cr" ? "cr" : "dr",
        }
      : {
          name: "",
          party_type: defaultType,
          gstin: "",
          pan: "",
          billing_address_line1: "",
          billing_address_line2: "",
          billing_city: "",
          billing_state_code: "",
          billing_pincode: "",
          shipping_address_line1: "",
          shipping_address_line2: "",
          shipping_city: "",
          shipping_state_code: "",
          shipping_pincode: "",
          phone: "",
          email: "",
          credit_days: undefined,
          credit_limit: "",
          price_list_id: "",
          opening_balance: "",
          opening_balance_type: defaultType === "vendor" ? "cr" : "dr",
        },
  });

  const watchedName = useWatch({ control, name: "name" }) ?? "";
  const watchedGstin = useWatch({ control, name: "gstin" }) ?? "";
  const watchedPhone = useWatch({ control, name: "phone" }) ?? "";

  // Auto-fill billing_state_code & PAN when a valid 15-char GSTIN is entered
  useEffect(() => {
    const g = watchedGstin.trim().toUpperCase();
    if (g.length === 15 && isValidGstin(g)) {
      const currentState = getValues("billing_state_code") ?? "";
      if (!currentState) {
        setValue("billing_state_code", g.slice(0, 2), { shouldValidate: true });
      }
      const currentPan = getValues("pan") ?? "";
      if (!currentPan) {
        setValue("pan", g.slice(2, 12), { shouldValidate: true });
      }
    }
  }, [watchedGstin, getValues, setValue]);

  const dupQuery = usePartyDuplicateCheck(
    watchedName,
    watchedGstin,
    initialParty?.id,
  );

  const reminderSettingsQuery = usePartyReminderSettings(initialParty?.id);
  const setReminderOptOut = useSetReminderOptOut();
  // `null` means "not edited yet" — fall back to the stored setting.
  const [reminderOptOutEdit, setReminderOptOutEdit] = useState<boolean | null>(
    null,
  );
  const reminderOptOut =
    reminderOptOutEdit ?? reminderSettingsQuery.data?.opt_out ?? false;

  function copyBillingToShipping() {
    setValue("shipping_address_line1", getValues("billing_address_line1") ?? "");
    setValue("shipping_address_line2", getValues("billing_address_line2") ?? "");
    setValue("shipping_city", getValues("billing_city") ?? "");
    setValue("shipping_state_code", getValues("billing_state_code") ?? "");
    setValue("shipping_pincode", getValues("billing_pincode") ?? "");
  }

  async function onSubmit(data: PartyFormValues) {
    setSubmitError(null);
    const input = toPartyInput(data);
    try {
      const result = initialParty
        ? await updateParty.mutateAsync({ id: initialParty.id, input })
        : await createParty.mutateAsync(input);
      try {
        await setReminderOptOut.mutateAsync({
          party_id: result.party.id,
          opt_out: reminderOptOut,
        });
      } catch {
        // Reminder preference is secondary; the party itself is saved.
      }
      onSuccess(result.party, result.warnings);
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [field, message] of Object.entries(err.fields)) {
            setError(field as keyof PartyFormValues, {
              type: "server",
              message,
            });
          }
        }
      } else {
        setSubmitError("Unable to save party. Please try again.");
      }
    }
  }

  const states = statesQuery.data ?? [];

  return (
    <form
      onSubmit={(e) => {
        void handleSubmit(onSubmit)(e);
      }}
      noValidate
      className="space-y-4"
    >
      {submitError && (
        <div
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {submitError}
        </div>
      )}

      {dupQuery.data && dupQuery.data.warnings.length > 0 && (
        <div
          role="status"
          className="rounded-md border border-warning p-3 text-sm"
        >
          {dupQuery.data.warnings.map((w) => (
            <p key={w} className="m-0">
              {w}
            </p>
          ))}
        </div>
      )}

      <div className="grid gap-4 sm:grid-cols-2">
        <div>
          <label htmlFor="party_name" className="block text-sm font-medium">
            Party name *
          </label>
          <input
            id="party_name"
            type="text"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("name")}
          />
          {errors.name && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.name.message}
            </p>
          )}
        </div>

        <div>
          <label htmlFor="party_type" className="block text-sm font-medium">
            Party type *
          </label>
          <select
            id="party_type"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("party_type")}
          >
            <option value="customer">Customer</option>
            <option value="vendor">Vendor</option>
            <option value="both">Both</option>
          </select>
        </div>

        <div>
          <label htmlFor="party_gstin" className="block text-sm font-medium">
            GSTIN
          </label>
          <input
            id="party_gstin"
            type="text"
            maxLength={15}
            placeholder="27AAPFU0939F1ZV"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
            {...register("gstin")}
          />
          {errors.gstin && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.gstin.message}
            </p>
          )}
        </div>

        <div>
          <label htmlFor="party_pan" className="block text-sm font-medium">
            PAN
          </label>
          <input
            id="party_pan"
            type="text"
            maxLength={10}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
            {...register("pan")}
          />
          {errors.pan && (
            <p role="alert" className="mt-1 text-sm text-destructive">
              {errors.pan.message}
            </p>
          )}
        </div>

        <PhoneInput
          id="party_phone"
          value={watchedPhone}
          onChange={(next) =>
            setValue("phone", next, {
              shouldDirty: true,
              shouldValidate: true,
            })
          }
          error={errors.phone?.message}
        />

        <div>
          <label htmlFor="party_email" className="block text-sm font-medium">
            Email
          </label>
          <input
            id="party_email"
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

      <fieldset className="space-y-3 rounded-md border border-border p-3">
        <legend className="px-1 text-sm font-semibold">Billing address</legend>
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label
              htmlFor="billing_address_line1"
              className="block text-sm font-medium"
            >
              Address line 1
            </label>
            <input
              id="billing_address_line1"
              type="text"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("billing_address_line1")}
            />
          </div>
          <div>
            <label htmlFor="billing_city" className="block text-sm font-medium">
              City
            </label>
            <input
              id="billing_city"
              type="text"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("billing_city")}
            />
          </div>
          <div>
            <label
              htmlFor="billing_state_code"
              className="block text-sm font-medium"
            >
              Billing state
            </label>
            <select
              id="billing_state_code"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("billing_state_code")}
            >
              <option value="">Select state</option>
              {states.map((st) => (
                <option key={st.code} value={st.code}>
                  {st.code} — {st.name}
                </option>
              ))}
            </select>
            {errors.billing_state_code && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.billing_state_code.message}
              </p>
            )}
          </div>
          <div>
            <label
              htmlFor="billing_pincode"
              className="block text-sm font-medium"
            >
              Billing pincode
            </label>
            <input
              id="billing_pincode"
              type="text"
              maxLength={6}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              {...register("billing_pincode")}
            />
            {errors.billing_pincode && (
              <p role="alert" className="mt-1 text-sm text-destructive">
                {errors.billing_pincode.message}
              </p>
            )}
          </div>
        </div>
      </fieldset>

      {!compact && (
        <>
          <fieldset className="space-y-3 rounded-md border border-border p-3">
            <div className="flex items-center justify-between">
              <legend className="px-1 text-sm font-semibold">
                Shipping address
              </legend>
              <button
                type="button"
                onClick={copyBillingToShipping}
                className="min-h-11 text-xs"
              >
                Copy billing address
              </button>
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="shipping_address_line1"
                  className="block text-sm font-medium"
                >
                  Address line 1
                </label>
                <input
                  id="shipping_address_line1"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("shipping_address_line1")}
                />
              </div>
              <div>
                <label
                  htmlFor="shipping_city"
                  className="block text-sm font-medium"
                >
                  City
                </label>
                <input
                  id="shipping_city"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("shipping_city")}
                />
              </div>
              <div>
                <label
                  htmlFor="shipping_state_code"
                  className="block text-sm font-medium"
                >
                  Shipping state
                </label>
                <select
                  id="shipping_state_code"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("shipping_state_code")}
                >
                  <option value="">Select state</option>
                  {states.map((st) => (
                    <option key={st.code} value={st.code}>
                      {st.code} — {st.name}
                    </option>
                  ))}
                </select>
                {errors.shipping_state_code && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.shipping_state_code.message}
                  </p>
                )}
              </div>
              <div>
                <label
                  htmlFor="shipping_pincode"
                  className="block text-sm font-medium"
                >
                  Shipping pincode
                </label>
                <input
                  id="shipping_pincode"
                  type="text"
                  maxLength={6}
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("shipping_pincode")}
                />
                {errors.shipping_pincode && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.shipping_pincode.message}
                  </p>
                )}
              </div>
            </div>
          </fieldset>

          <div className="grid gap-4 sm:grid-cols-4">
            <div>
              <label htmlFor="credit_days" className="block text-sm font-medium">
                Credit days
              </label>
              <input
                id="credit_days"
                type="number"
                min={0}
                placeholder="0"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("credit_days", {
                  setValueAs: (v: unknown) => {
                    const s = String(v ?? "").trim();
                    if (s === "") return undefined;
                    return /^\d+$/.test(s) ? parseInt(s, 10) : -1;
                  },
                })}
              />
              {errors.credit_days && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.credit_days.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor="credit_limit"
                className="block text-sm font-medium"
              >
                Credit limit (₹)
              </label>
              <input
                id="credit_limit"
                type="text"
                inputMode="decimal"
                placeholder="0.00"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("credit_limit")}
              />
              {errors.credit_limit && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.credit_limit.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor="party_price_list"
                className="block text-sm font-medium"
              >
                Price list
              </label>
              <select
                id="party_price_list"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("price_list_id")}
              >
                <option value="">Default price list</option>
                {(priceListsQuery.data ?? [])
                  .filter((list) => list.is_active)
                  .map((list) => (
                    <option key={list.id} value={list.id}>
                      {list.name}
                    </option>
                  ))}
              </select>
            </div>
            <div className="flex items-center gap-2">
              <input
                id="party_reminder_opt_out"
                type="checkbox"
                checked={reminderOptOut}
                onChange={(e) => setReminderOptOutEdit(e.target.checked)}
              />
              <label htmlFor="party_reminder_opt_out" className="text-sm">
                Opt out of payment reminders
              </label>
            </div>
            <div>
              <label
                htmlFor="opening_balance"
                className="block text-sm font-medium"
              >
                Opening balance (₹)
              </label>
              <input
                id="opening_balance"
                type="text"
                inputMode="decimal"
                placeholder="0.00"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("opening_balance")}
              />
              {errors.opening_balance && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {errors.opening_balance.message}
                </p>
              )}
            </div>
            <div>
              <label
                htmlFor="opening_balance_type"
                className="block text-sm font-medium"
              >
                Balance type
              </label>
              <select
                id="opening_balance_type"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                {...register("opening_balance_type")}
              >
                <option value="dr">Dr (Receivable)</option>
                <option value="cr">Cr (Payable)</option>
              </select>
            </div>
          </div>
        </>
      )}

      <div className="flex justify-end gap-2 pt-2">
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="min-h-11 min-w-11"
          >
            Cancel
          </button>
        )}
        <button
          type="submit"
          disabled={
            isSubmitting || createParty.isPending || updateParty.isPending
          }
          className="min-h-11 min-w-11 bg-primary text-primary-foreground"
        >
          {isSubmitting || createParty.isPending || updateParty.isPending
            ? "Saving…"
            : initialParty
              ? "Save changes"
              : "Save party"}
        </button>
      </div>
    </form>
  );
}
