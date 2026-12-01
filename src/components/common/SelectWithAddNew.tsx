// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";

/**
 * Sentinel option value reserved for triggering an "Add new" creation flow
 * from the first item of a dropdown without committing it to form state.
 */
export const ADD_NEW_DROPDOWN_VALUE = "__add_new__";

/**
 * Shared styling for the first "Add new" item inside searchable `Command`
 * dropdown lists so every dropdown renders it consistently.
 */
export const DROPDOWN_ADD_OPTION_CLASS =
  "mb-1 border-b border-border/60 font-medium text-primary";

export type SelectWithAddNewProps = {
  id: string;
  value: string;
  onChange: (value: string) => void;
  addNewLabel: string;
  onAddNew: () => void;
  placeholder?: string;
  disabled?: boolean;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  className?: string;
  children: ReactNode;
};

/**
 * Standardized native `<select>` dropdown whose first option launches an
 * "Add new" workflow while keeping the selected value on valid records.
 */
export function SelectWithAddNew({
  id,
  value,
  onChange,
  addNewLabel,
  onAddNew,
  placeholder,
  disabled,
  "aria-invalid": ariaInvalid,
  "aria-describedby": ariaDescribedBy,
  className = "mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2",
  children,
}: SelectWithAddNewProps) {
  return (
    <select
      id={id}
      value={value}
      disabled={disabled}
      aria-invalid={ariaInvalid}
      aria-describedby={ariaDescribedBy}
      onChange={(e) => {
        const next = e.target.value;
        if (next === ADD_NEW_DROPDOWN_VALUE) {
          e.target.value = value;
          onAddNew();
          return;
        }
        onChange(next);
      }}
      className={className}
    >
      <option value={ADD_NEW_DROPDOWN_VALUE}>{addNewLabel}</option>
      {placeholder !== undefined && <option value="">{placeholder}</option>}
      {children}
    </select>
  );
}
