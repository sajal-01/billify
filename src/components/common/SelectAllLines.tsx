// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

export function SelectAllLines({
  all,
  mixed,
  disabled,
  onChange,
  label = "Select all line items",
}: {
  all: boolean;
  mixed: boolean;
  disabled: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
}) {
  return (
    <input
      type="checkbox"
      aria-label={label}
      checked={all}
      ref={(element) => {
        if (element) element.indeterminate = mixed;
      }}
      disabled={disabled}
      onChange={(event) => onChange(event.currentTarget.checked)}
      className="size-4 cursor-pointer align-middle disabled:cursor-not-allowed"
    />
  );
}
