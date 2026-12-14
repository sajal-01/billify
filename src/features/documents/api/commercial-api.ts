// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { type QueryScope } from "@/lib/ipc/query-keys";
import { salesKeys } from "@/features/sales/api/query-keys";
import type { SalesInvoiceFormValues } from "@/features/sales/schemas/sales-schema";
import { commercialDocTypes } from "@/features/sales/schemas/sales-schema";
import {
  commands,
  type CommercialDetailsDto,
  type CommercialDetailsDto_Deserialize,
  type SaveCommercialDetailsInput,
} from "@/types/generated/bindings";

export const commercialKeys = {
  all: ["documents", "commercial"] as const,
  detail: (docType: string, id: string) =>
    [...commercialKeys.all, docType, id] as const,
};

export function isCommercialDocType(
  docType: string | null | undefined,
): boolean {
  return (commercialDocTypes as readonly string[]).includes(docType ?? "");
}

function trimmedOrNull(value: string | null | undefined): string | null {
  const trimmed = (value ?? "").trim();
  return trimmed === "" ? null : trimmed;
}

function wholeNumberOrNull(value: string | null | undefined): number | null {
  const trimmed = (value ?? "").trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isSafeInteger(parsed) ? parsed : null;
}

/**
 * Map the snake_case form fields to the Rust `CommercialDetailsDto` shape.
 * Money and percentage values stay decimal strings so no float arithmetic
 * happens in the frontend. Fields the form does not own (workflow state,
 * revision, receiver acknowledgement, PO-only values) are carried over from
 * the loaded commercial snapshot.
 */
export function formToCommercialDetails(
  form: SalesInvoiceFormValues,
  existing?: CommercialDetailsDto | null,
): CommercialDetailsDto_Deserialize {
  return {
    ...(existing ?? {}),
    workflow_status: existing?.workflow_status ?? "draft",
    valid_until: trimmedOrNull(form.valid_until),
    purpose: trimmedOrNull(form.purpose),
    reference_quotation_id: trimmedOrNull(form.reference_quotation_id),
    reference_text: trimmedOrNull(form.reference_text),
    advance_requested: (form.advance_requested ?? "").trim(),
    advance_requested_percent: (form.advance_requested_percent ?? "").trim(),
    advance_due_date: trimmedOrNull(form.advance_due_date),
    early_pay_discount_percent: (
      form.early_pay_discount_percent ?? ""
    ).trim(),
    early_pay_within_days: wholeNumberOrNull(form.early_pay_within_days),
    revision: existing?.revision ?? 0,
    lock_quoted_prices: Boolean(form.lock_quoted_prices),
    enquiry_ref: trimmedOrNull(form.enquiry_ref),
    enquiry_date: trimmedOrNull(form.enquiry_date),
    kind_attention: trimmedOrNull(form.kind_attention),
    subject: trimmedOrNull(form.subject),
    project_name: trimmedOrNull(form.project_name),
    delivery_time: trimmedOrNull(form.delivery_time),
    delivery_basis: trimmedOrNull(form.delivery_basis),
    payment_terms_text: trimmedOrNull(form.payment_terms_text),
    gst_basis: trimmedOrNull(form.gst_basis),
    warranty_text: trimmedOrNull(form.warranty_text),
    inclusions_text: trimmedOrNull(form.inclusions_text),
    exclusions_text: trimmedOrNull(form.exclusions_text),
    challan_purpose: trimmedOrNull(form.challan_purpose),
    consignee_type: trimmedOrNull(form.consignee_type),
    ship_from_address: trimmedOrNull(form.ship_from_address),
    ship_to_address: trimmedOrNull(form.ship_to_address),
    expected_return_date: trimmedOrNull(form.expected_return_date),
    reference_doc: trimmedOrNull(form.reference_doc),
    packages: wholeNumberOrNull(form.packages),
    gross_weight: trimmedOrNull(form.gross_weight),
    net_weight: trimmedOrNull(form.net_weight),
    consignment_value: existing?.consignment_value ?? "0.00",
    advance_percent: existing?.advance_percent ?? "0",
    net_days: existing?.net_days ?? null,
    test_certificate_required: existing?.test_certificate_required ?? false,
    po_lines: existing?.po_lines ?? [],
  };
}

export function useCommercialDetails(
  docType: string | null | undefined,
  id: string | null | undefined,
) {
  return useQuery({
    queryKey: commercialKeys.detail(docType ?? "", id ?? ""),
    queryFn: () =>
      unwrapCommand(commands.getCommercialDetails(docType ?? "", id ?? "")),
    enabled: Boolean(docType && id),
  });
}

export function useSaveCommercialDetails(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveCommercialDetailsInput) =>
      unwrapCommand(commands.saveCommercialDetails(input)),
    onSuccess: (_data, input) => {
      void queryClient.invalidateQueries({
        queryKey: commercialKeys.detail(input.doc_type, input.id),
      });
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}
