// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useRef, useState, type ChangeEvent } from "react";
import {
  CloudUpload,
  ImageUp,
  PenLine,
  RefreshCw,
  SquarePen,
  Trash2,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import {
  isValidSignatureText,
  useBusinessBranding,
  useBusinessBrandingStore,
} from "@/stores/business-branding-store";
import { BusinessAvatar } from "./BusinessAvatar";
import { useUIStore } from "@/stores/ui-store";

const APP_THEME_PALETTES = [
  { value: "rose", name: "Rose", colors: ["#ff5c83", "#b269fa", "#7059fa"] },
  { value: "ocean", name: "Ocean", colors: ["#1d385f", "#0863a0", "#61c0de"] },
  { value: "ember", name: "Ember", colors: ["#111111", "#8b0000", "#ff0000"] },
  {
    value: "forest",
    name: "Forest",
    colors: ["#08271d", "#a65300", "#f2d1b0", "#f8e9dc"],
  },
  {
    value: "lavender",
    name: "Lavender",
    colors: ["#06145d", "#625fb4", "#c9b6df", "#faf8ea"],
  },
  {
    value: "sunset",
    name: "Sunset",
    colors: ["#1c155f", "#3932aa", "#ff6341", "#ffc95c"],
  },
] as const;

interface Props {
  businessId: string;
  name: string;
  logoUrl?: string | null;
  signatureUrl?: string | null;
  logoBusy: boolean;
  signatureBusy: boolean;
  onLogoUpload: (event: ChangeEvent<HTMLInputElement>) => void;
  onSignatureUpload: (file: File) => void;
  onLogoRemove: () => void;
  onSignatureRemove: () => void;
}

export function BusinessBrandingSettings({
  businessId,
  name,
  logoUrl,
  signatureUrl,
  logoBusy,
  signatureBusy,
  onLogoUpload,
  onSignatureUpload,
  onLogoRemove,
  onSignatureRemove,
}: Props) {
  const branding = useBusinessBranding(businessId);
  const update = useBusinessBrandingStore((state) => state.update);
  const randomize = useBusinessBrandingStore((state) => state.randomizeAvatar);
  const colorPalette = useUIStore((state) => state.colorPalette);
  const setPreferences = useUIStore((state) => state.setPreferences);
  const logoInput = useRef<HTMLInputElement>(null);
  const signatureInput = useRef<HTMLInputElement>(null);
  const logoSwitch = useId();
  const signatureSwitch = useId();
  const textInput = useId();
  const radioGroup = useId();
  const [firstNameDraft, setFirstNameDraft] = useState<string | null>(null);
  const [lastNameDraft, setLastNameDraft] = useState<string | null>(null);
  const [signatureError, setSignatureError] = useState(false);
  const [isSignatureDragging, setIsSignatureDragging] = useState(false);
  const [saved, setSaved] = useState(false);
  const [colorRefreshCount, setColorRefreshCount] = useState(0);
  const mode =
    signatureUrl && branding.signatureMode !== "text" ? "image" : "text";

  const [savedFirstName, ...savedLastName] = branding.signatureText
    .trim()
    .split(/\s+/);
  const firstName = firstNameDraft ?? savedFirstName ?? "";
  const lastName = lastNameDraft ?? savedLastName.join(" ");

  function saveSignatureText() {
    const value = `${firstName} ${lastName}`.trim().normalize("NFC");
    if (!firstName.trim() || !isValidSignatureText(value)) {
      setSignatureError(true);
      return;
    }
    update(businessId, { signatureText: value, signatureMode: "text" });
    setFirstNameDraft(null);
    setLastNameDraft(null);
    setSignatureError(false);
    setSaved(true);
  }

  function uploadSignature(file?: File) {
    if (file) onSignatureUpload(file);
  }

  return (
    <section
      aria-label="Business branding"
      className="diagnostic grid gap-6 md:grid-cols-[minmax(0,1fr)_minmax(0,2.5fr)]"
    >
      <section
        className="min-w-0 space-y-4"
        aria-label="Business logo and app theme"
      >
        <div className="space-y-1">
          <h2 className="m-0">Business logo</h2>
          <p className="m-0 text-sm text-muted-foreground">
            Upload your logo or use an avatar with your business initials.
          </p>
        </div>
        <div className="flex items-start gap-4">
          <div className="relative shrink-0">
            <BusinessAvatar
              businessId={businessId}
              name={name}
              logo={logoUrl}
              className="size-30 rounded-xl border text-5xl font-bold"
            />
            <input
              ref={logoInput}
              type="file"
              hidden
              accept="image/png,image/jpeg,image/webp"
              aria-label="Upload business logo"
              onChange={onLogoUpload}
            />
            <button
              type="button"
              className="absolute -right-2 bottom-0 z-20 flex items-center justify-center rounded-full border-none bg-rose-vibe! p-2! text-white hover:bg-rose-vibe/80!"
              disabled={logoBusy}
              onClick={() => logoInput.current?.click()}
              aria-label={
                logoUrl ? "Replace business logo" : "Upload business logo"
              }
            >
              {logoUrl ? (
                <SquarePen size={18} className="text-white" />
              ) : (
                <CloudUpload size={18} className="text-white" />
              )}
            </button>
            {logoUrl && (
              <button
                type="button"
                className="absolute -top-2 -right-2 z-20 flex size-9 items-center justify-center rounded-full border-2 border-card bg-red-600 text-white shadow-sm hover:bg-red-700"
                disabled={logoBusy}
                onClick={onLogoRemove}
                aria-label="Remove business logo"
              >
                <X aria-hidden="true" size={19} />
              </button>
            )}
          </div>
          <div className="flex min-w-0 flex-1 flex-col items-start gap-y-4">
            <p className="m-0 text-xs font-bold text-accent-foreground">
              PNG, JPEG, or WebP · up to 2 MB
            </p>
            {!logoUrl && (
              <Button
                type="button"
                variant="outline"
                onClick={() => {
                  randomize(businessId, true);
                  setColorRefreshCount((count) => count + 1);
                }}
              >
                <RefreshCw
                  key={colorRefreshCount}
                  aria-hidden="true"
                  className={
                    colorRefreshCount > 0
                      ? "motion-safe:animate-spin motion-safe:[animation-duration:1s] motion-safe:[animation-iteration-count:1]"
                      : undefined
                  }
                />
                Change Color
              </Button>
            )}
            {logoUrl && (
              <div className="flex flex-col items-start gap-2">
                <label
                  htmlFor={logoSwitch}
                  className="cursor-pointer text-sm font-medium"
                >
                  Show logo on invoices
                </label>
                <Switch
                  id={logoSwitch}
                  checked={branding.showLogo}
                  onCheckedChange={(showLogo) =>
                    update(businessId, { showLogo })
                  }
                />
              </div>
            )}
          </div>
        </div>
        <div className="space-y-3 border-t pt-4">
          <div>
            <h3 className="m-0 text-sm font-semibold">App Theme</h3>
            <p className="m-0 mt-1 text-xs text-muted-foreground">
              Choose a palette for the app.
            </p>
          </div>
          <div
            role="group"
            aria-label="App theme palettes"
            className="flex flex-wrap gap-3"
          >
            {APP_THEME_PALETTES.map((palette) => (
              <button
                key={palette.value}
                type="button"
                aria-label={`${palette.name} app theme`}
                aria-pressed={colorPalette === palette.value}
                title={`${palette.name} app theme`}
                onClick={() => setPreferences({ colorPalette: palette.value })}
                className={`size-10 shrink-0 rounded-full border border-card shadow-sm transition outline-none hover:scale-105 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 ${colorPalette === palette.value ? "ring-2 ring-primary ring-offset-2 ring-offset-card" : ""}`}
                style={{
                  background: `conic-gradient(${palette.colors.map((color, index) => `${color} ${index * (360 / palette.colors.length)}deg ${(index + 1) * (360 / palette.colors.length)}deg`).join(", ")})`,
                }}
              />
            ))}
          </div>
        </div>
      </section>
      <section
        className="@container/signature min-w-0 space-y-4 border-t pt-6 md:border-s md:border-t-0 md:ps-8 md:pt-0"
        aria-label="Default authorized signature"
      >
        <div>
          <h2 className="m-0">Authorized signature</h2>
          <p className="m-0 mt-1 text-sm text-muted-foreground">
            Choose a typed name or upload an image to use as your invoice
            signature.
          </p>
        </div>
        <fieldset className="grid min-w-0 gap-2 border-0 p-0 @min-[26rem]/signature:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]">
          <legend className="sr-only">Signature type</legend>
          <div
            className="space-y-2 rounded-lg border p-3"
            style={
              mode === "text"
                ? {
                    borderColor: "var(--rose-vibe)",
                    backgroundColor:
                      "color-mix(in srgb, var(--rose-vibe) 7%, var(--card))",
                  }
                : undefined
            }
          >
            <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
              <input
                type="radio"
                name={radioGroup}
                checked={mode === "text"}
                className="sr-only"
                onChange={() => update(businessId, { signatureMode: "text" })}
              />
              <PenLine size={16} />
              Signature Text
            </label>
            {mode === "text" && (
              <div className="space-y-1.5">
                <label
                  htmlFor={`${textInput}-first`}
                  className="text-xs text-muted-foreground"
                >
                  First name (required)
                </label>
                <div className="space-y-2">
                  <input
                    id={`${textInput}-first`}
                    value={firstName}
                    maxLength={20}
                    aria-invalid={signatureError}
                    aria-describedby={
                      signatureError ? `${textInput}-error` : undefined
                    }
                    className="min-h-9 w-full min-w-0 rounded-md border border-input bg-background px-2 text-sm"
                    onChange={(event) => {
                      setFirstNameDraft(event.target.value);
                      setSignatureError(false);
                      setSaved(false);
                    }}
                  />
                  <label
                    htmlFor={`${textInput}-last`}
                    className="text-xs text-muted-foreground"
                  >
                    Last name (optional)
                  </label>
                  <input
                    id={`${textInput}-last`}
                    value={lastName}
                    maxLength={20}
                    aria-invalid={signatureError}
                    aria-describedby={
                      signatureError ? `${textInput}-error` : undefined
                    }
                    className="min-h-9 w-full min-w-0 rounded-md border border-input bg-background px-2 text-sm"
                    onChange={(event) => {
                      setLastNameDraft(event.target.value);
                      setSignatureError(false);
                      setSaved(false);
                    }}
                  />
                  <div className="flex justify-end">
                    <Button
                      type="button"
                      variant="outline"
                      className="min-h-9"
                      onClick={saveSignatureText}
                    >
                      Save text
                    </Button>
                  </div>
                </div>
                {signatureError && (
                  <p
                    id={`${textInput}-error`}
                    role="alert"
                    className="m-0 text-xs text-destructive"
                  >
                    Enter a first name and use up to 20 letters and spaces only.
                  </p>
                )}
                {saved && !signatureError && (
                  <p role="status" className="m-0 text-xs text-success">
                    Signature text saved.
                  </p>
                )}
              </div>
            )}
          </div>
          <div className="flex items-center gap-3 px-3 text-xs font-semibold text-muted-foreground @min-[26rem]/signature:flex-col @min-[26rem]/signature:px-0 @min-[26rem]/signature:py-2">
            <span
              aria-hidden="true"
              className="h-px flex-1 bg-border @min-[26rem]/signature:h-auto @min-[26rem]/signature:w-px"
            />
            OR
            <span
              aria-hidden="true"
              className="h-px flex-1 bg-border @min-[26rem]/signature:h-auto @min-[26rem]/signature:w-px"
            />
          </div>
          <div
            className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-2 rounded-lg border p-3"
            style={
              mode === "image"
                ? {
                    borderColor: "var(--rose-vibe)",
                    backgroundColor:
                      "color-mix(in srgb, var(--rose-vibe) 7%, var(--card))",
                  }
                : undefined
            }
          >
            <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
              <input
                type="radio"
                name={radioGroup}
                checked={mode === "image"}
                disabled={signatureBusy}
                className="sr-only"
                onChange={() =>
                  signatureUrl
                    ? update(businessId, { signatureMode: "image" })
                    : signatureInput.current?.click()
                }
              />
              <ImageUp size={16} /> Signature Image
            </label>
            <input
              ref={signatureInput}
              type="file"
              hidden
              accept="image/png,image/jpeg,image/webp"
              aria-label="Upload signature image"
              onChange={(event) => {
                uploadSignature(event.target.files?.[0]);
                event.target.value = "";
              }}
            />
            {signatureUrl && (
              <Button
                type="button"
                variant="ghost"
                className="min-h-9 text-destructive"
                disabled={signatureBusy}
                onClick={onSignatureRemove}
              >
                <Trash2 /> Remove signature
              </Button>
            )}
            {signatureUrl ? (
              <button
                type="button"
                className="col-span-2 flex min-h-24 w-full cursor-pointer items-center justify-center rounded-md bg-background/60 p-3"
                disabled={signatureBusy}
                onClick={() => signatureInput.current?.click()}
                aria-label="Replace signature image"
              >
                <img
                  src={signatureUrl}
                  alt="Authorized signature"
                  className="max-h-20 max-w-full rounded bg-white object-contain p-1"
                />
              </button>
            ) : (
              <button
                type="button"
                className={`col-span-2 flex min-h-32 w-full cursor-pointer flex-col items-center justify-center gap-2 rounded-md border border-dashed border-border/70 px-3 py-4 text-muted-foreground transition-colors hover:border-primary/60 hover:bg-primary/5 ${isSignatureDragging ? "border-primary bg-primary/5" : ""}`}
                disabled={signatureBusy}
                onClick={() => signatureInput.current?.click()}
                onDragOver={(event) => {
                  event.preventDefault();
                  setIsSignatureDragging(true);
                }}
                onDragLeave={() => setIsSignatureDragging(false)}
                onDrop={(event) => {
                  event.preventDefault();
                  setIsSignatureDragging(false);
                  uploadSignature(event.dataTransfer.files[0]);
                }}
              >
                <span className="flex size-14 items-center justify-center rounded-full border-2 border-dotted border-current">
                  <CloudUpload aria-hidden="true" className="size-8" />
                </span>
                <span className="text-sm font-medium">
                  Click to choose, or drag and drop an image
                </span>
                <span className="text-xs">PNG, JPEG, or WebP · up to 2 MB</span>
              </button>
            )}
          </div>
        </fieldset>
        {(branding.signatureText || signatureUrl) && (
          <div className="flex flex-col items-start gap-2">
            <label htmlFor={signatureSwitch} className="text-sm font-medium">
              Add signature to invoices by default
            </label>
            <Switch
              id={signatureSwitch}
              checked={branding.showSignature}
              onCheckedChange={(showSignature) =>
                update(businessId, { showSignature })
              }
            />
          </div>
        )}
      </section>
    </section>
  );
}
