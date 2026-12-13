// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import {
  useWatch,
  type Control,
  type UseFormRegister,
} from "react-hook-form";
import type { SalesInvoiceFormValues } from "@/features/sales/schemas/sales-schema";

export const VEHICLE_NO_REGEX = /^[A-Z]{2}[0-9]{1,2}[A-Z]{0,3}[0-9]{4}$/;
export const BH_VEHICLE_NO_REGEX = /^[0-9]{2}BH[0-9]{4}[A-Z]{1,2}$/;
export const EWAY_BILL_NO_REGEX = /^[0-9]{12}$/;
export const DRIVER_MOBILE_REGEX = /^[6-9][0-9]{9}$/;

export function normalizeVehicleNo(value: string): string {
  return value.replace(/[\s-]/g, "").toUpperCase();
}

export function transportWarnings(
  transport: Partial<SalesInvoiceFormValues["transport"]>,
): string[] {
  const warnings: string[] = [];
  const vehicle = normalizeVehicleNo(transport.vehicle_no ?? "");
  if (vehicle && !VEHICLE_NO_REGEX.test(vehicle) && !BH_VEHICLE_NO_REGEX.test(vehicle)) {
    warnings.push(
      "Vehicle number does not match a standard or BH-series Indian plate. You can still save.",
    );
  }
  const mobile = (transport.driver_mobile ?? "").trim();
  if (mobile && !DRIVER_MOBILE_REGEX.test(mobile)) {
    warnings.push(
      "Driver mobile should be 10 digits starting with 6–9. You can still save.",
    );
  }
  const eway = (transport.eway_bill_no ?? "").trim();
  if (eway && !EWAY_BILL_NO_REGEX.test(eway)) {
    warnings.push("E-way bill number is usually 12 digits. You can still save.");
  }
  const distance = (transport.distance_km ?? "").trim();
  if (distance && (!/^\d+$/.test(distance) || Number(distance) < 1 || Number(distance) > 4000)) {
    warnings.push("Distance should be between 1 and 4000 km.");
  }
  return warnings;
}

interface Props {
  control: Control<SalesInvoiceFormValues>;
  register: UseFormRegister<SalesInvoiceFormValues>;
  defaultOpen: boolean;
}

export function TransportDispatchSection({
  control,
  register,
  defaultOpen,
}: Props) {
  const transport = useWatch({ control, name: "transport" });
  const [manualOpen, setManualOpen] = useState<boolean | null>(null);
  const open = manualOpen ?? defaultOpen;

  const warnings = transport ? transportWarnings(transport) : [];
  const field = (
    name: keyof SalesInvoiceFormValues["transport"],
    label: string,
    options?: { placeholder?: string; type?: string },
  ) => (
    <div>
      <label htmlFor={`transport_${String(name)}`} className="block text-xs font-medium">
        {label}
      </label>
      <input
        id={`transport_${String(name)}`}
        type={options?.type ?? "text"}
        placeholder={options?.placeholder}
        className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
        {...register(`transport.${name}`)}
      />
    </div>
  );

  return (
    <section className="diagnostic space-y-3" aria-label="Transport and dispatch">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="m-0">Transport &amp; dispatch</h2>
          <p className="m-0 text-xs text-muted-foreground">
            Optional. Shared by the invoice and, later, the delivery challan.
          </p>
        </div>
        <button
          type="button"
          className="min-h-10 text-xs"
          aria-expanded={open}
          onClick={() => setManualOpen(!open)}
        >
          {open ? "Hide transport details" : "Show transport details"}
        </button>
      </div>

      {open && transport && (
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
          {field("transporter_name", "Transporter name")}
          {field("transporter_id", "Transporter GSTIN / TRANSIN")}
          <div>
            <label htmlFor="transport_mode" className="block text-xs font-medium">
              Transport mode
            </label>
            <select
              id="transport_mode"
              className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              {...register("transport.transport_mode")}
            >
              <option value="">Not specified</option>
              <option value="road">Road</option>
              <option value="rail">Rail</option>
              <option value="air">Air</option>
              <option value="ship">Ship</option>
            </select>
          </div>
          {field("vehicle_no", "Vehicle number", { placeholder: "MH12AB1234" })}
          <div>
            <label htmlFor="vehicle_type" className="block text-xs font-medium">
              Vehicle type
            </label>
            <select
              id="vehicle_type"
              className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              {...register("transport.vehicle_type")}
            >
              <option value="">Not specified</option>
              <option value="regular">Regular</option>
              <option value="over_dimensional">Over-dimensional</option>
            </select>
          </div>
          {field("driver_name", "Driver name")}
          {field("driver_mobile", "Driver mobile", { placeholder: "9876543210" })}
          <div>
            <label htmlFor="transport_doc_type" className="block text-xs font-medium">
              Transport document
            </label>
            <select
              id="transport_doc_type"
              className="mt-1 min-h-10 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm"
              {...register("transport.transport_doc_type")}
            >
              <option value="">Not specified</option>
              <option value="lr">LR — Lorry receipt</option>
              <option value="rr">RR — Railway receipt</option>
              <option value="awb">AWB — Air waybill</option>
              <option value="bl">BL — Bill of lading</option>
            </select>
          </div>
          {field("transport_doc_no", "Transport document no.")}
          {field("transport_doc_date", "Transport document date", { type: "date" })}
          {field("dispatch_from", "Dispatch from")}
          {field("destination", "Destination")}
          {field("eway_bill_no", "E-way bill no.", { placeholder: "12 digits" })}
          {field("eway_bill_valid_until", "E-way bill valid until", { type: "date" })}
          {field("supplier_ref", "Supplier's reference")}
          {field("other_ref", "Other reference")}
          {field("distance_km", "Distance (km)", { placeholder: "e.g. 120" })}
        </div>
      )}

      {open && warnings.length > 0 && (
        <ul role="status" className="m-0 list-disc pl-5 text-xs text-amber-700">
          {warnings.map((warning) => (
            <li key={warning}>{warning}</li>
          ))}
        </ul>
      )}
    </section>
  );
}
