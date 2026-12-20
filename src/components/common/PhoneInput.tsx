// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  DEFAULT_PHONE_COUNTRY_ISO,
  PHONE_COUNTRIES,
  formatPhoneValue,
  getPhoneCountry,
  parsePhoneValue,
} from "@/lib/phone";

const countryOptions = PHONE_COUNTRIES.map(({ iso, name, dialCode }) => ({
  value: iso,
  label: `${name} (${dialCode})`,
}));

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

  const [focused, setFocused] = useState(false);
  const visibleError = focused ? undefined : error;
  const parsed = parsePhoneValue(value);
  const activeIso = value.trim().startsWith("+")
    ? parsed.countryIso
    : selectedIso;
  const activeCountry = getPhoneCountry(activeIso);
  const localNumber = parsed.localNumber;

  return (
    <div
      className="min-w-0"
      onFocus={() => setFocused(true)}
      onBlur={(event) => {
        if (
          event.currentTarget.contains(event.relatedTarget) ||
          document
            .getElementById(`${id}_country_options`)
            ?.contains(event.relatedTarget)
        )
          return;
        setFocused(false);
        onBlur?.();
      }}
    >
      <label htmlFor={id} className="block text-sm font-medium">
        {label}
      </label>
      <div className="mt-1 flex flex-wrap gap-2">
        <div className="relative w-32 max-w-full shrink-0">
          <Select
            items={countryOptions}
            value={activeCountry.iso}
            disabled={disabled}
            onValueChange={(iso) => {
              if (!iso) return;
              const nextCountry = getPhoneCountry(iso);
              setSelectedIso(nextCountry.iso);
              if (localNumber) {
                onChange(formatPhoneValue(nextCountry.dialCode, localNumber));
              }
            }}
          >
            <SelectTrigger
              id={`${id}_country`}
              aria-label={`${label} country code`}
              className="min-h-11 w-full"
            >
              <SelectValue>
                {activeCountry.iso} ({activeCountry.dialCode})
              </SelectValue>
            </SelectTrigger>
            <SelectContent id={`${id}_country_options`}>
              <SelectGroup>
                {countryOptions.map(({ value, label }) => (
                  <SelectItem key={value} value={value}>
                    {label}
                  </SelectItem>
                ))}
              </SelectGroup>
            </SelectContent>
          </Select>
        </div>
        <input
          id={id}
          type="tel"
          inputMode="numeric"
          autoComplete="tel-national"
          maxLength={15}
          disabled={disabled}
          placeholder={activeCountry.placeholder}
          value={localNumber}
          aria-invalid={visibleError ? true : undefined}
          aria-describedby={visibleError ? `${id}_error` : undefined}
          onChange={(e) => {
            const cleaned = e.target.value.replace(/[^0-9]/g, "");
            onChange(formatPhoneValue(activeCountry.dialCode, cleaned));
          }}

          className="min-h-11 min-w-0 grow basis-24 rounded-md border border-input bg-background px-3 py-2"
        />
      </div>
      {visibleError && (
        <p
          id={`${id}_error`}
          role="alert"
          className="mt-1 text-sm text-destructive"
        >
          {visibleError}
        </p>
      )}
    </div>
  );
}
