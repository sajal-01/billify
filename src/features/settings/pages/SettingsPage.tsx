// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useState, type ChangeEvent } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { ColorWheelPicker, PhoneInput } from "@/components";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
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
import { MiniTemplateThumbnail } from "@/features/settings/components/TemplateGalleryPreview";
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
    setError,
    formState: { errors, isSubmitting },
  } = useForm<BusinessProfileValues>({
    resolver: zodResolver(businessProfileSchema),
  });
  const watchedPhone = useWatch({ control, name: "phone" }) ?? "";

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

  const selectedDefaultTemplate = normalizeInvoiceDesignTemplate(
    invoiceTemplateQuery.data?.template_id ??
      templateDesignQuery.data?.default_sales_template,
  );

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

  async function onSignatureChange(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const buf = await file.arrayBuffer();
      await uploadSignature.mutateAsync(Array.from(new Uint8Array(buf)));
      setStatusMessage("Default authorized signature updated.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError ? err.message : "Unable to upload signature.",
      );
    } finally {
      event.target.value = "";
    }
  }

  async function onRemoveSignature() {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await removeSignature.mutateAsync();
      setStatusMessage("Default authorized signature removed.");
    } catch (err: unknown) {
      setErrorMessage(
        err instanceof IpcError ? err.message : "Unable to remove signature.",
      );
    }
  }

  async function onSaveTemplateDesign(overrideTemplateId?: InvoiceDesignTemplate) {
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
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1>{t("navigation.settings")}</h1>
        <Link
          to="/settings/data-backup"
          className="text-sm font-medium underline"
        >
          {t("navigation.dataBackup")}
        </Link>
      </div>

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
          {/* Default Logo & Signature Images */}
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            <section
              className="diagnostic space-y-4"
              aria-label="Business logo"
            >
              <h2 className="m-0">Business logo</h2>
              <p className="m-0 text-xs text-muted-foreground">
                Default logo displayed across all invoices, quotations,
                challans, and purchase orders.
              </p>
              {settingsQuery.data.profile.logo_data_url ? (
                <div className="flex flex-wrap items-center gap-3">
                  <img
                    src={settingsQuery.data.profile.logo_data_url}
                    alt="Business logo"
                    className="h-16 w-auto max-w-45 rounded border border-border bg-white object-contain p-1"
                  />
                  <button
                    type="button"
                    disabled={removeLogo.isPending}
                    onClick={() => {
                      void onRemoveLogo();
                    }}
                    className="min-h-10 text-xs text-destructive"
                  >
                    {removeLogo.isPending ? "Removing…" : "Remove default logo"}
                  </button>
                </div>
              ) : (
                <p className="m-0 text-xs italic text-muted-foreground">
                  No default logo uploaded yet.
                </p>
              )}
              <div>
                <label
                  htmlFor="logo_upload"
                  className="block text-sm font-medium"
                >
                  Upload PNG, JPEG, or WebP (max 2 MB)
                </label>
                <input
                  id="logo_upload"
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  onChange={(e) => {
                    void onLogoChange(e);
                  }}
                  className="mt-1 min-h-11 w-full"
                />
              </div>
            </section>

            <section
              className="diagnostic space-y-4"
              aria-label="Default authorized signature"
            >
              <h2 className="m-0">Default authorized signature</h2>
              <p className="m-0 text-xs text-muted-foreground">
                Default signature image placed in the Authorised Signatory
                block of templates.
              </p>
              {templateDesignQuery.data?.signature_data_url ? (
                <div className="flex flex-wrap items-center gap-3">
                  <img
                    src={templateDesignQuery.data.signature_data_url}
                    alt="Authorized signature"
                    className="h-16 w-auto max-w-45 rounded border border-border bg-white object-contain p-1"
                  />
                  <button
                    type="button"
                    disabled={removeSignature.isPending}
                    onClick={() => {
                      void onRemoveSignature();
                    }}
                    className="min-h-10 text-xs text-destructive"
                  >
                    {removeSignature.isPending
                      ? "Removing…"
                      : "Remove default signature"}
                  </button>
                </div>
              ) : (
                <p className="m-0 text-xs italic text-muted-foreground">
                  No default signature uploaded yet.
                </p>
              )}
              <div>
                <label
                  htmlFor="signature_upload"
                  className="block text-sm font-medium"
                >
                  Upload signature image (PNG, JPEG, or WebP, max 2 MB)
                </label>
                <input
                  id="signature_upload"
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  onChange={(e) => {
                    void onSignatureChange(e);
                  }}
                  className="mt-1 min-h-11 w-full"
                />
              </div>
            </section>
          </div>

          {/* Dynamic Accent Color Wheel & Template Selection */}
          <section
            className="diagnostic space-y-5"
            aria-label="Invoice accent color and dynamic templates"
          >
            <div>
              <h2 className="m-0">Invoice accent colour</h2>
              <p className="mt-1 mb-0 text-sm text-muted-foreground">
                Use the colour wheel or presets to customize borders, headers,
                banners, and table highlights dynamically across all document
                templates.
              </p>
            </div>

            <ColorWheelPicker
              value={accentColor}
              onChange={(hex) => setAccentColor(hex)}
            />

            <div className="grid grid-cols-1 gap-4 border-t border-border pt-4 sm:grid-cols-2 lg:grid-cols-3">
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
              <div className="sm:col-span-2 lg:col-span-3">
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

            <div className="border-t border-border pt-4">
              <h2 className="m-0">Default sales invoice template</h2>
              <p className="mt-1 mb-3 text-sm text-muted-foreground">
                Select the default template used for Tax Invoices (specialized
                documents such as Quotations, Proforma Invoices, Delivery
                Challans, and Purchase Orders automatically match their dedicated
                template).
              </p>

              <fieldset className="space-y-3 border-0 p-0">
                <legend className="sr-only">Sales invoice design template</legend>
                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                  {TEMPLATE_CATALOG.map((tpl) => {
                    const selected = selectedDefaultTemplate === tpl.id;
                    return (
                      <label
                        key={tpl.id}
                        htmlFor={`tpl_${tpl.id}`}
                        className={`flex cursor-pointer flex-col justify-between gap-3 rounded-lg border p-3.5 transition-colors ${
                          selected
                            ? "border-primary bg-primary/5 ring-2 ring-primary/30"
                            : "border-border bg-card hover:border-primary/50"
                        }`}
                      >
                        <div className="flex items-start gap-2">
                          <input
                            id={`tpl_${tpl.id}`}
                            type="radio"
                            name="default_sales_invoice_template"
                            value={tpl.id}
                            checked={selected}
                            disabled={
                              invoiceTemplateQuery.isPending ||
                              setInvoiceTemplate.isPending
                            }
                            onChange={() => {
                              setStatusMessage(null);
                              setErrorMessage(null);
                              setEditingPresetId(tpl.id);
                              void setInvoiceTemplate
                                .mutateAsync(tpl.id)
                                .then(() =>
                                  setStatusMessage(
                                    `Default sales invoice template set to ${tpl.name}.`,
                                  ),
                                )
                                .catch((err: unknown) =>
                                  setErrorMessage(
                                    err instanceof IpcError
                                      ? err.message
                                      : "Unable to save sales invoice template.",
                                  ),
                                );
                            }}
                            className="mt-1 h-4 w-4 shrink-0"
                          />
                          <div className="min-w-0 flex-1">
                            <div className="text-sm font-semibold">
                              {tpl.name}
                            </div>
                            <div className="text-[11px] font-medium text-primary">
                              {tpl.purpose}
                            </div>
                            <p className="mt-1 mb-0 text-xs text-muted-foreground">
                              {tpl.description}
                            </p>
                          </div>
                        </div>

                        <MiniTemplateThumbnail
                          templateId={tpl.id}
                          accentColor={accentColor}
                        />
                      </label>
                    );
                  })}
                </div>
              </fieldset>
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
                    placeholder='e.g. Please quote invoice number when remitting'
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

            <button
              type="button"
              disabled={saveTemplateDesign.isPending}
              onClick={() => {
                void onSaveTemplateDesign();
              }}
              className="min-h-11 bg-primary px-4 py-2 text-primary-foreground"
            >
              {saveTemplateDesign.isPending
                ? "Saving template settings…"
                : "Save template colour & design settings"}
            </button>
          </section>

          {/* Business Profile & Invoice Defaults */}
          <form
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
                  setValue("phone", next, {
                    shouldDirty: true,
                    shouldValidate: true,
                  })
                }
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
            </div>

            <button
              type="submit"
              disabled={isSubmitting || updateProfile.isPending}
              className="min-h-11 min-w-11 bg-primary text-primary-foreground"
            >
              {isSubmitting || updateProfile.isPending
                ? "Saving…"
                : "Save business profile"}
            </button>
          </form>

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
            <button
              type="button"
              onClick={() => {
                void onSaveSeries();
              }}
              disabled={updateSeries.isPending}
              className="min-h-11 min-w-11 bg-primary text-primary-foreground"
            >
              {updateSeries.isPending ? "Saving…" : "Save numbering prefixes"}
            </button>
          </section>

          {/* Inventory Policy */}
          <section
            className="diagnostic space-y-3"
            aria-label="Inventory settings"
          >
            <h2>Inventory &amp; negative stock policy</h2>
            <p className="m-0 text-sm text-muted-foreground">
              Choose how Billify handles outward sales or stock adjustments when
              an item&apos;s on-hand quantity would go below zero.
            </p>
            <div className="max-w-sm">
              <label
                htmlFor="settings_neg_stock_policy"
                className="block text-sm font-medium"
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
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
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
