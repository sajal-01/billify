// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Combobox } from "@base-ui/react/combobox";
import { ChevronDownIcon, CheckIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

type SearchableComboboxProps = {
  value?: string;
  inputValue: string;
  onInputChange: (value: string) => void;
  onSelect: (value: string) => void;
  onClose: () => void;
  options: { value: string; label: ReactNode }[];
  status?: string;
  disabled?: boolean;
  inputProps: Pick<
    ComponentProps<typeof Combobox.Input>,
    | "id"
    | "placeholder"
    | "ref"
    | "onFocus"
    | "aria-invalid"
    | "aria-describedby"
  >;
};

export function SearchableCombobox({
  value,
  inputValue,
  onInputChange,
  onSelect,
  onClose,
  options,
  status,
  disabled,
  inputProps,
}: SearchableComboboxProps) {
  return (
    <Combobox.Root
      items={options.map((option) => option.value)}
      filter={null}
      value={value ?? null}

      inputValue={inputValue}
      onInputValueChange={(text, details) => {
        if (details.reason === "input-change") {
          onInputChange(text);
        }
      }}
      onValueChange={(option) => {
        if (option !== null) onSelect(option);
      }}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      disabled={disabled}
    >
      <div className="relative min-w-0">
        <Combobox.Input
          {...inputProps}
          autoComplete="off"
          className="ui-field w-full min-w-0 truncate pe-10"
        />
        <Combobox.Trigger
          data-slot="combobox-trigger"
          aria-label="Show suggestions"
          className="ui-field absolute inset-y-0 end-0 flex w-10 items-center justify-center rounded-s-none rounded-e-md border-0 bg-transparent p-0 text-muted-foreground"
        >
          <ChevronDownIcon aria-hidden="true" className="size-4" />
        </Combobox.Trigger>
      </div>
      <Combobox.Portal>
        <Combobox.Positioner
          align="start"
          sideOffset={4}
          className="isolate z-50"
        >
          <Combobox.Popup className="max-h-[min(20rem,var(--available-height))] w-[min(24rem,var(--available-width))] min-w-[min(var(--anchor-width),var(--available-width))] overflow-auto rounded-lg border border-border bg-popover text-popover-foreground shadow-md">
            <Combobox.Status
              className={cn(
                "px-3 py-2 text-sm text-muted-foreground",
                !status && "sr-only",
              )}
            >
              {status}
            </Combobox.Status>
            <Combobox.List className="p-1 data-empty:p-0">
              {options.map((option) => (
                <Combobox.Item
                  key={option.value}
                  value={option.value}
                  className="relative flex min-h-9 cursor-default items-center rounded-md py-1.5 ps-2.5 pe-8 text-sm outline-hidden select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground pointer-coarse:min-h-11"
                >
                  {option.label}
                  <Combobox.ItemIndicator className="absolute end-2">
                    <CheckIcon aria-hidden="true" className="size-4" />
                  </Combobox.ItemIndicator>
                </Combobox.Item>
              ))}
            </Combobox.List>
          </Combobox.Popup>
        </Combobox.Positioner>
      </Combobox.Portal>
    </Combobox.Root>
  );
}
