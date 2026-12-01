// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

export type PhoneCountry = {
  iso: string;
  name: string;
  dialCode: string;
  minDigits: number;
  maxDigits: number;
  placeholder: string;
};

export const DEFAULT_PHONE_COUNTRY_ISO = "IN";

export const PHONE_COUNTRIES: readonly PhoneCountry[] = [
  {
    iso: "IN",
    name: "India",
    dialCode: "+91",
    minDigits: 10,
    maxDigits: 10,
    placeholder: "9876543210",
  },
  {
    iso: "US",
    name: "United States / Canada",
    dialCode: "+1",
    minDigits: 10,
    maxDigits: 10,
    placeholder: "2025550123",
  },
  {
    iso: "GB",
    name: "United Kingdom",
    dialCode: "+44",
    minDigits: 10,
    maxDigits: 11,
    placeholder: "7700900123",
  },
  {
    iso: "AE",
    name: "United Arab Emirates",
    dialCode: "+971",
    minDigits: 9,
    maxDigits: 9,
    placeholder: "501234567",
  },
  {
    iso: "SG",
    name: "Singapore",
    dialCode: "+65",
    minDigits: 8,
    maxDigits: 8,
    placeholder: "81234567",
  },
  {
    iso: "AU",
    name: "Australia",
    dialCode: "+61",
    minDigits: 9,
    maxDigits: 9,
    placeholder: "412345678",
  },
  {
    iso: "DE",
    name: "Germany",
    dialCode: "+49",
    minDigits: 10,
    maxDigits: 11,
    placeholder: "15123456789",
  },
  {
    iso: "SA",
    name: "Saudi Arabia",
    dialCode: "+966",
    minDigits: 9,
    maxDigits: 9,
    placeholder: "512345678",
  },
  {
    iso: "NP",
    name: "Nepal",
    dialCode: "+977",
    minDigits: 10,
    maxDigits: 10,
    placeholder: "9841234567",
  },
  {
    iso: "BD",
    name: "Bangladesh",
    dialCode: "+880",
    minDigits: 10,
    maxDigits: 10,
    placeholder: "1712345678",
  },
  {
    iso: "LK",
    name: "Sri Lanka",
    dialCode: "+94",
    minDigits: 9,
    maxDigits: 9,
    placeholder: "712345678",
  },
  {
    iso: "MY",
    name: "Malaysia",
    dialCode: "+60",
    minDigits: 9,
    maxDigits: 10,
    placeholder: "123456789",
  },
  {
    iso: "JP",
    name: "Japan",
    dialCode: "+81",
    minDigits: 10,
    maxDigits: 10,
    placeholder: "9012345678",
  },
] as const;

const COUNTRIES_BY_DIAL_DESC = [...PHONE_COUNTRIES].sort(
  (a, b) => b.dialCode.length - a.dialCode.length,
);

export function getPhoneCountry(iso: string): PhoneCountry {
  return (
    PHONE_COUNTRIES.find((c) => c.iso === iso) ?? PHONE_COUNTRIES[0]
  );
}

/**
 * Splits a stored phone string into `{ countryIso, dialCode, localNumber }`,
 * defaulting to India (+91) when no international prefix is present.
 */
export function parsePhoneValue(raw?: string | null): {
  countryIso: string;
  dialCode: string;
  localNumber: string;
} {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) {
    const def = PHONE_COUNTRIES[0];
    return { countryIso: def.iso, dialCode: def.dialCode, localNumber: "" };
  }
  if (trimmed.startsWith("+")) {
    const compact = trimmed.replace(/[\s()-]+/g, "");
    for (const country of COUNTRIES_BY_DIAL_DESC) {
      if (compact.startsWith(country.dialCode)) {
        return {
          countryIso: country.iso,
          dialCode: country.dialCode,
          localNumber: compact.slice(country.dialCode.length),
        };
      }
    }
  }
  const def = PHONE_COUNTRIES[0];
  return {
    countryIso: def.iso,
    dialCode: def.dialCode,
    localNumber: trimmed.replace(/[\s()-]+/g, ""),
  };
}

export function formatPhoneValue(dialCode: string, localNumber: string): string {
  const cleaned = localNumber.trim().replace(/[\s()-]+/g, "");
  if (!cleaned) return "";
  return `${dialCode} ${cleaned}`;
}

/**
 * Validates optional phone numbers against country-specific digit rules.
 * Returns `null` when valid or empty, or a descriptive error message otherwise.
 */
export function validatePhoneValue(raw?: string | null): string | null {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return null;

  if (trimmed.startsWith("+")) {
    const compact = trimmed.replace(/[\s()-]+/g, "");
    const matched = COUNTRIES_BY_DIAL_DESC.find((c) =>
      compact.startsWith(c.dialCode),
    );
    if (!matched) {
      return "Select a valid country code and enter a valid phone number.";
    }
    const local = compact.slice(matched.dialCode.length);
    return validateLocalDigits(matched, local);
  }

  return validateLocalDigits(
    PHONE_COUNTRIES[0],
    trimmed.replace(/[\s()-]+/g, ""),
  );
}

function validateLocalDigits(
  country: PhoneCountry,
  local: string,
): string | null {
  if (!/^\d+$/.test(local)) {
    return "Phone number can contain digits only.";
  }
  if (/^0+$/.test(local)) {
    return `Enter a valid phone number for ${country.name} (${country.dialCode}).`;
  }
  if (local.length < country.minDigits || local.length > country.maxDigits) {
    const rangeLabel =
      country.minDigits === country.maxDigits
        ? `${country.minDigits}-digit`
        : `${country.minDigits}–${country.maxDigits}-digit`;
    return `Enter a valid ${rangeLabel} phone number for ${country.name} (${country.dialCode}).`;
  }
  return null;
}
