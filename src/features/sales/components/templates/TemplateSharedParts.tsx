// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";
import type {
  AccentPalette,
  InvoiceDesignTemplate,
  PrintableDocumentModel,
  PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";
import type {
  BusinessProfileDto,
  TemplateDesignSettingsDto,
} from "@/types/generated/bindings";

export interface TemplateLayoutProps {
  doc: PrintableDocumentModel;
  business: BusinessProfileDto;
  templateSettings?: TemplateDesignSettingsDto | null;
  stateNames: Record<string, string>;
  design: InvoiceDesignTemplate;
  docTitle: string;
  copyBadge: string;
  accentColor: string;
  palette: AccentPalette;
  safeLogo: string | null;
  safeSignature: string | null;
  logoMode: "default" | "custom" | "hidden";
  signatureMode: "default" | "custom" | "hidden";
  qrImgSrc: string | null;
  meta: PrintableTemplateMeta;
  editMode: boolean;
  onTitleChange?: (next: string) => void;
  onMetaChange?: (patch: Partial<PrintableTemplateMeta>) => void;
  onLogoFileChange?: (file: File) => void;
  onLogoModeChange?: (mode: "default" | "hidden") => void;
  onSignatureFileChange?: (file: File) => void;
  onSignatureModeChange?: (mode: "default" | "hidden") => void;
}

interface EditableFieldProps {
  editMode: boolean;
  value: string;
  onChange?: (next: string) => void;
  placeholder?: string;
  className?: string;
  inputClassName?: string;
  ariaLabel: string;
  multiline?: boolean;
  rows?: number;
  fallback?: string;
}

export function EditableText({
  editMode,
  value,
  onChange,
  placeholder,
  className = "",
  inputClassName = "",
  ariaLabel,
  multiline = false,
  rows = 2,
  fallback = "—",
}: EditableFieldProps) {
  if (!editMode) {
    const shown = value.trim() || fallback;
    return <span className={className}>{shown}</span>;
  }

  if (multiline) {
    return (
      <textarea
        aria-label={ariaLabel}
        rows={rows}
        value={value}
        placeholder={placeholder}
        onChange={(e) => onChange?.(e.target.value)}
        className={`no-print w-full rounded border border-slate-300 bg-white/90 px-1.5 py-1 text-slate-900 focus:border-blue-500 focus:outline-none ${inputClassName}`}
      />
    );
  }

  return (
    <input
      type="text"
      aria-label={ariaLabel}
      value={value}
      placeholder={placeholder}
      onChange={(e) => onChange?.(e.target.value)}
      className={`no-print min-w-0 rounded border border-slate-300 bg-white/90 px-1.5 py-0.5 text-slate-900 focus:border-blue-500 focus:outline-none ${inputClassName}`}
    />
  );
}

interface LogoSlotProps {
  safeLogo: string | null;
  logoMode: "default" | "custom" | "hidden";
  issuerName: string;
  editMode: boolean;
  boxStyle?: "dashed" | "clean" | "squareBox";
  onFileChange?: (file: File) => void;
  onModeChange?: (mode: "default" | "hidden") => void;
}

export function LogoSlot({
  safeLogo,
  logoMode,
  issuerName,
  editMode,
  boxStyle = "clean",
  onFileChange,
  onModeChange,
}: LogoSlotProps) {
  if (!safeLogo && !editMode) return null;

  const triggerUpload = (file: File | undefined) => {
    if (file && onFileChange) onFileChange(file);
  };

  const containerCls =
    boxStyle === "dashed"
      ? "flex min-h-[78px] min-w-[140px] flex-col items-center justify-center rounded-lg border border-dashed border-slate-300 bg-slate-50/70 p-2 text-center"
      : boxStyle === "squareBox"
        ? "flex h-full min-h-[76px] w-full flex-col items-center justify-center p-2 text-center"
        : "flex flex-col items-end justify-center gap-1 text-right";

  return (
    <div className={containerCls}>
      {safeLogo ? (
        <img
          src={safeLogo}
          alt={`${issuerName} logo`}
          className="max-h-16 w-auto max-w-[160px] object-contain"
        />
      ) : boxStyle === "squareBox" ? (
        <div className="text-xl font-bold tracking-wide text-slate-800">
          LOGO
        </div>
      ) : boxStyle === "dashed" ? (
        <div className="space-y-0.5 text-slate-500">
          <div className="text-xs font-semibold text-slate-700">
            Business Logo
          </div>
          <div className="text-[10px]">PNG or JPEG up to 2 MB</div>
        </div>
      ) : editMode ? (
        <span className="text-[11px] text-slate-400">No logo</span>
      ) : null}

      {editMode && (
        <div className="no-print mt-1.5 flex flex-wrap items-center justify-center gap-1">
          <label className="cursor-pointer rounded border border-slate-300 bg-white px-2 py-0.5 text-[10px] font-medium text-slate-800 hover:bg-slate-100">
            {safeLogo ? "Change logo" : "Add logo"}
            <input
              type="file"
              aria-label="Upload document logo"
              accept="image/png,image/jpeg,image/webp"
              className="sr-only"
              onChange={(e) => {
                triggerUpload(e.target.files?.[0]);
                e.target.value = "";
              }}
            />
          </label>
          {logoMode !== "default" && (
            <button
              type="button"
              onClick={() => onModeChange?.("default")}
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-700 hover:bg-slate-100"
            >
              Use default
            </button>
          )}
          {logoMode !== "hidden" && safeLogo && (
            <button
              type="button"
              onClick={() => onModeChange?.("hidden")}
              className="rounded border border-red-200 bg-white px-1.5 py-0.5 text-[10px] text-red-600 hover:bg-red-50"
            >
              Remove
            </button>
          )}
        </div>
      )}
    </div>
  );
}

interface SignatureSlotProps {
  safeSignature: string | null;
  signatureMode: "default" | "custom" | "hidden";
  issuerName: string;
  label?: string;
  showCompanyPrefix?: boolean;
  borderedBox?: boolean;
  editMode: boolean;
  onFileChange?: (file: File) => void;
  onModeChange?: (mode: "default" | "hidden") => void;
}

export function SignatureSlot({
  safeSignature,
  signatureMode,
  issuerName,
  label = "Authorised Signatory",
  showCompanyPrefix = true,
  borderedBox = false,
  editMode,
  onFileChange,
  onModeChange,
}: SignatureSlotProps) {
  return (
    <div className="flex flex-col items-center text-center text-xs">
      {showCompanyPrefix && (
        <div className="font-semibold text-slate-800">For {issuerName}</div>
      )}
      <div
        className={`mt-1.5 flex min-h-[48px] w-full max-w-[190px] items-center justify-center ${
          borderedBox ? "rounded border border-slate-200 bg-slate-50 px-2 py-1" : ""
        }`}
      >
        {safeSignature ? (
          <img
            src={safeSignature}
            alt="Authorized signature"
            className="max-h-12 w-auto max-w-[160px] object-contain"
          />
        ) : (
          <span className="text-[10px] text-slate-400">
            {editMode ? "Signature slot" : ""}
          </span>
        )}
      </div>
      <div className="mt-1 font-medium text-slate-700">{label}</div>

      {editMode && (
        <div className="no-print mt-1.5 flex flex-wrap items-center justify-center gap-1">
          <label className="cursor-pointer rounded border border-slate-300 bg-white px-2 py-0.5 text-[10px] font-medium text-slate-800 hover:bg-slate-100">
            {safeSignature ? "Change sign" : "Add sign"}
            <input
              type="file"
              aria-label="Upload document signature"
              accept="image/png,image/jpeg,image/webp"
              className="sr-only"
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file && onFileChange) onFileChange(file);
                e.target.value = "";
              }}
            />
          </label>
          {signatureMode !== "default" && (
            <button
              type="button"
              onClick={() => onModeChange?.("default")}
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-700 hover:bg-slate-100"
            >
              Default
            </button>
          )}
          {signatureMode !== "hidden" && safeSignature && (
            <button
              type="button"
              onClick={() => onModeChange?.("hidden")}
              className="rounded border border-red-200 bg-white px-1.5 py-0.5 text-[10px] text-red-600 hover:bg-red-50"
            >
              Remove
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export function ResponsiveTableWrap({ children }: { children: ReactNode }) {
  return (
    <div className="w-full overflow-x-auto">{children}</div>
  );
}
