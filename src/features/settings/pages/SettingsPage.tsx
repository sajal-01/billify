// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { LayoutDefaultSetting } from "@/features/documents/LayoutDefaultSetting";
import { Save } from "lucide-react";
import { useEffect, useMemo, useState, type ChangeEvent } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { AppThemeSettings } from "@/features/settings/components/AppThemeSettings";
import { AboutSection } from "@/features/settings/components/AboutSection";
import { BusinessBrandingSettings } from "@/features/settings/components/BusinessBrandingSettings";
import { DataBackupSection } from "./DataBackupPage";
import { AgentPolicySection } from "@/features/settings/components/AgentPolicySection";
import { GstinProviderSection } from "@/features/settings/components/GstinProviderSection";
import { DeveloperSection } from "@/features/edition/DeveloperSection";
import { NotificationSettingsSection } from "@/features/notifications/NotificationSettingsSection";
import { UpdatesSection } from "@/features/updates/components/UpdatesSection";
import {
  ApprovalsSection,
  AuditLogSection,
  UsersSection,
} from "@/features/settings/components/B11Sections";
import { useBusinessBrandingStore } from "@/stores/business-branding-store";
import { ColorWheelPicker, PhoneInput } from "@/components";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  normalizeInvoiceDesignTemplate,
  useBusinessSettings,
  useInvoiceTemplatePreference,
  useRemoveBusinessLogo,
  useRemoveBusinessSignature,
  useSaveTemplateDesignSettings,
  useSetInvoiceTemplatePreference,
  useStates,
  useTemplateDesignSettings,
  useUpdateBusinessProfile,
  useUpdateDocumentSeriesPrefixes,
  useUploadBusinessLogo,
  useUploadBusinessSignature,
  type InvoiceDesignTemplate,
} from "@/features/setup/api/setup-api";
import {
  parseSavedPresets,
  TEMPLATE_CATALOG,
  type SavedTemplatePresets,
} from "@/features/sales/pdf/template-model";
import { InvoiceTemplateGallery } from "@/features/settings/components/InvoiceTemplateGallery";
import {
  useNegativeStockPolicy,
  useSetNegativeStockPolicy,
} from "@/features/inventory/api/inventory-api";
import {
  businessProfileSchema,
  type BusinessProfileValues,
} from "@/features/setup/schemas/setup-schema";
import type { UpdateBusinessProfileInput } from "@/types/generated/bindings";

const scrollSections = new Set([
  "business-profile",
  "data-backup",
  "users",
  "approvals",
  "audit-log",
  "updates",
  "notifications",
  "developer",
  "about",
]);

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
  const [searchParams] = useSearchParams();
  const section = searchParams.get("section");
  const profileReady = settingsQuery.isSuccess;
  useEffect(() => {
    if (!section || !scrollSections.has(section)) return;
    if (section === "business-profile" && !profileReady) return;
    const frame = requestAnimationFrame(() => {
      document.getElementById(section)?.scrollIntoView?.({ block: "start" });
    });
    return () => cancelAnimationFrame(frame);
  }, [section, profileReady]);
  const statesQuery = useStates();
  const updateProfile = useUpdateBusinessProfile(scope);
  const uploadLogo = useUploadBusinessLogo(scope);
  const removeLogo = useRemoveBusinessLogo(scope);
  const uploadSignature = useUploadBusinessSignature(scope);
  const removeSignature = useRemoveBusinessSignature(scope);
  const updateSeries = useUpdateDocumentSeriesPrefixes(scope);
  const negStockPolicy = useNegativeStockPolicy(scope);
  const setNegStockPolicy = useSetNegativeStockPolicy(scope);
  const invoiceTemplateQuery = useInvoiceTemplatePreference(scope);
  const setInvoiceTemplate = useSetInvoiceTemplatePreference(scope);
  const templateDesignQuery = useTemplateDesignSettings(scope);
  const saveTemplateDesign = useSaveTemplateDesignSettings(scope);

  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [seriesDraft, setSeriesDraft] = useState<Record<string, string>>({});

  interface DesignFormDraft {
    accentColor: string;
    website: string;
    bankAccountHolder: string;
    bankAccountType: string;
    countryOfSupply: string;
    defaultChequeNote: string;
    defaultDeclaration: string;
    defaultJurisdiction: string;
    savedPresets: SavedTemplatePresets;
    editingPresetId: InvoiceDesignTemplate;
  }

  const [designOverride, setDesignOverride] = useState<
    Partial<DesignFormDraft>
  >({});

  const baseDesignDraft = useMemo<DesignFormDraft>(() => {
    const td = templateDesignQuery.data;
    return {
      accentColor: normalizeHexColor(td?.accent_color, "#1D4ED8"),
      website: td?.website ?? "",
      bankAccountHolder: td?.bank_account_holder ?? "",
      bankAccountType: td?.bank_account_type ?? "Current",
      countryOfSupply: td?.country_of_supply || "India",
      defaultChequeNote: td?.default_cheque_note ?? "",
      defaultDeclaration:
        td?.default_declaration ||
        "We declare that this invoice shows the actual price of the goods described and that all particulars are true and correct.",
      defaultJurisdiction: td?.default_jurisdiction_text ?? "",
      savedPresets: parseSavedPresets(td?.saved_presets_json),
      editingPresetId: normalizeInvoiceDesignTemplate(
        td?.default_sales_template,
      ),
    };
  }, [templateDesignQuery.data]);

  const accentColor = designOverride.accentColor ?? baseDesignDraft.accentColor;
  const website = designOverride.website ?? baseDesignDraft.website;
  const bankAccountHolder =
    designOverride.bankAccountHolder ?? baseDesignDraft.bankAccountHolder;
  const bankAccountType =
    designOverride.bankAccountType ?? baseDesignDraft.bankAccountType;
  const countryOfSupply =
    designOverride.countryOfSupply ?? baseDesignDraft.countryOfSupply;
  const defaultChequeNote =
    designOverride.defaultChequeNote ?? baseDesignDraft.defaultChequeNote;
  const defaultDeclaration =
    designOverride.defaultDeclaration ?? baseDesignDraft.defaultDeclaration;
  const defaultJurisdiction =
    designOverride.defaultJurisdiction ?? baseDesignDraft.defaultJurisdiction;
  const savedPresets =
    designOverride.savedPresets ?? baseDesignDraft.savedPresets;
  const editingPresetId =
    designOverride.editingPresetId ?? baseDesignDraft.editingPresetId;

  const setAccentColor = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, accentColor: val }));
  const setWebsite = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, website: val }));
  const setBankAccountHolder = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, bankAccountHolder: val }));
  const setBankAccountType = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, bankAccountType: val }));
  const setCountryOfSupply = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, countryOfSupply: val }));
  const setDefaultChequeNote = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, defaultChequeNote: val }));
  const setDefaultDeclaration = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, defaultDeclaration: val }));
  const setDefaultJurisdiction = (val: string) =>
    setDesignOverride((prev) => ({ ...prev, defaultJurisdiction: val }));
  const setEditingPresetId = (val: InvoiceDesignTemplate) =>
    setDesignOverride((prev) => ({ ...prev, editingPresetId: val }));
  const setSavedPresets = (
    updater: (prev: SavedTemplatePresets) => SavedTemplatePresets,
  ) =>
    setDesignOverride((prev) => ({
      ...prev,
      savedPresets: updater(prev.savedPresets ?? baseDesignDraft.savedPresets),
    }));

  const {
    register,
    control,
    handleSubmit,
    reset,
    setValue,
    trigger,
    setError,
    formState: { errors, isSubmitting },
  } = useForm<BusinessProfileValues>({
    resolver: zodResolver(businessProfileSchema),
  });
  const watchedPhone = useWatch({ control, name: "phone" }) ?? "";

  useEffect(() => {
    if (!settingsQuery.data) return;
    const p = settingsQuery.data.profile;
    const turnover = p.turnover_10cr_or_more ?? false;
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
      einvoice_applicable: p.einvoice_applicable,
      turnover_10cr_or_more: turnover,
      hsn_min_digits: p.hsn_min_digits ?? 4,
    });
  }, [settingsQuery.data, reset]);

  const selectedDefaultTemplate = normalizeInvoiceDesignTemplate(
    invoiceTemplateQuery.data?.template_id ??
      templateDesignQuery.data?.default_sales_template,
  );

  async function onSaveProfile(data: BusinessProfileValues) {
    if (!settingsQuery.data) return;
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const payload: UpdateBusinessProfileInput = {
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
        einvoice_applicable: data.einvoice_applicable,
        turnover_10cr_or_more: data.turnover_10cr_or_more,
        hsn_min_digits: data.hsn_min_digits,
      };
      await updateProfile.mutateAsync(payload);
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
    } finally {
      event.target.value = "";
    }
  }

  async function onRemoveLogo() {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await removeLogo.mutateAsync();
      setStatusMessage("Default business logo removed.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError ? err.message : "Unable to remove logo.",
      );
    }
  }

  async function onSignatureChange(file: File) {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const buf = await file.arrayBuffer();
      await uploadSignature.mutateAsync(Array.from(new Uint8Array(buf)));
      if (businessId)
        useBusinessBrandingStore
          .getState()
          .update(businessId, { signatureMode: "image" });
      setStatusMessage("Default authorized signature updated.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError ? err.message : "Unable to upload signature.",
      );
    }
  }

  async function onRemoveSignature() {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await removeSignature.mutateAsync();
      if (businessId)
        useBusinessBrandingStore
          .getState()
          .update(businessId, { signatureMode: "text" });
      setStatusMessage("Default authorized signature removed.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError ? err.message : "Unable to remove signature.",
      );
    }
  }

  async function onSaveTemplateDesign(
    overrideTemplateId?: InvoiceDesignTemplate,
  ) {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await saveTemplateDesign.mutateAsync({
        default_sales_template: overrideTemplateId ?? selectedDefaultTemplate,
        accent_color: normalizeHexColor(accentColor, "#1D4ED8"),
        website: optNull(website),
        bank_account_holder: optNull(bankAccountHolder),
        bank_account_type: optNull(bankAccountType),
        country_of_supply: optNull(countryOfSupply) ?? "India",
        default_declaration: optNull(defaultDeclaration),
        default_jurisdiction_text: optNull(defaultJurisdiction),
        default_cheque_note: optNull(defaultChequeNote),
        saved_presets_json: JSON.stringify(savedPresets),
      });
      setStatusMessage(
        "Dynamic invoice template design, accent color, and defaults saved.",
      );
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError
          ? err.message
          : "Unable to save template design settings.",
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

  const activePreset = savedPresets[editingPresetId] ?? {};
  function updatePresetField<K extends keyof typeof activePreset>(
    key: K,
    val: (typeof activePreset)[K],
  ) {
    setSavedPresets((prev) => ({
      ...prev,
      [editingPresetId]: {
        ...(prev[editingPresetId] ?? {}),
        [key]: val,
      },
    }));
  }

  return (
    <section
      aria-label={t("navigation.settings")}
      className="max-w-5xl space-y-6"
    >
      <h1>{t("navigation.settings")}</h1>

      {statusMessage && (
        <p
          role="status"
          className="rounded-md border border-success p-3 text-sm text-success"
        >
          {statusMessage}
        </p>
      )}
      {errorMessage && (
        <p
          role="alert"
          className="rounded-md border border-destructive p-3 text-sm text-destructive"
        >
          {errorMessage}
        </p>
      )}

      <AppThemeSettings />

      <UpdatesSection />
      <NotificationSettingsSection />
      {__BILLIFY_DEV__ ? <DeveloperSection /> : null}
      <AboutSection />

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
          <LayoutDefaultSetting
            key={`layout-${businessId}`}
            owner={{ business: settingsQuery.data.profile.id }}
          />
          <BusinessBrandingSettings
            key={`branding-${settingsQuery.data.profile.id}`}
            businessId={settingsQuery.data.profile.id}
            name={
              settingsQuery.data.profile.trade_name?.trim() ||
              settingsQuery.data.profile.legal_name
            }
            logoUrl={settingsQuery.data.profile.logo_data_url}
            signatureUrl={templateDesignQuery.data?.signature_data_url}
            logoBusy={uploadLogo.isPending || removeLogo.isPending}
            signatureBusy={
              uploadSignature.isPending || removeSignature.isPending
            }
            onLogoUpload={(event) => void onLogoChange(event)}
            onSignatureUpload={(event) => void onSignatureChange(event)}
            onLogoRemove={() => void onRemoveLogo()}
            onSignatureRemove={() => void onRemoveSignature()}
          />

          {/* Business Profile & Invoice Defaults */}
          <form
            id="business-profile"
            onSubmit={(e) => {
              void handleSubmit(onSaveProfile)(e);
            }}
            noValidate
            className="diagnostic space-y-4"
          >
            <h2>Business profile &amp; invoice defaults</h2>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
              <div>
                <label
                  htmlFor="settings_legal_name"
                  className="block text-sm font-medium"
                >
                  Legal name *
                </label>
                <input
                  id="settings_legal_name"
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
                <label
                  htmlFor="settings_trade_name"
                  className="block text-sm font-medium"
                >
                  Trade name
                </label>
                <input
                  id="settings_trade_name"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("trade_name")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_reg_type"
                  className="block text-sm font-medium"
                >
                  Registration type *
                </label>
                <select
                  id="settings_reg_type"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("registration_type")}
                >
                  <option value="regular">Regular</option>
                  <option value="composition">Composition</option>
                  <option value="unregistered">Unregistered</option>
                </select>
              </div>
              <div>
                <label
                  htmlFor="settings_state_code"
                  className="block text-sm font-medium"
                >
                  State *
                </label>
                <select
                  id="settings_state_code"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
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
                <label
                  htmlFor="settings_gstin"
                  className="block text-sm font-medium"
                >
                  GSTIN
                </label>
                <input
                  id="settings_gstin"
                  type="text"
                  maxLength={15}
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
                <label
                  htmlFor="settings_pan"
                  className="block text-sm font-medium"
                >
                  PAN
                </label>
                <input
                  id="settings_pan"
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
                id="settings_phone"
                value={watchedPhone}
                onChange={(next) =>
                  setValue("phone", next, { shouldDirty: true })
                }
                onBlur={() => void trigger("phone")}
                error={errors.phone?.message}
              />
              <div>
                <label
                  htmlFor="settings_email"
                  className="block text-sm font-medium"
                >
                  Email
                </label>
                <input
                  id="settings_email"
                  type="email"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("email")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_address1"
                  className="block text-sm font-medium"
                >
                  Address line 1
                </label>
                <input
                  id="settings_address1"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("address_line1")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_address2"
                  className="block text-sm font-medium"
                >
                  Address line 2
                </label>
                <input
                  id="settings_address2"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("address_line2")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_city"
                  className="block text-sm font-medium"
                >
                  City
                </label>
                <input
                  id="settings_city"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("city")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_pincode"
                  className="block text-sm font-medium"
                >
                  Pincode
                </label>
                <input
                  id="settings_pincode"
                  type="text"
                  maxLength={6}
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("pincode")}
                />
              </div>
            </div>

            <div className="grid gap-4 border-t border-border pt-3 sm:grid-cols-2 lg:grid-cols-5">
              <div>
                <label
                  htmlFor="settings_bank_name"
                  className="block text-sm font-medium"
                >
                  Bank name
                </label>
                <input
                  id="settings_bank_name"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_name")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_bank_ac"
                  className="block text-sm font-medium"
                >
                  Bank account #
                </label>
                <input
                  id="settings_bank_ac"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_account_no")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_bank_ifsc"
                  className="block text-sm font-medium"
                >
                  IFSC
                </label>
                <input
                  id="settings_bank_ifsc"
                  type="text"
                  maxLength={11}
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 uppercase"
                  {...register("bank_ifsc")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_bank_branch"
                  className="block text-sm font-medium"
                >
                  Branch
                </label>
                <input
                  id="settings_bank_branch"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_branch")}
                />
              </div>
              <div>
                <label
                  htmlFor="settings_bank_upi"
                  className="block text-sm font-medium"
                >
                  UPI ID (VPA)
                </label>
                <input
                  id="settings_bank_upi"
                  type="text"
                  className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("bank_upi_id")}
                />
              </div>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div>
                <label
                  htmlFor="settings_invoice_terms"
                  className="block text-sm font-medium"
                >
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
                <label
                  htmlFor="settings_invoice_footer"
                  className="block text-sm font-medium"
                >
                  Invoice footer
                </label>
                <textarea
                  id="settings_invoice_footer"
                  rows={2}
                  className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2"
                  {...register("invoice_footer")}
                />
              </div>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" {...register("einvoice_applicable")} />
                Annual turnover is above the e-invoice threshold (show the
                “E-invoice may apply” hint)
              </label>
              <label className="flex items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  {...register("turnover_10cr_or_more")}
                />
                Aggregate annual turnover (AATO) is ₹10 crore or more — enables
                the 30-day IRN reporting tracker on Sales → IRN pending
              </label>
              <div>
                <label
                  htmlFor="settings_hsn_min_digits"
                  className="block text-sm font-medium"
                >
                  HSN/SAC minimum digits
                </label>
                <input
                  id="settings_hsn_min_digits"
                  type="number"
                  min={4}
                  max={8}
                  className="mt-1 w-24 rounded-md border border-input bg-background px-3 py-2"
                  {...register("hsn_min_digits", { valueAsNumber: true })}
                />
                <p className="mt-1 text-xs text-muted-foreground">
                  The HSN/SAC finder hides codes shorter than this.
                </p>
                {errors.hsn_min_digits && (
                  <p role="alert" className="mt-1 text-sm text-destructive">
                    {errors.hsn_min_digits.message}
                  </p>
                )}
              </div>
            </div>

            <PageActions>
              <Button
                aria-busy={isSubmitting || updateProfile.isPending}
                type="submit"
                disabled={isSubmitting || updateProfile.isPending}
                className="min-h-11 min-w-11"
              >
                <Save aria-hidden="true" className="size-4" />
                {isSubmitting || updateProfile.isPending
                  ? "Saving…"
                  : "Save business profile"}
              </Button>
            </PageActions>
          </form>

          {/* Dynamic Accent Color Wheel & Template Selection */}
          <section
            className="diagnostic space-y-5"
            aria-label="Invoice accent color and dynamic templates"
          >
            <div className="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
              <div className="space-y-3">
                <h2 className="m-0">Invoice accent colour</h2>
                <ColorWheelPicker
                  compact
                  value={accentColor}
                  onChange={setAccentColor}
                />
              </div>
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <div>
                  <label
                    htmlFor="tpl_bank_account_holder"
                    className="block text-sm font-medium"
                  >
                    Bank account holder name
                  </label>
                  <input
                    id="tpl_bank_account_holder"
                    type="text"
                    value={bankAccountHolder}
                    onChange={(e) => setBankAccountHolder(e.target.value)}
                    placeholder="Account holder name"
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  />
                </div>
                <div>
                  <label
                    htmlFor="tpl_bank_account_type"
                    className="block text-sm font-medium"
                  >
                    Bank account type
                  </label>
                  <select
                    id="tpl_bank_account_type"
                    value={bankAccountType}
                    onChange={(e) => setBankAccountType(e.target.value)}
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  >
                    <option value="Current">Current</option>
                    <option value="Savings">Savings</option>
                    <option value="Overdraft">Overdraft / CC</option>
                  </select>
                </div>
                <div>
                  <label
                    htmlFor="tpl_country_of_supply"
                    className="block text-sm font-medium"
                  >
                    Country of supply
                  </label>
                  <input
                    id="tpl_country_of_supply"
                    type="text"
                    value={countryOfSupply}
                    onChange={(e) => setCountryOfSupply(e.target.value)}
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  />
                </div>
                <div>
                  <label
                    htmlFor="tpl_website"
                    className="block text-sm font-medium"
                  >
                    Business website
                  </label>
                  <input
                    id="tpl_website"
                    type="text"
                    value={website}
                    onChange={(e) => setWebsite(e.target.value)}
                    placeholder="https://company.in"
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  />
                </div>
                <div className="sm:col-span-2">
                  <label
                    htmlFor="tpl_cheque_note"
                    className="block text-sm font-medium"
                  >
                    Default cheque / payment favor note
                  </label>
                  <input
                    id="tpl_cheque_note"
                    type="text"
                    value={defaultChequeNote}
                    onChange={(e) => setDefaultChequeNote(e.target.value)}
                    placeholder='e.g. Please make cheques in favor of "Company Name"'
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  />
                </div>
                <div className="sm:col-span-2">
                  <label
                    htmlFor="tpl_jurisdiction"
                    className="block text-sm font-medium"
                  >
                    Default jurisdiction
                  </label>
                  <textarea
                    id="tpl_jurisdiction"
                    rows={2}
                    value={defaultJurisdiction}
                    onChange={(e) => setDefaultJurisdiction(e.target.value)}
                    className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  />
                </div>
                <div className="sm:col-span-2">
                  <label
                    htmlFor="tpl_declaration"
                    className="block text-sm font-medium"
                  >
                    Default tax invoice declaration
                  </label>
                  <textarea
                    id="tpl_declaration"
                    rows={2}
                    value={defaultDeclaration}
                    onChange={(e) => setDefaultDeclaration(e.target.value)}
                    className="mt-1 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                  />
                </div>
              </div>
            </div>

            <div className="border-t border-border pt-4">
              <h2 className="m-0">Available Invoice Templates</h2>
              <p className="mt-1 mb-3 text-sm text-muted-foreground">
                Select the default template used for Tax Invoices (specialized
                documents such as Quotations, Proforma Invoices, Delivery
                Challans, and Purchase Orders automatically match their
                dedicated template).
              </p>

              <InvoiceTemplateGallery
                selectedTemplate={selectedDefaultTemplate}
                accentColor={accentColor}
                selectionDisabled={
                  invoiceTemplateQuery.isPending || setInvoiceTemplate.isPending
                }
                onSelectDefault={async (template) => {
                  setStatusMessage(null);
                  setErrorMessage(null);
                  try {
                    await setInvoiceTemplate.mutateAsync(template.id);
                    setEditingPresetId(template.id);
                    setStatusMessage(
                      `Default sales invoice template set to ${template.name}.`,
                    );
                    return true;
                  } catch (err) {
                    setErrorMessage(
                      err instanceof IpcError
                        ? err.message
                        : "Unable to save sales invoice template.",
                    );
                    return false;
                  }
                }}
              />
            </div>

            {/* Per-Template Dynamic Design Customizer */}
            <div className="space-y-3 rounded-lg border border-border bg-muted/30 p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h3 className="m-0 text-sm font-semibold">
                    Customize &amp; save dynamic template defaults
                  </h3>
                  <p className="m-0 text-xs text-muted-foreground">
                    Save per-template custom titles, colour overrides, and
                    default terms/notes.
                  </p>
                </div>
                <select
                  aria-label="Template preset to customize"
                  value={editingPresetId}
                  onChange={(e) =>
                    setEditingPresetId(
                      normalizeInvoiceDesignTemplate(e.target.value),
                    )
                  }
                  className="min-h-10 max-w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm"
                >
                  {TEMPLATE_CATALOG.map((tpl) => (
                    <option key={tpl.id} value={tpl.id}>
                      {tpl.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="grid gap-3 sm:grid-cols-2">
                <div>
                  <label
                    htmlFor="preset_title"
                    className="block text-xs font-medium"
                  >
                    Custom document title override
                  </label>
                  <input
                    id="preset_title"
                    type="text"
                    value={activePreset.document_title ?? ""}
                    onChange={(e) =>
                      updatePresetField("document_title", e.target.value)
                    }
                    placeholder="Leave blank for automatic title"
                    className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm"
                  />
                </div>
                <div>
                  <label
                    htmlFor="preset_cheque"
                    className="block text-xs font-medium"
                  >
                    Default cheque / remittance note
                  </label>
                  <input
                    id="preset_cheque"
                    type="text"
                    value={activePreset.cheque_favor_note ?? ""}
                    onChange={(e) =>
                      updatePresetField("cheque_favor_note", e.target.value)
                    }
                    placeholder="e.g. Please quote invoice number when remitting"
                    className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm"
                  />
                </div>
                <div>
                  <label
                    htmlFor="preset_terms"
                    className="block text-xs font-medium"
                  >
                    Template-specific terms &amp; conditions
                  </label>
                  <textarea
                    id="preset_terms"
                    rows={2}
                    value={activePreset.terms_text ?? ""}
                    onChange={(e) =>
                      updatePresetField("terms_text", e.target.value)
                    }
                    placeholder="Optional per-template terms"
                    className="mt-1 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm"
                  />
                </div>
                <div>
                  <label
                    htmlFor="preset_notes"
                    className="block text-xs font-medium"
                  >
                    Template-specific additional notes
                  </label>
                  <textarea
                    id="preset_notes"
                    rows={2}
                    value={activePreset.additional_notes ?? ""}
                    onChange={(e) =>
                      updatePresetField("additional_notes", e.target.value)
                    }
                    placeholder="Optional per-template notes"
                    className="mt-1 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm"
                  />
                </div>
              </div>

              <div className="flex flex-wrap gap-4 text-xs">
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={Boolean(activePreset.hide_bank_details)}
                    onChange={(e) =>
                      updatePresetField("hide_bank_details", e.target.checked)
                    }
                  />
                  Hide bank details by default on this template
                </label>
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={Boolean(activePreset.hide_upi_details)}
                    onChange={(e) =>
                      updatePresetField("hide_upi_details", e.target.checked)
                    }
                  />
                  Hide UPI QR by default on this template
                </label>
              </div>
            </div>

            <PageActions>
              <Button
                type="button"
                disabled={saveTemplateDesign.isPending}
                onClick={() => {
                  void onSaveTemplateDesign();
                }}
                className="h-auto min-h-11 max-w-full whitespace-normal"
              >
                <Save aria-hidden="true" className="size-4" />
                {saveTemplateDesign.isPending
                  ? "Saving template settings…"
                  : "Save template colour & design settings"}
              </Button>
            </PageActions>
          </section>

          {/* Document Numbering Prefixes */}
          <section
            className="diagnostic space-y-4"
            aria-label="Document numbering prefixes"
          >
            <h2>Document numbering prefixes</h2>
            <div className="grid gap-3 sm:grid-cols-3">
              {settingsQuery.data.document_series.map((series) => (
                <div key={series.id}>
                  <label
                    htmlFor={`series_${series.id}`}
                    className="block text-sm font-medium"
                  >
                    {series.doc_type.replace(/_/g, " ")} (next:{" "}
                    {series.next_number})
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
                    className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                  />
                </div>
              ))}
            </div>
            <PageActions>
              <Button
                aria-busy={updateSeries.isPending}
                type="button"
                onClick={() => {
                  void onSaveSeries();
                }}
                disabled={updateSeries.isPending}
                className="min-h-11 min-w-11"
              >
                <Save aria-hidden="true" className="size-4" />
                {updateSeries.isPending ? "Saving…" : "Save numbering prefixes"}
              </Button>
            </PageActions>
          </section>

          <GstinProviderSection />

          {/* Inventory Policy */}
          <section
            className="diagnostic space-y-3"
            aria-label="Inventory settings"
          >
            <div className="flex flex-col items-start gap-0">
              <p className="m-0 text-xl font-semibold text-foreground">
                Inventory &amp; stock
              </p>
              <p className="m-0 text-sm text-muted-foreground">
                Choose how to handle outward sales &amp; stock adjustments when
                an item&apos;s on-hand quantity would go below zero.
              </p>
            </div>
            <div className="flex max-w-prose flex-col items-start pt-4">
              <label
                htmlFor="settings_neg_stock_policy"
                className="font-regular block pb-1 pl-1 text-sm"
              >
                Negative stock policy
              </label>
              <select
                id="settings_neg_stock_policy"
                value={negStockPolicy.data?.policy ?? "warn"}
                disabled={
                  negStockPolicy.isPending || setNegStockPolicy.isPending
                }
                onChange={(e) => {
                  const val = e.target.value;
                  setStatusMessage(null);
                  setErrorMessage(null);
                  void setNegStockPolicy
                    .mutateAsync(val)
                    .then(() =>
                      setStatusMessage(`Negative stock policy saved (${val}).`),
                    )
                    .catch((err: unknown) =>
                      setErrorMessage(
                        err instanceof IpcError
                          ? err.message
                          : "Unable to save negative stock policy.",
                      ),
                    );
                }}
                className="min-h-5 w-fit rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="block">Block (prevent negative stock)</option>
                <option value="warn">Warn (allow with alert)</option>
                <option value="allow">Allow (no alert)</option>
              </select>
            </div>
          </section>
        </>
      )}
      <div id="data-backup">
        <DataBackupSection />
      </div>
      <UsersSection />
      <ApprovalsSection />
      <AgentPolicySection />
      <AuditLogSection />
    </section>
  );
}
