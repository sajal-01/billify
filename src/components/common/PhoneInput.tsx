// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import {
  DEFAULT_PHONE_COUNTRY_ISO,
  PHONE_COUNTRIES,
  formatPhoneValue,
  getPhoneCountry,
  parsePhoneValue,
} from "@/lib/phone";

export type PhoneInputProps = {
  id: string;
  label?: string;
  value: string;
  onChange: (fullValue: string) => void;
  onBlur?: () => void;
  error?: string;
  disabled?: boolean;
};

/**
 * Country-code selector paired with a national phone number input (default India +91).
 */
export function PhoneInput({
  id,
  label = "Phone",
  value,
  onChange,
  onBlur,
  error,
  disabled,
}: PhoneInputProps) {
  const [selectedIso, setSelectedIso] = useState<string>(() => {
    const parsed = parsePhoneValue(value);
    return parsed.countryIso || DEFAULT_PHONE_COUNTRY_ISO;
  });

  const parsed = parsePhoneValue(value);
  const activeIso = value.trim().startsWith("+")
    ? parsed.countryIso
    : selectedIso;
  const activeCountry = getPhoneCountry(activeIso);
  const localNumber = parsed.localNumber;

  return (
    <div className="min-w-0">
      <label htmlFor={id} className="block text-sm font-medium">
        {label}
      </label>
      <div className="mt-1 flex flex-wrap gap-2">
        <select
          id={`${id}_country`}
          aria-label={`${label} country code`}
          value={activeCountry.iso}
          disabled={disabled}
          onChange={(e) => {
            const nextCountry = getPhoneCountry(e.target.value);
            setSelectedIso(nextCountry.iso);
            if (localNumber) {
              onChange(formatPhoneValue(nextCountry.dialCode, localNumber));
            }
          }}
          className="min-h-11 w-32 max-w-full shrink-0 rounded-md border border-input bg-background px-2 py-2 text-sm"
        >
          {PHONE_COUNTRIES.map((c) => (
            <option key={c.iso} value={c.iso}>
              {c.name} ({c.dialCode})
            </option>
          ))}
        </select>
        <input
          id={id}
          type="tel"
          inputMode="tel"
          autoComplete="tel-national"
          maxLength={15}
          disabled={disabled}
          placeholder={activeCountry.placeholder}
          value={localNumber}
          aria-invalid={error ? true : undefined}
          onChange={(e) => {
            const cleaned = e.target.value.replace(/[\s()-]+/g, "");
            onChange(formatPhoneValue(activeCountry.dialCode, cleaned));
          }}
          onBlur={onBlur}
          className="min-h-11 min-w-0 grow basis-24 rounded-md border border-input bg-background px-3 py-2"
        />
      </div>
      {error && (
        <p role="alert" className="mt-1 text-sm text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}
