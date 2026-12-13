// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useEffect, useState } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { z } from "zod";
import { Input } from "@/components/ui/input";
import {
  useExportGstPortalJson,
  useSalesInvoiceDetail,
} from "@/features/sales/api/sales-api";
import { IpcError } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";

const roadTransportSchema = z.object({
  vehicle_number: z
    .string()
    .transform((value) => value.trim().replace(/[ -]/g, "").toUpperCase())
    .pipe(
      z
        .string()
        .regex(
          /^[A-Z0-9]{1,15}$/,
          "Enter a valid vehicle number (up to 15 letters and digits).",
        ),
    ),
  distance_km: z
    .number({ error: "Enter the distance in kilometres." })
    .int("Enter a whole number of kilometres.")
    .min(1, "Distance must be at least 1 km.")
    .max(4000, "Distance cannot exceed 4,000 km."),
  confirm_standalone: z.boolean().refine((confirmed) => confirmed, {
    message: "Confirm the supplier is not IRN-enabled for this transaction.",
  }),
});

type RoadTransport = z.infer<typeof roadTransportSchema>;

function exportErrorMessage(error: unknown) {
  if (error instanceof IpcError) {
    switch (error.code) {
      case "IPC_UNAVAILABLE":
        return "The application service is unavailable. Restart the app and try again.";
      // GST export emits only curated messages for these codes, never raw provider or file errors.
      case "GST_EXPORT_VALIDATION":
      case "EINVOICE_SNAPSHOT_MISSING":
      case "EINVOICE_SNAPSHOT_INVALID":
        return error.message;
      case "VALIDATION_ERROR":
        return "This invoice or its transport details could not be exported for the selected portal. Check the issued invoice and any transport details.";
    }
  }
  return "Unable to save GST portal JSON. Check the export details and that the destination is writable, then try again.";
}

export function GstPortalExport({
  scope,
  invoiceId,
  supportsRoadExport,
  embedded = false,
}: {
  scope: QueryScope;
  invoiceId: string;
  supportsRoadExport: boolean;
  embedded?: boolean;
}) {
  const id = useId();
  const [roadOpen, setRoadOpen] = useState(false);
  const mutation = useExportGstPortalJson();
  const invoiceQuery = useSalesInvoiceDetail(scope, invoiceId);
  const transport = invoiceQuery.data?.transport ?? null;
  const {
    register,
    handleSubmit,
    reset,
    formState: { errors, isSubmitting },
  } = useForm<RoadTransport>({
    resolver: zodResolver(roadTransportSchema),
    defaultValues: { vehicle_number: "", distance_km: 0, confirm_standalone: false },
  });
  const busy = mutation.isPending || isSubmitting;

  useEffect(() => {
    if (!transport) return;
    reset({
      vehicle_number: transport.vehicle_no ?? "",
      distance_km: transport.distance_km ?? 0,
      confirm_standalone: false,
    });
  }, [transport, reset]);

  function save(transportInput: RoadTransport | null) {
    const transport = transportInput
      ? {
          ...transportInput,
          transporter_name: invoiceQuery.data?.transport?.transporter_name ?? null,
          transporter_id: invoiceQuery.data?.transport?.transporter_id ?? null,
          transport_mode: invoiceQuery.data?.transport?.transport_mode ?? null,
          vehicle_type: invoiceQuery.data?.transport?.vehicle_type ?? null,
          transport_doc_no: invoiceQuery.data?.transport?.transport_doc_no ?? null,
          transport_doc_date:
            invoiceQuery.data?.transport?.transport_doc_date ?? null,
        }
      : null;
    mutation.mutate(
      {
        invoice_id: invoiceId,
        business_id: scope.businessId,
        financial_year_id: scope.financialYearId,
        transport,
      },
      {
        onSuccess: (saved: boolean) => {
          if (saved && transport) reset();
        },
      },
    );
  }

  return (
    <section
      className={
        embedded
          ? "min-w-0 space-y-3 border-t border-border bg-muted/20 p-4 text-sm sm:p-5 md:border-s md:border-t-0"
          : "diagnostic space-y-3 text-sm"
      }
      aria-labelledby={`${id}-title`}
    >
      <h2 id={`${id}-title`} className={embedded ? "m-0 text-base" : undefined}>
        GST portal JSON
      </h2>
      <p className={embedded ? "m-0 leading-relaxed" : undefined}>
        Exporting only prepares a file. It does not determine whether filing is
        required, submit anything, generate an IRN (Invoice Reference Number) or
        e-way bill, or authorize movement of goods. An invoice that requires an
        IRN is not made valid by export. Save the file securely and upload it
        only to the official portal.
      </p>
      <p className={embedded ? "m-0 leading-relaxed" : undefined}>
        For e-invoicing, use <strong>e-Invoice → Bulk Upload</strong> on NIC
        IRP1. If the supplier is IRN-enabled for this transaction, obtain the
        IRN first and generate any required e-way bill by IRN, not by standalone
        upload.
      </p>
      <div className="mt-4 flex flex-wrap gap-3">
        <button
          type="button"
          className="min-h-11"
          disabled={busy}
          onClick={() => save(null)}
        >
          Export IRP JSON
        </button>
        {supportsRoadExport && (
          <button
            type="button"
            className="min-h-11"
            disabled={busy}
            aria-expanded={roadOpen}
            onClick={() => {
              if (roadOpen) reset();
              setRoadOpen(!roadOpen);
            }}
          >
            {roadOpen
              ? "Hide road transport details"
              : "Standalone e-way bill export"}
          </button>
        )}
      </div>
      {supportsRoadExport && roadOpen && (
        <form
          noValidate
          onSubmit={handleSubmit(save)}
          className="space-y-3 border-t border-border pt-3"
        >
          <p>
            For a regular road consignment from supplier to buyer without
            assigning a transporter, use{" "}
            <strong>e-Waybill → Generate Bulk</strong> on the NIC e-way bill
            portal.
          </p>
          <fieldset disabled={busy} className="space-y-3">
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="space-y-1">
                <label htmlFor={`${id}-vehicle`}>Vehicle number</label>
                <Input
                  id={`${id}-vehicle`}
                  autoCapitalize="characters"
                  autoComplete="off"
                  aria-invalid={Boolean(errors.vehicle_number)}
                  aria-describedby={
                    errors.vehicle_number ? `${id}-vehicle-error` : undefined
                  }
                  {...register("vehicle_number")}
                />
                {errors.vehicle_number && (
                  <p
                    id={`${id}-vehicle-error`}
                    role="alert"
                    className="text-destructive"
                  >
                    {errors.vehicle_number.message}
                  </p>
                )}
              </div>
              <div className="space-y-1">
                <label htmlFor={`${id}-distance`}>Distance (km)</label>
                <Input
                  id={`${id}-distance`}
                  type="number"
                  inputMode="numeric"
                  min={1}
                  max={4000}
                  step={1}
                  aria-invalid={Boolean(errors.distance_km)}
                  aria-describedby={
                    errors.distance_km ? `${id}-distance-error` : undefined
                  }
                  {...register("distance_km", { valueAsNumber: true })}
                />
                {errors.distance_km && (
                  <p
                    id={`${id}-distance-error`}
                    role="alert"
                    className="text-destructive"
                  >
                    {errors.distance_km.message}
                  </p>
                )}
              </div>
            </div>
            <div>
              <label className="flex min-h-11 items-center gap-2">
                <input
                  type="checkbox"
                  aria-invalid={Boolean(errors.confirm_standalone)}
                  aria-describedby={
                    errors.confirm_standalone
                      ? `${id}-confirm-error`
                      : undefined
                  }
                  {...register("confirm_standalone")}
                />
                I confirm the supplier is not IRN-enabled for this transaction.
              </label>
              {errors.confirm_standalone && (
                <p
                  id={`${id}-confirm-error`}
                  role="alert"
                  className="text-destructive"
                >
                  {errors.confirm_standalone.message}
                </p>
              )}
            </div>
            <button type="submit" className="min-h-11">
              Export standalone e-way bill JSON
            </button>
          </fieldset>
        </form>
      )}
      {mutation.isPending && <p role="status">Preparing export…</p>}
      {mutation.isSuccess && (
        <p role="status">
          {mutation.data
            ? `${mutation.variables.transport ? "Standalone e-way bill" : "IRP"} JSON saved.`
            : "Save cancelled. No file was saved."}
        </p>
      )}
      {mutation.isError && (
        <p role="alert" className="text-destructive">
          {exportErrorMessage(mutation.error)}
        </p>
      )}
    </section>
  );
}
