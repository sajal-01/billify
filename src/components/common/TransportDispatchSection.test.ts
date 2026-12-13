// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import {
  BH_VEHICLE_NO_REGEX,
  DRIVER_MOBILE_REGEX,
  EWAY_BILL_NO_REGEX,
  VEHICLE_NO_REGEX,
  normalizeVehicleNo,
  transportWarnings,
} from "./TransportDispatchSection";

function emptyTransportForm() {
  return {
    transporter_name: "",
    transporter_id: "",
    transport_mode: "" as const,
    vehicle_no: "",
    vehicle_type: "" as const,
    driver_name: "",
    driver_mobile: "",
    transport_doc_type: "" as const,
    transport_doc_no: "",
    transport_doc_date: "",
    dispatch_from: "",
    destination: "",
    eway_bill_no: "",
    eway_bill_valid_until: "",
    supplier_ref: "",
    other_ref: "",
    distance_km: "",
  };
}

describe("transport format checks", () => {
  it.each([
    "MH12AB1234",
    "KA01A1234",
    "DL1CAB1234",
    "22BH1234A",
    "07BH1234AB",
  ])("accepts %s", (value) => {
    const normalized = normalizeVehicleNo(value);
    expect(
      VEHICLE_NO_REGEX.test(normalized) || BH_VEHICLE_NO_REGEX.test(normalized),
    ).toBe(true);
  });

  it.each(["MH12AB123", "12BH1234", "ABC1234", "MH-12-AB-1234X"])(
    "warns for %s",
    (value) => {
      expect(
        transportWarnings({ ...emptyTransportForm(), vehicle_no: value }),
      ).not.toHaveLength(0);
    },
  );

  it("normalizes spaces and hyphens", () => {
    expect(normalizeVehicleNo(" mh-12 ab 1234 ")).toBe("MH12AB1234");
  });

  it("checks mobile and e-way format", () => {
    expect(DRIVER_MOBILE_REGEX.test("9876543210")).toBe(true);
    expect(DRIVER_MOBILE_REGEX.test("5876543210")).toBe(false);
    expect(EWAY_BILL_NO_REGEX.test("123456789012")).toBe(true);
    expect(EWAY_BILL_NO_REGEX.test("12345678901")).toBe(false);
    expect(
      transportWarnings({
        ...emptyTransportForm(),
        driver_mobile: "12345",
        eway_bill_no: "123",
      }),
    ).toHaveLength(2);
  });
});
