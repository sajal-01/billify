// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState, type ChangeEvent } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useBusinessSettings,
  useStates,
  useUpdateBusinessProfile,
  useUpdateDocumentSeriesPrefixes,
  useUploadBusinessLogo,
} from "@/features/setup/api/setup-api";
import {
  useNegativeStockPolicy,
  useSetNegativeStockPolicy,
} from "@/features/inventory/api/inventory-api";
import {
  businessProfileSchema,
  type BusinessProfileValues,
} from "@/features/setup/schemas/setup-schema";

function optNull(v: string | undefined): string | null {
  const t = (v ?? "").trim();
  return t.length > 0 ? t : null;
}

export function SettingsPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const settingsQuery = useBusinessSettings(scope);
  const statesQuery = useStates();
  const updateProfile = useUpdateBusinessProfile(scope);
  const uploadLogo = useUploadBusinessLogo(scope);
  const updateSeries = useUpdateDocumentSeriesPrefixes(scope);
  const negStockPolicy = useNegativeStockPolicy(scope);
  const setNegStockPolicy = useSetNegativeStockPolicy(scope);

  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [seriesDraft, setSeriesDraft] = useState<Record<string, string>>({});

  const {
    register,
    handleSubmit,
    reset,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<BusinessProfileValues>({
    resolver: zodResolver(businessProfileSchema),
  });

  useEffect(() => {
    if (!settingsQuery.data) return;
    const p = settingsQuery.data.profile;
    reset({
      legal_name: p.legal_name,
      trade_name: p.trade_name ?? "",
      registration_type:
        p.registration_type === "composition" ||
        p.registration_type === "unregistered"
          ? p.registration_type
          : "regular",
      gstin: p.gstin ?? "",
      pan: p.pan ?? "",
      address_line1: p.address_line1 ?? "",
      address_line2: p.address_line2 ?? "",
      city: p.city ?? "",
      state_code: p.state_code ?? "27",
      pincode: p.pincode ?? "",
      phone: p.phone ?? "",
      email: p.email ?? "",
      bank_name: p.bank_name ?? "",
      bank_account_no: p.bank_account_no ?? "",
      bank_ifsc: p.bank_ifsc ?? "",
      bank_branch: p.bank_branch ?? "",
      bank_upi_id: p.bank_upi_id ?? "",
      invoice_terms: p.invoice_terms ?? "",
      invoice_footer: p.invoice_footer ?? "",
    });
  }, [settingsQuery.data, reset]);

  async function onSaveProfile(data: BusinessProfileValues) {
    if (!settingsQuery.data) return;
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await updateProfile.mutateAsync({
        id: settingsQuery.data.profile.id,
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
      });
      setStatusMessage("Business profile saved.");
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        setErrorMessage(err.message);
        if (err.fields) {
          for (const [field, msg] of Object.entries(err.fields)) {
            setError(field as keyof BusinessProfileValues, {
              type: "server",
              message: msg,
            });
          }
        }
      } else {
        setErrorMessage("Unable to save business profile.");
      }
    }
  }

  async function onLogoChange(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const buf = await file.arrayBuffer();
      await uploadLogo.mutateAsync(Array.from(new Uint8Array(buf)));
      setStatusMessage("Business logo updated.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError ? err.message : "Unable to upload logo.",
      );
    }
  }

  async function onSaveSeries() {
    if (!settingsQuery.data) return;
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await updateSeries.mutateAsync(
        settingsQuery.data.document_series.map((s) => ({
          id: s.id,
          prefix: seriesDraft[s.id] ?? s.prefix,
        })),
      );
      setStatusMessage("Document numbering prefixes updated.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError
          ? err.message
          : "Unable to update numbering prefixes.",
      );
    }
  }

  return (
    <section aria-label={t("navigation.settings")} className="max-w-3xl space-y-6">
      <h1>{t("navigation.settings")}</h1>
      <Link to="/settings/data-backup" className="text-sm font-medium underline">
        {t("navigation.dataBackup")}
      </Link>

      {statusMessage && (
        <p role="status" className="rounded-md border border-success p-3 text-sm text-success">
          {statusMessage}
        </p>
      )}
      {errorMessage && (
        <p role="alert" className="rounded-md border border-destructive p-3 text-sm text-destructive">
          {errorMessage}
        </p>
      )}

      {!scope ? (
        <p className="text-sm text-muted-foreground">
          Complete business setup to manage business settings.
        </p>
      ) : settingsQuery.isPending ? (
        <p role="status">Loading business settings…</p>
      ) : settingsQuery.isError ? (
        <div role="alert">
          <p>Unable to load business settings.</p>
          <button
            type="button"
            onClick={() => {
              void settingsQuery.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : (
        <>
          <section className="diagnostic space-y-4" aria-label="Business logo">
            <h2>Business logo</h2>
            {settingsQuery.data.profile.logo_data_url && (
              <img
                src={settingsQuery.data.profile.logo_data_url}
                alt="Business logo"
                className="h-16 w-auto rounded border border-border object-contain"
              />
            )}
            <div>
              <label htmlFor="logo_upload" className="block text-sm font-medium">
                Upload PNG, JPEG, or WebP (max 2 MB)
              </label>
              <input
                id="logo_upload"
                type="file"
                accept="image/png,image/jpeg,image/webp"
                onChange={(e) => {
                  void onLogoChange(e);
                }}
                className="mt-1 min-h-[44px]"
              />
            </div>
          </section>

          <form
            onSubmit={(e) => {
              void handleSubmit(onSaveProfile)(e);
            }}
            noValidate
            className="diagnostic space-y-4"
          >
            <h2>Business profile &amp; invoice defaults</h2>
            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="settings_legal_name" className="block text-sm font-medium">
                  Legal name *
                </label>
                <input
                  id="settings_legal_name"
                  type="text"
                  className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("legal_name")}
                />
                {errors.legal_name && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.legal_name.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="settings_trade_name" className="block text-sm font-medium">
                  Trade name
                </label>
                <input
                  id="settings_trade_name"
                  type="text"
                  className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("trade_name")}
                />
              </div>
              <div>
                <label htmlFor="settings_reg_type" className="block text-sm font-medium">
                  Registration type *
                </label>
                <select
                  id="settings_reg_type"
                  className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("registration_type")}
                >
                  <option value="regular">Regular</option>
                  <option value="composition">Composition</option>
                  <option value="unregistered">Unregistered</option>
                </select>
              </div>
              <div>
                <label htmlFor="settings_state_code" className="block text-sm font-medium">
                  State *
                </label>
                <select
                  id="settings_state_code"
                  className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("state_code")}
                >
                  {(statesQuery.data ?? []).map((st) => (
                    <option key={st.code} value={st.code}>
                      {st.code} — {st.name}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label htmlFor="settings_gstin" className="block text-sm font-medium">
                  GSTIN
                </label>
                <input
                  id="settings_gstin"
                  type="text"
                  maxLength={15}
                  className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                  {...register("gstin")}
                />
                {errors.gstin && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.gstin.message}
                  </p>
                )}
              </div>
              <div>
                <label htmlFor="settings_pan" className="block text-sm font-medium">
                  PAN
                </label>
                <input
                  id="settings_pan"
                  type="text"
                  maxLength={10}
                  className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                  {...register("pan")}
                />
                {errors.pan && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.pan.message}
                  </p>
                )}
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label htmlFor="settings_invoice_terms" className="block text-sm font-medium">
                  Invoice terms
                </label>
                <textarea
                  id="settings_invoice_terms"
                  rows={2}
                  className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("invoice_terms")}
                />
              </div>
              <div>
                <label htmlFor="settings_invoice_footer" className="block text-sm font-medium">
                  Invoice footer
                </label>
                <textarea
                  id="settings_invoice_footer"
                  rows={2}
                  className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("invoice_footer")}
                />
              </div>
            </div>

            <button
              type="submit"
              disabled={isSubmitting || updateProfile.isPending}
              className="min-h-[44px] min-w-[44px] bg-primary text-primary-foreground"
            >
              {isSubmitting || updateProfile.isPending ? "Saving…" : "Save business profile"}
            </button>
          </form>

          <section className="diagnostic space-y-4" aria-label="Document numbering prefixes">
            <h2>Document numbering prefixes</h2>
            <div className="grid gap-3 sm:grid-cols-3">
              {settingsQuery.data.document_series.map((series) => (
                <div key={series.id}>
                  <label htmlFor={`series_${series.id}`} className="block text-sm font-medium">
                    {series.doc_type.replace(/_/g, " ")} (next: {series.next_number})
                  </label>
                  <input
                    id={`series_${series.id}`}
                    type="text"
                    value={seriesDraft[series.id] ?? series.prefix}
                    onChange={(e) =>
                      setSeriesDraft((prev) => ({
                        ...prev,
                        [series.id]: e.target.value,
                      }))
                    }
                    className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
                  />
                </div>
              ))}
            </div>
            <button
              type="button"
              onClick={() => {
                void onSaveSeries();
              }}
              disabled={updateSeries.isPending}
              className="min-h-[44px] min-w-[44px] bg-primary text-primary-foreground"
            >
              {updateSeries.isPending ? "Saving…" : "Save numbering prefixes"}
            </button>
          </section>

          <section className="diagnostic space-y-3" aria-label="Inventory settings">
            <h2>Inventory &amp; negative stock policy</h2>
            <p className="m-0 text-sm text-muted-foreground">
              Choose how Billify handles outward sales or stock adjustments when an
              item&apos;s on-hand quantity would go below zero.
            </p>
            <div className="max-w-sm">
              <label htmlFor="settings_neg_stock_policy" className="block text-sm font-medium">
                Negative stock policy
              </label>
              <select
                id="settings_neg_stock_policy"
                value={negStockPolicy.data?.policy ?? "warn"}
                disabled={negStockPolicy.isPending || setNegStockPolicy.isPending}
                onChange={(e) => {
                  const val = e.target.value;
                  setStatusMessage(null);
                  setErrorMessage(null);
                  void setNegStockPolicy
                    .mutateAsync(val)
                    .then(() => setStatusMessage(`Negative stock policy saved (${val}).`))
                    .catch((err: unknown) =>
                      setErrorMessage(
                        err instanceof IpcError
                          ? err.message
                          : "Unable to save negative stock policy.",
                      ),
                    );
                }}
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2"
              >
                <option value="block">Block (prevent negative stock)</option>
                <option value="warn">Warn (allow with alert)</option>
                <option value="allow">Allow (no alert)</option>
              </select>
            </div>
          </section>
        </>
      )}
    </section>
  );
}
