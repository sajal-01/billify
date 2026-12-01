// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { Command } from "cmdk";
import { ChevronDown } from "lucide-react";
import {
  ADD_NEW_DROPDOWN_VALUE,
  DROPDOWN_ADD_OPTION_CLASS,
} from "@/components";
import { IpcError } from "@/lib/ipc";
import {
  useCreateHsnSac,
  useSearchHsnSac,
} from "@/features/catalog/api/catalog-api";
import { hsnCreateSchema } from "@/features/catalog/schemas/item-schema";
import type { HsnSacDto, TaxRateDto } from "@/types/generated/bindings";

export type HsnPickerProps = {
  value: string;
  itemType: "goods" | "services";
  taxRates: TaxRateDto[];
  onSelect: (hsn: HsnSacDto) => void;
  error?: string;
};

export function HsnPicker({
  value,
  itemType,
  taxRates,
  onSelect,
  error,
}: HsnPickerProps) {
  const panelId = useId();
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [creating, setCreating] = useState(false);
  const [lastCreated, setLastCreated] = useState<HsnSacDto | null>(null);

  const [newCode, setNewCode] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [newRateId, setNewRateId] = useState("");
  const [createErr, setCreateErr] = useState<string | null>(null);

  const hsnQuery = useSearchHsnSac(search, itemType);
  const createHsn = useCreateHsnSac();
  const options = hsnQuery.data ?? [];
  const selected =
    options.find((h) => h.id === value) ??
    (lastCreated?.id === value ? lastCreated : undefined);

  async function handleCreateHsn() {
    setCreateErr(null);
    const parsed = hsnCreateSchema.safeParse({
      code: newCode,
      description: newDesc,
      item_type: itemType,
      default_rate_id: newRateId || "",
    });
    if (!parsed.success) {
      setCreateErr(parsed.error.issues[0]?.message ?? "Invalid HSN/SAC.");
      return;
    }
    try {
      const created = await createHsn.mutateAsync({
        code: parsed.data.code,
        description: parsed.data.description,
        item_type: parsed.data.item_type,
        default_rate_id: parsed.data.default_rate_id || null,
      });
      setLastCreated(created);
      onSelect(created);
      setCreating(false);
      setOpen(false);
      setNewCode("");
      setNewDesc("");
      setNewRateId("");
    } catch (err: unknown) {
      setCreateErr(
        err instanceof IpcError ? err.message : "Unable to add HSN/SAC.",
      );
    }
  }

  return (
    <div className="space-y-2">
      <label htmlFor="hsn_picker_trigger" className="block text-sm font-medium">
        HSN / SAC
      </label>

      <button
        id="hsn_picker_trigger"
        type="button"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={() => {
          if (open) {
            setOpen(false);
            setCreating(false);
          } else {
            setOpen(true);
          }
        }}
        className="flex min-h-11 w-full items-center justify-between gap-2 rounded-md border border-input bg-background py-2 ps-3 pe-4 text-left text-sm"
      >
        <span>
          {selected
            ? `${selected.code} — ${selected.description}`
            : value
              ? `Selected HSN (${value.slice(0, 8)}…)`
              : "Search or select HSN/SAC code…"}
        </span>
        <ChevronDown
          aria-hidden="true"
          className="size-4 shrink-0 text-muted-foreground"
        />
      </button>

      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}

      {open && !creating && (
        <div
          id={panelId}
          className="rounded-md border border-border bg-popover p-2"
        >
          <Command label="Search HSN/SAC" shouldFilter={false}>
            <Command.Input
              value={search}
              onValueChange={setSearch}
              placeholder="Type HSN/SAC code or description…"
              aria-label="Search HSN or SAC code"
            />
            <Command.List className="max-h-48 overflow-auto">
              <Command.Item
                value={ADD_NEW_DROPDOWN_VALUE}
                onSelect={() => {
                  setCreating(true);
                  setCreateErr(null);
                  if (!newCode && /^\d{4,8}$/.test(search.trim())) {
                    setNewCode(search.trim());
                  }
                }}
                className={DROPDOWN_ADD_OPTION_CLASS}
              >
                + Add custom HSN/SAC
              </Command.Item>
              {options.length === 0 && (
                <p className="m-0 p-2 text-xs text-muted-foreground">
                  No matching HSN/SAC codes.
                </p>
              )}
              {options.map((hsn) => (
                <Command.Item
                  key={hsn.id}
                  value={`${hsn.code} ${hsn.description}`}
                  onSelect={() => {
                    onSelect(hsn);
                    setOpen(false);
                  }}
                >
                  <span className="mr-2 font-mono font-semibold">
                    {hsn.code}
                  </span>
                  <span className="flex-1 truncate text-xs">
                    {hsn.description}
                  </span>
                  {hsn.default_rate_bps != null && (
                    <span className="ml-2 text-xs text-muted-foreground">
                      {(hsn.default_rate_bps / 100).toFixed(
                        hsn.default_rate_bps % 100 === 0 ? 0 : 2,
                      )}
                      %
                    </span>
                  )}
                </Command.Item>
              ))}
            </Command.List>
          </Command>
        </div>
      )}

      {open && creating && (
        <div
          id={panelId}
          className="space-y-3 rounded-md border border-border bg-muted/40 p-3"
        >
          <div className="flex items-center justify-between gap-2">
            <p className="m-0 text-xs font-semibold">Add custom HSN/SAC</p>
            <button
              type="button"
              onClick={() => setCreating(false)}
              className="min-h-11 text-xs text-primary underline"
            >
              Search existing HSN
            </button>
          </div>
          {createErr && (
            <p role="alert" className="m-0 text-xs text-destructive">
              {createErr}
            </p>
          )}
          <div className="grid gap-2 sm:grid-cols-3">
            <div>
              <label
                htmlFor="new_hsn_code"
                className="block text-xs font-medium"
              >
                Code (4–8 digits) *
              </label>
              <input
                id="new_hsn_code"
                type="text"
                value={newCode}
                onChange={(e) => setNewCode(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
              />
            </div>
            <div>
              <label
                htmlFor="new_hsn_desc"
                className="block text-xs font-medium"
              >
                Description *
              </label>
              <input
                id="new_hsn_desc"
                type="text"
                value={newDesc}
                onChange={(e) => setNewDesc(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
              />
            </div>
            <div>
              <label
                htmlFor="new_hsn_rate"
                className="block text-xs font-medium"
              >
                Default rate
              </label>
              <select
                id="new_hsn_rate"
                value={newRateId}
                onChange={(e) => setNewRateId(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
              >
                <option value="">None</option>
                {taxRates.map((tr) => (
                  <option key={tr.id} value={tr.id}>
                    {tr.description}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <button
            type="button"
            disabled={createHsn.isPending}
            onClick={() => {
              void handleCreateHsn();
            }}
            className="min-h-11 bg-primary text-xs text-primary-foreground"
          >
            {createHsn.isPending ? "Saving HSN…" : "Save HSN/SAC"}
          </button>
        </div>
      )}
    </div>
  );
}
