// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useRef, useState, type Ref } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SearchableCombobox } from "@/components/ui/searchable-combobox";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { IpcError } from "@/lib/ipc";
import {
  useCreateHsnSac,
  useSearchHsnOptions,
} from "@/features/catalog/api/catalog-api";
import { hsnCreateSchema } from "@/features/catalog/schemas/item-schema";
import type {
  HsnOptionDto,
  HsnSacDto,
  TaxRateDto,
} from "@/types/generated/bindings";

const CUSTOM_OPTION = "add-custom";

type HsnSearchInputProps = {
  id: string;
  code: string;
  label?: string;
  itemType: "goods" | "services";
  onSelect: (option: HsnOptionDto) => void;
  onAddCustom?: (search: string) => void;
  onTextChange?: (text: string) => void;
  errorId?: string;
  disabled?: boolean;
  inputRef?: Ref<HTMLInputElement>;
};

export function HsnSearchInput({
  id,
  code,
  label = code,
  itemType,
  onSelect,
  onAddCustom,
  onTextChange,
  errorId,
  disabled,
  inputRef,
}: HsnSearchInputProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const search = disabled ? "" : (draft ?? "");
  const { options, searching, failed } = useSearchHsnOptions(search, itemType);

  const status = !search.trim()
    ? "Type a code or description to search."
    : searching
      ? "Searching…"
      : failed
        ? "Unable to search. Try another code or description."
        : !options.length
          ? "No matching codes."
          : undefined;

  return (
    <SearchableCombobox
      value={code || undefined}
      inputValue={draft ?? label}
      onInputChange={(text) => {
        setDraft(text);
        onTextChange?.(text);
      }}
      onClose={() => setDraft(null)}
      onSelect={(value) => {
        if (value === CUSTOM_OPTION) {
          onAddCustom?.(search.trim());
        } else {
          const option = options.find((result) => result.code === value);
          if (option) onSelect(option);
        }
        setDraft(null);
      }}
      disabled={disabled}
      status={status}
      options={[
        ...(onAddCustom
          ? [
              {
                value: CUSTOM_OPTION,
                label: (
                  <span className="font-medium text-primary">
                    + Add custom HSN/SAC
                  </span>
                ),
              },
            ]
          : []),
        ...options.map((option) => ({
          value: option.code,
          label: (
            <div className="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5">
              <span className="font-mono font-semibold">{option.code}</span>
              <span className="wrap-break-word">{option.description}</span>
              {(option.old_rate || option.new_rate) && (
                <div className="flex w-full flex-col gap-0.5 text-xs text-muted-foreground">
                  {option.old_rate && (
                    <span>Old GST Rate: {option.old_rate}</span>
                  )}
                  {option.new_rate && (
                    <span>New GST Rate: {option.new_rate}</span>
                  )}
                </div>
              )}
            </div>
          ),
        })),
      ]}
      inputProps={{
        id,
        ref: inputRef,
        placeholder: onTextChange
          ? "Search or enter SAC"
          : "Search by code or description…",
        "aria-invalid": errorId ? true : undefined,
        "aria-describedby": errorId,
        onFocus: onTextChange
          ? undefined
          : (event) => event.currentTarget.select(),
      }}
    />
  );
}

type HsnPickerProps = {
  code: string;
  label?: string;
  itemType: "goods" | "services";
  taxRates: TaxRateDto[];
  onSelect: (hsn: HsnSacDto, rateBps: number[]) => void;
  onSavingChange: (saving: boolean) => void;
  error?: string;
};

export function HsnPicker({
  code,
  label,
  itemType,
  taxRates,
  onSelect,
  onSavingChange,
  error,
}: HsnPickerProps) {
  const id = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [creating, setCreating] = useState(false);
  const [newCode, setNewCode] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [newRateId, setNewRateId] = useState("");
  const [createErr, setCreateErr] = useState<string | null>(null);
  const createHsn = useCreateHsnSac();

  async function saveHsn(
    input: Parameters<typeof createHsn.mutateAsync>[0],
    rateBps: number[],
    fallback: string,
  ) {
    setCreateErr(null);
    onSavingChange(true);
    try {
      const created = await createHsn.mutateAsync(input);
      onSelect(created, rateBps);
      setCreating(false);
      setNewCode("");
      setNewDesc("");
      setNewRateId("");
    } catch (err) {
      setCreateErr(err instanceof IpcError ? err.message : fallback);
    } finally {
      onSavingChange(false);
    }
  }

  function selectOption(option: HsnOptionDto) {
    setCreateErr(null);
    if (option.hsn) {
      onSelect(option.hsn, option.rate_bps);
    } else {
      void saveHsn(
        {
          code: option.code,
          description: option.description,
          item_type: "goods",
          default_rate_id: null,
        },
        option.rate_bps,
        "Unable to select this HSN code.",
      );
    }
  }

  function createCustomHsn() {
    const parsed = hsnCreateSchema.safeParse({
      code: newCode,
      description: newDesc,
      item_type: itemType,
      default_rate_id: newRateId,
    });
    if (!parsed.success) {
      setCreateErr(parsed.error.issues[0]?.message ?? "Invalid HSN/SAC.");
      return;
    }
    void saveHsn(
      { ...parsed.data, default_rate_id: parsed.data.default_rate_id || null },
      [],
      "Unable to add HSN/SAC.",
    );
  }

  const customRateItems = [
    { value: "", label: "None" },
    ...taxRates.map((rate) => ({ value: rate.id, label: rate.description })),
  ];

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <label htmlFor={id} className="text-sm font-medium">
        HSN / SAC
      </label>
      <HsnSearchInput
        key={itemType}
        id={id}
        inputRef={inputRef}
        code={code}
        label={label}
        itemType={itemType}
        disabled={createHsn.isPending}
        errorId={error ? `${id}-error` : undefined}
        onSelect={selectOption}
        onAddCustom={(search) => {
          setCreating(true);
          setCreateErr(null);
          if (!newCode && /^\d{4,8}$/.test(search)) setNewCode(search);
        }}
      />
      {error && (
        <p id={`${id}-error`} role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      {createHsn.isPending && (
        <p role="status" className="text-sm text-muted-foreground">
          Saving HSN/SAC…
        </p>
      )}
      {createErr && (
        <p role="alert" className="text-sm text-destructive">
          {createErr}
        </p>
      )}
      {creating && (
        <fieldset
          disabled={createHsn.isPending}
          className="flex flex-col gap-3 rounded-md border border-border p-3"
        >
          <legend className="px-1 text-sm font-medium">
            Add custom HSN/SAC
          </legend>
          <div className="grid gap-2 sm:grid-cols-3">
            <div>
              <label
                htmlFor={`${id}-custom-code`}
                className="block text-xs font-medium"
              >
                Code (4–8 digits) *
              </label>
              <Input
                id={`${id}-custom-code`}
                inputMode="numeric"
                value={newCode}
                onChange={(event) => setNewCode(event.target.value)}
                className="mt-1"
              />
            </div>
            <div>
              <label
                htmlFor={`${id}-custom-description`}
                className="block text-xs font-medium"
              >
                Description *
              </label>
              <Input
                id={`${id}-custom-description`}
                value={newDesc}
                onChange={(event) => setNewDesc(event.target.value)}
                className="mt-1"
              />
            </div>
            <div>
              <label
                htmlFor={`${id}-custom-rate`}
                className="block text-xs font-medium"
              >
                Default rate
              </label>
              <Select
                value={newRateId}
                onValueChange={(value) => setNewRateId(value ?? "")}
                items={customRateItems}
                disabled={createHsn.isPending}
              >
                <SelectTrigger id={`${id}-custom-rate`} className="mt-1 w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {customRateItems.map(({ value, label }) => (
                      <SelectItem key={value} value={value}>
                        {label}
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>
            </div>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button type="button" onClick={createCustomHsn}>
              Save HSN/SAC
            </Button>
            <Button
              type="button"
              variant="ghost"
              onClick={() => {
                setCreating(false);
                setCreateErr(null);
                inputRef.current?.focus();
              }}
            >
              Cancel
            </Button>
          </div>
        </fieldset>
      )}
    </div>
  );
}
