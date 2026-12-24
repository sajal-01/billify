// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState, type FormEvent } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { PhoneInput } from "@/components/common/PhoneInput";
import { PartyForm } from "@/features/parties/components/PartyForm";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands, type PartyDto } from "@/types/generated/bindings";

export type QuickAddPartyDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  defaultType?: "customer" | "vendor" | "both";
  onCreated: (party: PartyDto) => void;
  /**
   * Adds a "Prospect — name and phone only, no GSTIN" mode. Off by default so
   * every existing caller keeps the original form unchanged.
   */
  allowProspect?: boolean;
};

export function QuickAddPartyDialog({
  open,
  onOpenChange,
  defaultType = "customer",
  onCreated,
  allowProspect = false,
}: QuickAddPartyDialogProps) {
  const [prospectMode, setProspectMode] = useState(false);
  const [prospectName, setProspectName] = useState("");
  const [prospectPhone, setProspectPhone] = useState("");
  const [nameError, setNameError] = useState<string | null>(null);
  const [phoneError, setPhoneError] = useState<string | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  function resetProspectState() {
    setProspectMode(false);
    setProspectName("");
    setProspectPhone("");
    setNameError(null);
    setPhoneError(null);
    setSubmitError(null);
    setSaving(false);
  }

  function handleOpenChange(next: boolean) {
    if (!next) resetProspectState();
    onOpenChange(next);
  }

  function toggleProspectMode(next: boolean) {
    setProspectMode(next);
    setNameError(null);
    setPhoneError(null);
    setSubmitError(null);
  }

  async function submitProspect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setNameError(null);
    setPhoneError(null);
    setSubmitError(null);
    const name = prospectName.trim();
    if (!name) {
      setNameError("Enter the prospect's name.");
      return;
    }
    const phone = prospectPhone.trim() || null;
    setSaving(true);
    try {
      const result = await unwrapCommand(commands.createProspect(name, phone));
      onCreated(result.party);
      handleOpenChange(false);
    } catch (error: unknown) {
      if (error instanceof IpcError) {
        setSubmitError(error.message);
        if (error.fields?.name) setNameError(error.fields.name);
        if (error.fields?.phone) setPhoneError(error.fields.phone);
      } else {
        setSubmitError("Unable to save prospect. Please try again.");
      }
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Quick add party</DialogTitle>
          <DialogDescription>
            {allowProspect
              ? "Create a customer, vendor or prospect without leaving your workflow."
              : "Create a customer or vendor without leaving your workflow."}
          </DialogDescription>
        </DialogHeader>

        {allowProspect && (
          <label className="flex min-h-11 items-center gap-2 rounded-md border border-border p-3 text-sm">
            <input
              type="checkbox"
              checked={prospectMode}
              onChange={(event) => toggleProspectMode(event.target.checked)}
            />
            <span>
              Prospect — name and phone only, no GSTIN
              <span className="block text-xs text-muted-foreground">
                Prospect parties stay out of ledgers and ageing until they are
                used on an issued invoice.
              </span>
            </span>
          </label>
        )}

        {allowProspect && prospectMode ? (
          <form onSubmit={submitProspect} noValidate className="space-y-4">
            {submitError && (
              <div
                role="alert"
                className="rounded-md border border-destructive p-3 text-sm text-destructive"
              >
                {submitError}
              </div>
            )}

            <div>
              <label
                htmlFor="prospect_name"
                className="block text-sm font-medium"
              >
                Prospect name *
              </label>
              <input
                id="prospect_name"
                type="text"
                value={prospectName}
                aria-invalid={nameError ? true : undefined}
                onChange={(event) => {
                  setProspectName(event.target.value);
                  if (nameError) setNameError(null);
                }}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              />
              {nameError && (
                <p role="alert" className="mt-1 text-sm text-destructive">
                  {nameError}
                </p>
              )}
            </div>

            <PhoneInput
              id="prospect_phone"
              value={prospectPhone}
              onChange={(next) => {
                setProspectPhone(next);
                if (phoneError) setPhoneError(null);
              }}
              error={phoneError ?? undefined}
            />
            <p className="m-0 text-xs text-muted-foreground">
              No GSTIN, address or credit terms are stored for a prospect.
            </p>

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => handleOpenChange(false)}
                className="min-h-11 min-w-11"
              >
                Cancel
              </button>
              <button
                aria-busy={saving}
                type="submit"
                disabled={saving}
                className="min-h-11 min-w-11 bg-primary text-primary-foreground"
              >
                {saving ? "Saving…" : "Save prospect"}
              </button>
            </div>
          </form>
        ) : (
          <PartyForm
            compact
            defaultType={defaultType}
            onSuccess={(party) => {
              onCreated(party);
              handleOpenChange(false);
            }}
            onCancel={() => handleOpenChange(false)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
