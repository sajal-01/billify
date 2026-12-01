// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { normalizeHexColor } from "@/components/common/ColorWheelPicker";
import {
  TEMPLATE_CATALOG,
  type InvoiceDesignTemplate,
  type PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";

export interface DocumentTemplateDraftState {
  templateId: InvoiceDesignTemplate;
  accentColorOverride: string;
  documentTitle: string;
  logoMode: "default" | "custom" | "hidden";
  logoDataUrl: string | null;
  signatureMode: "default" | "custom" | "hidden";
  signatureDataUrl: string | null;
  meta: PrintableTemplateMeta;
}

interface DocumentTemplateFieldsPanelProps {
  value: DocumentTemplateDraftState;
  defaultAccentColor: string;
  defaultLogoUrl: string | null;
  defaultSignatureUrl: string | null;
  onChange: (next: DocumentTemplateDraftState) => void;
  onEncodeImage: (file: File) => Promise<string>;
}

export function DocumentTemplateFieldsPanel({
  value,
  defaultAccentColor,
  defaultLogoUrl,
  defaultSignatureUrl,
  onChange,
  onEncodeImage,
}: DocumentTemplateFieldsPanelProps) {
  const [mediaError, setMediaError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState(true);

  const effectiveLogo =
    value.logoMode === "hidden"
      ? null
      : value.logoMode === "custom"
        ? value.logoDataUrl
        : defaultLogoUrl;
  const effectiveSignature =
    value.signatureMode === "hidden"
      ? null
      : value.signatureMode === "custom"
        ? value.signatureDataUrl
        : defaultSignatureUrl;

  const updateMeta = (patch: Partial<PrintableTemplateMeta>) => {
    onChange({
      ...value,
      meta: { ...value.meta, ...patch },
    });
  };

  async function handleLogoUpload(file: File | undefined) {
    if (!file) return;
    setMediaError(null);
    try {
      const encoded = await onEncodeImage(file);
      onChange({
        ...value,
        logoMode: "custom",
        logoDataUrl: encoded,
      });
    } catch (err: unknown) {
      setMediaError(
        err instanceof Error ? err.message : "Unable to load selected logo.",
      );
    }
  }

  async function handleSignatureUpload(file: File | undefined) {
    if (!file) return;
    setMediaError(null);
    try {
      const encoded = await onEncodeImage(file);
      onChange({
        ...value,
        signatureMode: "custom",
        signatureDataUrl: encoded,
      });
    } catch (err: unknown) {
      setMediaError(
        err instanceof Error
          ? err.message
          : "Unable to load selected signature.",
      );
    }
  }

  return (
    <section
      aria-label="Template, branding and dispatch details"
      className="diagnostic space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="m-0">Template, Branding &amp; Dispatch Details</h2>
          <p className="m-0 text-xs text-muted-foreground">
            Customize template layout, colour, logo/signature, transport, e-way
            bill, and terms for this document.
          </p>
        </div>
        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => setExpanded((prev) => !prev)}
          className="min-h-10 text-xs"
        >
          {expanded ? "Hide template fields" : "Show template fields"}
        </button>
      </div>

      {mediaError && (
        <p role="alert" className="text-xs text-destructive">
          {mediaError}
        </p>
      )}

      {expanded && (
        <div className="space-y-4">
          {/* Row 1: Template, Custom Title, Accent Color */}
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <div className="sm:col-span-2">
              <label
                htmlFor="doc_template_select"
                className="block text-sm font-medium"
              >
                Invoice / Document Template
              </label>
              <select
                id="doc_template_select"
                value={value.templateId}
                onChange={(e) =>
                  onChange({
                    ...value,
                    templateId: e.target.value as InvoiceDesignTemplate,
                  })
                }
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                {TEMPLATE_CATALOG.map((tpl) => (
                  <option key={tpl.id} value={tpl.id}>
                    {tpl.name} ({tpl.purpose})
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label
                htmlFor="doc_custom_title"
                className="block text-sm font-medium"
              >
                Heading title override
              </label>
              <input
                id="doc_custom_title"
                type="text"
                value={value.documentTitle}
                onChange={(e) =>
                  onChange({ ...value, documentTitle: e.target.value })
                }
                placeholder="Auto from template"
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label
                htmlFor="doc_accent_color"
                className="block text-sm font-medium"
              >
                Accent colour override
              </label>
              <div className="mt-1 flex items-center gap-2">
                <input
                  id="doc_accent_color"
                  type="color"
                  value={normalizeHexColor(
                    value.accentColorOverride || defaultAccentColor,
                  )}
                  onChange={(e) =>
                    onChange({
                      ...value,
                      accentColorOverride: e.target.value.toUpperCase(),
                    })
                  }
                  className="h-11 w-14 cursor-pointer rounded border border-input bg-background p-1"
                />
                <input
                  type="text"
                  aria-label="Accent color hex"
                  value={value.accentColorOverride || defaultAccentColor}
                  onChange={(e) =>
                    onChange({
                      ...value,
                      accentColorOverride: e.target.value.toUpperCase(),
                    })
                  }
                  className="min-h-11 min-w-0 flex-1 rounded-md border border-input bg-background px-2 py-2 font-mono text-xs uppercase"
                />
                {value.accentColorOverride && (
                  <button
                    type="button"
                    onClick={() =>
                      onChange({ ...value, accentColorOverride: "" })
                    }
                    className="min-h-11 px-2 text-xs"
                  >
                    Reset
                  </button>
                )}
              </div>
            </div>
          </div>

          {/* Row 2: Per-Document Logo & Signature Add / Replace / Remove */}
          <div className="grid gap-4 rounded-md border border-border bg-muted/20 p-3 sm:grid-cols-2">
            <div className="space-y-2">
              <div className="text-xs font-semibold">
                Document Logo ({value.logoMode})
              </div>
              <div className="flex flex-wrap items-center gap-3">
                {effectiveLogo ? (
                  <img
                    src={effectiveLogo}
                    alt="Document logo"
                    className="h-12 w-auto max-w-[140px] rounded border border-border bg-white object-contain p-1"
                  />
                ) : (
                  <span className="text-xs italic text-muted-foreground">
                    No logo displayed
                  </span>
                )}
                <div className="flex flex-wrap gap-1.5">
                  <label className="inline-flex min-h-9 cursor-pointer items-center rounded border border-input bg-background px-2.5 py-1 text-xs font-medium hover:bg-muted">
                    {effectiveLogo ? "Change logo" : "Add logo"}
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      className="sr-only"
                      onChange={(e) => {
                        void handleLogoUpload(e.target.files?.[0]);
                        e.target.value = "";
                      }}
                    />
                  </label>
                  {value.logoMode !== "default" && (
                    <button
                      type="button"
                      onClick={() =>
                        onChange({
                          ...value,
                          logoMode: "default",
                          logoDataUrl: null,
                        })
                      }
                      className="min-h-9 px-2 py-1 text-xs"
                    >
                      Use default
                    </button>
                  )}
                  {value.logoMode !== "hidden" && effectiveLogo && (
                    <button
                      type="button"
                      onClick={() =>
                        onChange({
                          ...value,
                          logoMode: "hidden",
                          logoDataUrl: null,
                        })
                      }
                      className="min-h-9 px-2 py-1 text-xs text-destructive"
                    >
                      Remove
                    </button>
                  )}
                </div>
              </div>
            </div>

            <div className="space-y-2">
              <div className="text-xs font-semibold">
                Authorized Signature ({value.signatureMode})
              </div>
              <div className="flex flex-wrap items-center gap-3">
                {effectiveSignature ? (
                  <img
                    src={effectiveSignature}
                    alt="Document signature"
                    className="h-12 w-auto max-w-[140px] rounded border border-border bg-white object-contain p-1"
                  />
                ) : (
                  <span className="text-xs italic text-muted-foreground">
                    No signature image
                  </span>
                )}
                <div className="flex flex-wrap gap-1.5">
                  <label className="inline-flex min-h-9 cursor-pointer items-center rounded border border-input bg-background px-2.5 py-1 text-xs font-medium hover:bg-muted">
                    {effectiveSignature ? "Change sign" : "Add sign"}
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      className="sr-only"
                      onChange={(e) => {
                        void handleSignatureUpload(e.target.files?.[0]);
                        e.target.value = "";
                      }}
                    />
                  </label>
                  {value.signatureMode !== "default" && (
                    <button
                      type="button"
                      onClick={() =>
                        onChange({
                          ...value,
                          signatureMode: "default",
                          signatureDataUrl: null,
                        })
                      }
                      className="min-h-9 px-2 py-1 text-xs"
                    >
                      Use default
                    </button>
                  )}
                  {value.signatureMode !== "hidden" && effectiveSignature && (
                    <button
                      type="button"
                      onClick={() =>
                        onChange({
                          ...value,
                          signatureMode: "hidden",
                          signatureDataUrl: null,
                        })
                      }
                      className="min-h-9 px-2 py-1 text-xs text-destructive"
                    >
                      Remove
                    </button>
                  )}
                </div>
              </div>
            </div>
          </div>

          {/* Row 3: Dispatch, E-Way Bill, Transport & Reference Details */}
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <div>
              <label htmlFor="meta_destination" className="block text-xs font-medium">
                Destination
              </label>
              <input
                id="meta_destination"
                type="text"
                value={value.meta.destination}
                onChange={(e) => updateMeta({ destination: e.target.value })}
                placeholder="City / Hub"
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_eway_bill" className="block text-xs font-medium">
                E-Way Bill No.
              </label>
              <input
                id="meta_eway_bill"
                type="text"
                value={value.meta.eway_bill_no}
                onChange={(e) => updateMeta({ eway_bill_no: e.target.value })}
                placeholder="12-digit EWB No."
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_vehicle" className="block text-xs font-medium">
                Vehicle No.
              </label>
              <input
                id="meta_vehicle"
                type="text"
                value={value.meta.vehicle_no}
                onChange={(e) => updateMeta({ vehicle_no: e.target.value })}
                placeholder="e.g. KA01AB1234"
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm uppercase"
              />
            </div>
            <div>
              <label htmlFor="meta_transporter" className="block text-xs font-medium">
                Transporter Name
              </label>
              <input
                id="meta_transporter"
                type="text"
                value={value.meta.transporter_name}
                onChange={(e) => updateMeta({ transporter_name: e.target.value })}
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_driver_mobile" className="block text-xs font-medium">
                Driver M.No
              </label>
              <input
                id="meta_driver_mobile"
                type="text"
                value={value.meta.driver_mobile}
                onChange={(e) => updateMeta({ driver_mobile: e.target.value })}
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_order_no" className="block text-xs font-medium">
                Order No. / PO Ref
              </label>
              <input
                id="meta_order_no"
                type="text"
                value={value.meta.order_no}
                onChange={(e) => updateMeta({ order_no: e.target.value })}
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_supplier_ref" className="block text-xs font-medium">
                Suppliers Ref
              </label>
              <input
                id="meta_supplier_ref"
                type="text"
                value={value.meta.supplier_ref}
                onChange={(e) => updateMeta({ supplier_ref: e.target.value })}
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_payment_mode" className="block text-xs font-medium">
                Mode of payment
              </label>
              <input
                id="meta_payment_mode"
                type="text"
                value={value.meta.payment_mode}
                onChange={(e) => updateMeta({ payment_mode: e.target.value })}
                placeholder="NEFT / UPI / Credit / Cash"
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_ecomm" className="block text-xs font-medium">
                E-commerce Operator
              </label>
              <input
                id="meta_ecomm"
                type="text"
                value={value.meta.ecommerce_operator}
                onChange={(e) => updateMeta({ ecommerce_operator: e.target.value })}
                placeholder="Optional operator & GSTIN"
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_country" className="block text-xs font-medium">
                Country of Supply
              </label>
              <input
                id="meta_country"
                type="text"
                value={value.meta.country_of_supply}
                onChange={(e) => updateMeta({ country_of_supply: e.target.value })}
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_earlypay_pct" className="block text-xs font-medium">
                EarlyPay Discount %
              </label>
              <input
                id="meta_earlypay_pct"
                type="text"
                inputMode="decimal"
                value={value.meta.early_pay_discount_pct}
                onChange={(e) =>
                  updateMeta({ early_pay_discount_pct: e.target.value })
                }
                placeholder="e.g. 2"
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_earlypay_cutoff" className="block text-xs font-medium">
                EarlyPay Cutoff / Note
              </label>
              <input
                id="meta_earlypay_cutoff"
                type="text"
                value={value.meta.early_pay_cutoff}
                onChange={(e) => updateMeta({ early_pay_cutoff: e.target.value })}
                placeholder="if paid within 7 days"
                className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
          </div>

          {/* Row 4: Terms, Cheque Note, Declaration & Visibility */}
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label htmlFor="meta_terms" className="block text-xs font-medium">
                Terms and Conditions
              </label>
              <textarea
                id="meta_terms"
                rows={2}
                value={value.meta.terms_text}
                onChange={(e) => updateMeta({ terms_text: e.target.value })}
                className="mt-1 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
            <div>
              <label htmlFor="meta_cheque_note" className="block text-xs font-medium">
                Cheque favor / Remittance note
              </label>
              <textarea
                id="meta_cheque_note"
                rows={2}
                value={value.meta.cheque_favor_note}
                onChange={(e) =>
                  updateMeta({ cheque_favor_note: e.target.value })
                }
                placeholder='Please make cheques in favor of "Company Name"'
                className="mt-1 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              />
            </div>
          </div>

          <div className="flex flex-wrap gap-4 text-xs">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={value.meta.hide_bank_details}
                onChange={(e) =>
                  updateMeta({ hide_bank_details: e.target.checked })
                }
              />
              Hide Bank Details
            </label>
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={value.meta.hide_upi_details}
                onChange={(e) =>
                  updateMeta({ hide_upi_details: e.target.checked })
                }
              />
              Hide UPI QR Details
            </label>
          </div>
        </div>
      )}
    </section>
  );
}
