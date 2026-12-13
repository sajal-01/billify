// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ConstructionLineInput_Serialize } from "@/types/generated/bindings";

/** Construction role presets. Column visibility is resolved from these. */
export const CONSTRUCTION_ROLE_PRESETS = [
  { id: "contractor", label: "Contractor (full scope)" },
  { id: "subcontractor", label: "Sub-contractor (one trade)" },
  { id: "material_supplier", label: "Material supplier" },
] as const;

export type ConstructionRolePreset =
  (typeof CONSTRUCTION_ROLE_PRESETS)[number]["id"];

/** Default group headers created by each role preset. */
export const ROLE_PRESET_GROUPS: Record<
  ConstructionRolePreset,
  Array<{ group_kind: string; label: string }>
> = {
  contractor: [
    { group_kind: "material", label: "Material" },
    { group_kind: "labour", label: "Labour" },
    { group_kind: "equipment", label: "Equipment hire" },
    { group_kind: "subcontract", label: "Sub-contract" },
    { group_kind: "extras", label: "Extras" },
  ],
  subcontractor: [
    { group_kind: "labour", label: "Labour" },
    { group_kind: "material", label: "Material supplied" },
    { group_kind: "extras", label: "Extras" },
  ],
  material_supplier: [
    { group_kind: "material", label: "Material" },
    { group_kind: "extras", label: "Delivery & extras" },
  ],
};

export const CONSTRUCTION_GROUP_KINDS = [
  "material",
  "labour",
  "equipment",
  "subcontract",
  "extras",
  "custom",
] as const;

export const CONSTRUCTION_BILL_TYPES = [
  "running",
  "final",
  "advance",
  "material_supply",
  "variation",
] as const;

/**
 * Site-extras quick-add chips. Data-driven: add rows here to change the
 * presets shown to every business without touching the form logic.
 */
export const SITE_EXTRAS_PRESETS = [
  { item_name: "Fasteners and consumables", unit_code: "LS", default_rate: "0.00" },
  { item_name: "Curing and site protection", unit_code: "LS", default_rate: "0.00" },
  { item_name: "Debris removal / cleaning", unit_code: "LS", default_rate: "0.00" },
  { item_name: "Rework and rectification", unit_code: "LS", default_rate: "0.00" },
  { item_name: "Site electricity and water", unit_code: "LS", default_rate: "0.00" },
] as const;

/** Parse a quantity string with up to three decimals into thousandths. */
export function qtyToThousandths(raw: string | null | undefined): number | null {
  const value = (raw ?? "").trim();
  if (!value) return 0;
  const [whole = "", frac = ""] = value.split(".");
  if (!/^\d+$/.test(whole) || (frac && !/^\d{1,3}$/.test(frac))) return null;
  return parseInt(whole, 10) * 1000 + parseInt(frac.padEnd(3, "0"), 10);
}

export function thousandthsToQty(value: number): string {
  const whole = Math.trunc(value / 1000);
  const frac = Math.abs(value % 1000);
  if (frac === 0) return String(whole);
  return `${whole}.${String(frac).padStart(3, "0").replace(/0+$/, "")}`;
}

export function cumulativeQty(
  previous: string | null | undefined,
  thisBill: string | null | undefined,
): number | null {
  const prev = qtyToThousandths(previous);
  const current = qtyToThousandths(thisBill);
  if (prev === null || current === null) return null;
  return prev + current;
}

export function exceedsContract(
  previous: string | null | undefined,
  thisBill: string | null | undefined,
  contract: string | null | undefined,
  isVariation: boolean,
): boolean {
  if (isVariation) return false;
  const limit = qtyToThousandths(contract);
  const cumulative = cumulativeQty(previous, thisBill);
  if (limit === null || cumulative === null || limit <= 0) return false;
  return cumulative > limit;
}

export function percentComplete(
  previous: string | null | undefined,
  thisBill: string | null | undefined,
  contract: string | null | undefined,
): string {
  const limit = qtyToThousandths(contract);
  const cumulative = cumulativeQty(previous, thisBill);
  if (!limit || cumulative === null) return "0";
  const bps = Math.round((cumulative * 10000) / limit);
  return (bps / 100).toFixed(2);
}

/**
 * Build the server input for construction details. `this_bill_qty` defaults to
 * the invoice line quantity so the form only needs one quantity column.
 */
export function buildConstructionLineInputs(
  detailLines: Array<{
    group_id?: string;
    boq_item_no?: string;
    contract_qty?: string;
    this_bill_qty?: string;
    is_variation?: boolean;
  }>,
  invoiceLines: Array<{ quantity?: string }>,
): ConstructionLineInput_Serialize[] {
  return detailLines.map((line, index) => ({
    line_no: index + 1,
    group_id: line.group_id?.trim() || null,
    boq_item_no: line.boq_item_no?.trim() || null,
    contract_qty: line.contract_qty?.trim() || null,
    this_bill_qty:
      line.this_bill_qty?.trim() ||
      invoiceLines[index]?.quantity?.trim() ||
      null,
    is_variation: Boolean(line.is_variation),
  }));
}

/** Sum line totals per group id using integer paise strings. */
export function groupSubtotalsByPaise(
  lines: Array<{ groupId: string; paise: bigint }>,
): Map<string, bigint> {
  const totals = new Map<string, bigint>();
  for (const line of lines) {
    if (!line.groupId) continue;
    totals.set(line.groupId, (totals.get(line.groupId) ?? 0n) + line.paise);
  }
  return totals;
}
