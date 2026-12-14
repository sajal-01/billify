// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useId, useRef, useState, type ChangeEvent } from "react";
import QRCode from "qrcode";
import { FileUp, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { IpcError } from "@/lib/ipc";
import { formatDate, formatINR } from "@/lib/format";
import type { QueryScope } from "@/lib/ipc/query-keys";
import {
  useEinvoiceRegistration,
  useImportEinvoiceResponse,
  useRecordPortalCancellation,
} from "@/features/sales/api/einvoice-api";

const MAX_RESPONSE_BYTES = 2 * 1024 * 1024;

const FIELD_LABELS: Record<string, string> = {
  response_json: "Response file",
  invoice_id: "Invoice",
  business_id: "Business",
  financial_year_id: "Financial year",
  Irn: "IRN",
  AckNo: "Acknowledgement number",
  AckDt: "Acknowledgement date",
  SignedQRCode: "Signed QR code",
  cancelled_at: "Cancellation time",
  reason_code: "Cancellation reason",
};

const CANCELLATION_REASONS = [
  { value: "1", label: "1 — Duplicate" },
  { value: "2", label: "2 — Data-entry mistake" },
  { value: "3", label: "3 — Order cancelled" },
  { value: "4", label: "4 — Other" },
] as const;

function nowLocalDateTimeInput(): string {
  const d = new Date();
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function dateLabel(value: string | null | undefined): string {
  if (!value) return "—";
  if (/^\d{4}-\d{2}-\d{2}/.test(value)) return formatDate(value.slice(0, 10));
  return value;
}

function describeError(error: unknown, fallback: string): string {
  if (error instanceof IpcError) {
    const fields = error.fields
      ? Object.entries(error.fields)
          .map(([key, message]) => `${FIELD_LABELS[key] ?? key}: ${message}`)
          .join(" ")
      : "";
    return fields ? `${error.message} ${fields}` : error.message;
  }
  return error instanceof Error ? error.message : fallback;
}

export function EinvoiceRegistrationPanel({
  invoiceId,
  businessId,
  financialYearId,
  readOnly = false,
  grandTotal,
}: {
  invoiceId: string;
  businessId: string;
  financialYearId: string;
  readOnly?: boolean;
  grandTotal?: string;
}) {
  const id = useId();
  const scope: QueryScope = { businessId, financialYearId };
  const registrationQuery = useEinvoiceRegistration(scope, invoiceId);
  const importResponse = useImportEinvoiceResponse(scope);
  const recordCancellation = useRecordPortalCancellation(scope);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [fileError, setFileError] = useState<string | null>(null);
  const [importMessage, setImportMessage] = useState<string | null>(null);
  const [cancelledAt, setCancelledAt] = useState(nowLocalDateTimeInput);
  const [reasonCode, setReasonCode] = useState<string>("1");
  const [remarks, setRemarks] = useState("");
  const [reference, setReference] = useState("");
  const [cancelError, setCancelError] = useState<string | null>(null);
  const [cancelMessage, setCancelMessage] = useState<string | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const [qrError, setQrError] = useState(false);

  const registration = registrationQuery.data ?? null;
  const signedQr = registration?.signed_qr ?? null;

  useEffect(() => {
    let cancelled = false;
    if (!signedQr) return;
    QRCode.toString(signedQr, {
      type: "svg",
      margin: 1,
      width: 160,
      errorCorrectionLevel: "M",
    })
      .then((svg) => {
        if (cancelled) return;
        setQrError(false);
        setQrDataUrl(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
      })
      .catch(() => {
        if (!cancelled) setQrError(true);
      });
    return () => {
      cancelled = true;
    };
  }, [signedQr]);

  async function handleFile(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    setFileError(null);
    setImportMessage(null);
    if (file.size > MAX_RESPONSE_BYTES) {
      setFileError(
        "The response file exceeds the 2 MB limit. Choose the signed response JSON saved from the portal.",
      );
      event.target.value = "";
      return;
    }
    try {
      const text = await file.text();
      await importResponse.mutateAsync({
        invoice_id: invoiceId,
        business_id: businessId,
        financial_year_id: financialYearId,
        response_json: text,
      });
      setImportMessage(
        "IRP response imported. The IRN and acknowledgement are stored against this document; the issued invoice itself is unchanged.",
      );
    } catch (error: unknown) {
      setFileError(
        describeError(
          error,
          "Unable to import the IRP response. Check that the file is the signed response JSON from the portal.",
        ),
      );
    } finally {
      event.target.value = "";
    }
  }

  async function handleRecordCancellation() {
    setCancelError(null);
    setCancelMessage(null);
    // datetime-local gives YYYY-MM-DDTHH:MM; the backend expects seconds.
    const normalised =
      cancelledAt.length === 16 ? `${cancelledAt}:00` : cancelledAt;
    try {
      await recordCancellation.mutateAsync({
        invoice_id: invoiceId,
        cancelled_at: normalised,
        reason_code: reasonCode,
        remarks: remarks.trim() || null,
        reference: reference.trim() || null,
      });
      setCancelMessage(
        "Portal cancellation recorded. This is a separate event; the invoice status in Billify has not changed.",
      );
      setRemarks("");
      setReference("");
    } catch (error: unknown) {
      setCancelError(
        describeError(
          error,
          "Unable to record the portal cancellation. Confirm it was made on the portal within 24 hours of acknowledgement.",
        ),
      );
    }
  }

  return (
    <section
      aria-labelledby={`${id}-title`}
      className="rounded-xl border border-border bg-card p-4 sm:p-5"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 id={`${id}-title`} className="m-0 text-base">
            E-invoice registration (IRN)
          </h2>
          <p className="mt-1 max-w-2xl text-xs text-muted-foreground">
            Billify works offline. Export the IRP JSON from the GST portal,
            upload it there, then import the signed response here. Nothing is
            sent to the portal from this app.
          </p>
        </div>
        {registration && (
          <span className="rounded border border-success px-2 py-1 text-xs font-medium uppercase text-success">
            Registered
          </span>
        )}
      </div>

      {registrationQuery.isPending ? (
        <p role="status" aria-live="polite" className="mt-3 text-sm">
          Checking e-invoice registration…
        </p>
      ) : registrationQuery.isError ? (
        <div className="mt-3 space-y-2">
          <p role="alert" aria-live="assertive" className="text-sm text-destructive">
            {describeError(
              registrationQuery.error,
              "Unable to load the e-invoice registration.",
            )}
          </p>
          <Button
            type="button"
            variant="outline"
            className="min-h-11"
            onClick={() => {
              void registrationQuery.refetch();
            }}
          >
            <RefreshCw size={16} aria-hidden="true" /> Retry
          </Button>
        </div>
      ) : !registration ? (
        <div className="mt-4 space-y-3 text-sm">
          <h3 className="m-0 text-sm font-semibold">
            Import the signed IRP response
          </h3>
          <ol className="m-0 list-decimal space-y-1 ps-5">
            <li>Export the IRP JSON from Billify and upload it on the portal.</li>
            <li>
              Save the signed response JSON the portal returns. Keep the file
              unchanged.
            </li>
            <li>Choose that file below. The IRN, acknowledgement and signed QR
              are stored without editing the issued invoice.
            </li>
          </ol>
          {readOnly ? (
            <p className="text-muted-foreground">
              This view is read-only. Open the document in an editable context
              to import the response.
            </p>
          ) : (
            <div>
              <label
                htmlFor={`${id}-file`}
                className="inline-flex min-h-11 cursor-pointer items-center gap-2 rounded-md border border-input bg-background px-4 py-2 font-medium focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-ring"
              >
                <FileUp size={18} aria-hidden="true" />
                Choose response JSON
                <input
                  ref={fileInputRef}
                  id={`${id}-file`}
                  type="file"
                  accept=".json,application/json"
                  className="sr-only"
                  aria-describedby={`${id}-file-help`}
                  disabled={importResponse.isPending}
                  onChange={(event) => {
                    void handleFile(event);
                  }}
                />
              </label>
              <p
                id={`${id}-file-help`}
                className="mt-1 text-xs text-muted-foreground"
              >
                Accepts a .json file up to 2 MB.
              </p>
            </div>
          )}
          {importResponse.isPending && (
            <p role="status" aria-live="polite">
              Importing the IRP response…
            </p>
          )}
          {fileError && (
            <p role="alert" aria-live="assertive" className="text-destructive">
              {fileError}
            </p>
          )}
          {importMessage && (
            <p role="status" aria-live="polite" className="text-success">
              {importMessage}
            </p>
          )}
        </div>
      ) : (
        <div className="mt-4 space-y-4 text-sm">
          <dl className="grid gap-3 sm:grid-cols-2">
            <div className="sm:col-span-2">
              <dt className="text-xs font-medium text-muted-foreground">IRN</dt>
              <dd className="m-0 break-all font-mono text-xs">
                {registration.irn}
              </dd>
            </div>
            <div>
              <dt className="text-xs font-medium text-muted-foreground">
                Acknowledgement number
              </dt>
              <dd className="m-0">{registration.ack_no}</dd>
            </div>
            <div>
              <dt className="text-xs font-medium text-muted-foreground">
                Acknowledgement date
              </dt>
              <dd className="m-0">{registration.ack_date}</dd>
            </div>
            <div>
              <dt className="text-xs font-medium text-muted-foreground">
                Document
              </dt>
              <dd className="m-0">
                {(registration.irp_doc_type ?? registration.doc_type ?? "—")
                  .replace(/_/g, " ")}{" "}
                {registration.doc_number ? `· ${registration.doc_number}` : ""}
              </dd>
            </div>
            <div>
              <dt className="text-xs font-medium text-muted-foreground">
                Document date
              </dt>
              <dd className="m-0">{dateLabel(registration.doc_date)}</dd>
            </div>
            <div>
              <dt className="text-xs font-medium text-muted-foreground">
                Portal status
              </dt>
              <dd className="m-0">{registration.portal_status ?? "—"}</dd>
            </div>
            {grandTotal && (
              <div>
                <dt className="text-xs font-medium text-muted-foreground">
                  Invoice total
                </dt>
                <dd className="m-0">{formatINR(grandTotal)}</dd>
              </div>
            )}
          </dl>

          {registration.verification_status === "unverified_no_key" && (
            <p
              role="note"
              className="rounded border border-warning/60 bg-warning/10 p-2 text-xs"
            >
              Signature unverified — public key not available offline. The
              response was matched to this invoice, but its signature has not
              been cryptographically verified.
            </p>
          )}

          <div className="flex flex-wrap items-start gap-4">
            {qrDataUrl ? (
              <img
                src={qrDataUrl}
                width={160}
                height={160}
                alt="Signed QR code from the IRP response"
                className="rounded border border-border bg-white p-1"
              />
            ) : qrError ? (
              <p role="alert" className="text-xs text-destructive">
                Could not render the signed QR code.
              </p>
            ) : (
              <p role="status" aria-live="polite" className="text-xs">
                Rendering signed QR code…
              </p>
            )}
            <div className="min-w-0 flex-1">
              <h3 className="m-0 text-sm font-semibold">Portal cancellation</h3>
              {registration.cancellation ? (
                <div className="mt-2 space-y-2">
                  <p className="m-0 text-xs text-muted-foreground">
                    This is an immutable record of a cancellation made on the
                    portal. Local invoice cancellation is a separate event and
                    is not changed by this record.
                  </p>
                  <dl className="grid gap-2 sm:grid-cols-2">
                    <div>
                      <dt className="text-xs font-medium text-muted-foreground">
                        Cancelled at
                      </dt>
                      <dd className="m-0">
                        {registration.cancellation.cancelled_at}
                      </dd>
                    </div>
                    <div>
                      <dt className="text-xs font-medium text-muted-foreground">
                        Reason
                      </dt>
                      <dd className="m-0">
                        {CANCELLATION_REASONS.find(
                          (reason) =>
                            reason.value ===
                            registration.cancellation?.reason_code,
                        )?.label ?? registration.cancellation.reason_code}
                      </dd>
                    </div>
                    {registration.cancellation.remarks && (
                      <div>
                        <dt className="text-xs font-medium text-muted-foreground">
                          Remarks
                        </dt>
                        <dd className="m-0 break-words">
                          {registration.cancellation.remarks}
                        </dd>
                      </div>
                    )}
                    {registration.cancellation.reference && (
                      <div>
                        <dt className="text-xs font-medium text-muted-foreground">
                          Reference
                        </dt>
                        <dd className="m-0 break-words">
                          {registration.cancellation.reference}
                        </dd>
                      </div>
                    )}
                  </dl>
                </div>
              ) : (
                <div className="mt-2 space-y-2">
                  <p className="m-0 text-xs text-muted-foreground">
                    Cancel the IRN on the NIC IRP portal first. This form only
                    records that cancellation. The portal permits cancellation
                    only within 24 hours of acknowledgement; the backend
                    enforces the limit.
                  </p>
                  <div className="grid gap-3 sm:grid-cols-2">
                    <div>
                      <label
                        htmlFor={`${id}-cancelled-at`}
                        className="block text-xs font-medium"
                      >
                        Cancelled at *
                      </label>
                      <input
                        id={`${id}-cancelled-at`}
                        type="datetime-local"
                        value={cancelledAt}
                        onChange={(event) =>
                          setCancelledAt(event.target.value)
                        }
                        className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      />
                    </div>
                    <div>
                      <label
                        htmlFor={`${id}-reason`}
                        className="block text-xs font-medium"
                      >
                        Reason *
                      </label>
                      <select
                        id={`${id}-reason`}
                        value={reasonCode}
                        onChange={(event) => setReasonCode(event.target.value)}
                        className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      >
                        {CANCELLATION_REASONS.map((reason) => (
                          <option key={reason.value} value={reason.value}>
                            {reason.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label
                        htmlFor={`${id}-remarks`}
                        className="block text-xs font-medium"
                      >
                        Remarks (optional)
                      </label>
                      <input
                        id={`${id}-remarks`}
                        type="text"
                        value={remarks}
                        onChange={(event) => setRemarks(event.target.value)}
                        className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      />
                    </div>
                    <div>
                      <label
                        htmlFor={`${id}-reference`}
                        className="block text-xs font-medium"
                      >
                        Portal reference (optional)
                      </label>
                      <input
                        id={`${id}-reference`}
                        type="text"
                        value={reference}
                        onChange={(event) => setReference(event.target.value)}
                        className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                      />
                    </div>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    className="min-h-11"
                    disabled={recordCancellation.isPending}
                    onClick={() => {
                      void handleRecordCancellation();
                    }}
                  >
                    {recordCancellation.isPending
                      ? "Recording…"
                      : "Record portal cancellation"}
                  </Button>
                  {cancelError && (
                    <p
                      role="alert"
                      aria-live="assertive"
                      className="text-destructive"
                    >
                      {cancelError}
                    </p>
                  )}
                  {cancelMessage && (
                    <p role="status" aria-live="polite" className="text-success">
                      {cancelMessage}
                    </p>
                  )}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
