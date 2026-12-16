// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

function decimalParts(value: string) {
  if (
    typeof value !== "string" ||
    !/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(value)
  ) {
    throw new TypeError("Expected an ungrouped decimal string");
  }
  const negative = value.startsWith("-");
  const [integer, fraction = ""] = (negative ? value.slice(1) : value).split(
    ".",
  );
  return { negative, integer, fraction };
}

function groupIndian(integer: string): string {
  if (integer.length <= 3) return integer;
  return `${integer.slice(0, -3).replace(/\B(?=(\d{2})+(?!\d))/g, ",")},${integer.slice(-3)}`;
}

/** Exact rupee decimal string, not paise. Reject excess precision; never round. */
export function formatINR(value: string): string {
  const { negative, integer, fraction } = decimalParts(value);
  if (fraction.length > 2)
    throw new RangeError("Money supports at most two decimal places");
  const sign = negative && /[1-9]/.test(integer + fraction) ? "-" : "";
  return `${sign}₹${groupIndian(integer)}.${fraction.padEnd(2, "0")}`;
}

/**
 * Compares two ungrouped decimal strings exactly, without floats. Returns a
 * negative number when `a < b`, zero when equal, positive when `a > b`.
 * Used by the billing screen for price-versus-cost checks.
 */
export function compareDecimalStrings(a: string, b: string): number {
  const left = decimalParts(a);
  const right = decimalParts(b);
  const scale = (part: { integer: string; fraction: string }) =>
    `${part.integer}.${part.fraction.padEnd(6, "0")}`;
  if (left.fraction.length > 6 || right.fraction.length > 6) {
    throw new RangeError("Comparison supports at most six decimal places");
  }
  const l = BigInt(scale(left).replace(".", ""));
  const r = BigInt(scale(right).replace(".", ""));
  if (left.negative) {
    return l === r ? 0 : r < l ? 1 : -1;
  }
  if (right.negative && !/^0+$/.test(right.integer + right.fraction)) {
    return 1;
  }
  return l === r ? 0 : l < r ? -1 : 1;
}

/** Preserve quantity precision without floating-point conversion. */
export function formatQuantity(value: string): string {
  const { negative, integer, fraction } = decimalParts(value);
  const sign = negative && /[1-9]/.test(integer + fraction) ? "-" : "";
  return `${sign}${groupIndian(integer)}${fraction ? `.${fraction}` : ""}`;
}

function calendarParts(value: string) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value))
    throw new TypeError("Expected YYYY-MM-DD");
  const [year, month, day] = value.split("-").map(Number);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  if (year < 1 || month < 1 || month > 12 || day < 1 || day > days[month - 1]) {
    throw new RangeError("Invalid calendar date");
  }
  return { year, month };
}

export function formatDate(value: string): string {
  calendarParts(value);
  return `${value.slice(8, 10)}/${value.slice(5, 7)}/${value.slice(0, 4)}`;
}

export function fyOf(date: string, startMonth = 4): string {
  if (!Number.isInteger(startMonth) || startMonth < 1 || startMonth > 12) {
    throw new RangeError("Financial year start month must be 1–12");
  }
  const { year, month } = calendarParts(date);
  const start = month < startMonth ? year - 1 : year;
  if (start < 1 || start >= 9999)
    throw new RangeError("Financial year outside supported calendar");
  return `${String(start).padStart(4, "0")}-${String(start + 1)
    .slice(-2)
    .padStart(2, "0")}`;
}

/** Non-money size label. Sizes arrive as decimal strings over IPC. */
export function formatBytes(value: string | null | undefined): string {
  if (value === null || value === undefined) return "Not available";
  const bytes = Number(value);
  if (!Number.isFinite(bytes) || bytes < 0) return "Not available";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let size = bytes / 1024;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(1)} ${units[unit]}`;
}
