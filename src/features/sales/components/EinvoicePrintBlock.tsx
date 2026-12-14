// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QrCode } from "lucide-react";
import type { EinvoiceRegistrationDto } from "@/types/generated/bindings";

interface EinvoicePrintBlockProps {
  /** Undefined/null when the invoice has no imported IRP registration. */
  registration: EinvoiceRegistrationDto | null | undefined;
  /** Offline SVG data URL for the signed QR. Null hides the image only. */
  qrSrc?: string | null;
}

/**
 * Appended after every sales print layout, including 80 mm thermal, so one
 * component covers all templates. Renders nothing until an IRN is imported.
 */
export function EinvoicePrintBlock({
  registration,
  qrSrc,
}: EinvoicePrintBlockProps) {
  if (!registration?.irn) return null;

  const irnShort = registration.irn.slice(0, 12);

  return (
    <section
      aria-label="e-Invoice"
      data-testid="einvoice-print-block"
      className="mt-3 rounded border border-slate-300 bg-white p-2 text-[10px] leading-tight text-slate-900 print:mt-2"
    >
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <h3 className="m-0 flex items-center gap-1 text-[11px] font-semibold">
            <QrCode aria-hidden="true" className="size-3.5 shrink-0" />
            e-Invoice
          </h3>
          <p
            data-testid="einvoice-irn"
            className="m-0 mt-1 font-mono text-[9px] break-all"
          >
            <span className="font-semibold">IRN: </span>
            {registration.irn}
          </p>
          <p className="m-0 mt-1">
            <span className="font-semibold">Ack No:</span>{" "}
            {registration.ack_no} /{" "}
            <span className="font-semibold">Ack Date:</span>{" "}
            {registration.ack_date}
          </p>
          {registration.verification_status === "unverified_no_key" && (
            <p className="m-0 mt-1 text-[9px] text-slate-600">
              Signature unverified — public key not available offline
            </p>
          )}
        </div>
        {qrSrc && (
          <img
            src={qrSrc}
            alt={`Signed e-Invoice QR for IRN ${irnShort}`}
            className="size-20 shrink-0"
          />
        )}
      </div>
    </section>
  );
}
