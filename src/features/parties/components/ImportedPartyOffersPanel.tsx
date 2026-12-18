// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands, type ImportedPartyCandidateDto } from "@/types/generated/bindings";
import { partiesKeys } from "@/features/parties/api/query-keys";

/**
 * G01: offers "create or update party" from imported files — received-invoice
 * imports (purchase register template, generic CSV/XLSX, IMS / GSTR-2B adapter)
 * and imported IRP signed responses. Uses only fields those files contain and
 * never overwrites an existing party's non-empty fields.
 */
export function ImportedPartyOffersPanel() {
  const { t } = useTranslation();
  const ids = useId();
  const queryClient = useQueryClient();
  const [mode, setMode] = useState<"received" | "irn">("received");
  const [gstin, setGstin] = useState("");
  const [period, setPeriod] = useState("");
  const [responseJson, setResponseJson] = useState("");
  const [candidates, setCandidates] = useState<ImportedPartyCandidateDto[]>([]);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function onFind() {
    setError(null);
    setStatus(null);
    setCandidates([]);
    setBusy(true);
    try {
      const list =
        mode === "received"
          ? await unwrapCommand(
              commands.previewReceivedInvoicePartyCandidates(gstin.trim(), period.trim()),
            )
          : await unwrapCommand(
              commands.previewIrnResponsePartyCandidates(responseJson),
            );
      setCandidates(list);
      if (list.length === 0) {
        setStatus(t("parties.importOffers.none", { defaultValue: "No party details found in the imported data." }));
      }
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : "Unable to read the imported data.");
    } finally {
      setBusy(false);
    }
  }

  async function onApply(candidate: ImportedPartyCandidateDto) {
    setError(null);
    setStatus(null);
    try {
      const result = await unwrapCommand(
        commands.applyImportedPartyCandidate(
          {
            source: candidate.source,
            role: candidate.role,
            gstin: candidate.gstin,
            name: candidate.name,
            address_line1: candidate.address_line1,
            address_line2: candidate.address_line2,
            city: candidate.city,
            state_code: candidate.state_code,
            pincode: candidate.pincode,
            phone: candidate.phone,
            email: candidate.email,
            confirm_update: candidate.action === "update",
          },
          "user",
        ),
      );
      await queryClient.invalidateQueries({ queryKey: partiesKeys.all });
      setStatus(
        t("parties.importOffers.applied", {
          defaultValue: "{{action}} party {{name}} ({{gstin}}).",
          action: candidate.action === "update" ? "Updated" : "Created",
          name: result.party.name,
          gstin: result.party.gstin ?? candidate.gstin,
        }),
      );
      setCandidates((prev) => prev.filter((c) => c.gstin !== candidate.gstin));
    } catch (err: unknown) {
      setError(err instanceof IpcError ? err.message : "Unable to save the party.");
    }
  }

  return (
    <section
      className="space-y-2 rounded-md border border-border p-3"
      aria-label={t("parties.importOffers.title", { defaultValue: "Create or update parties from imported files" })}
    >
      <h2 className="m-0 text-sm font-semibold">
        {t("parties.importOffers.title", { defaultValue: "Create or update parties from imported files" })}
      </h2>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          size="sm"
          variant={mode === "received" ? "default" : "outline"}
          onClick={() => setMode("received")}
        >
          {t("parties.importOffers.received", { defaultValue: "Purchase register / GSTR-2B / IMS" })}
        </Button>
        <Button
          type="button"
          size="sm"
          variant={mode === "irn" ? "default" : "outline"}
          onClick={() => setMode("irn")}
        >
          {t("parties.importOffers.irn", { defaultValue: "IRN response" })}
        </Button>
      </div>
      {mode === "received" ? (
        <div className="flex flex-wrap items-end gap-2">
          <label htmlFor={`${ids}-gstin`} className="flex flex-col text-xs font-medium">
            {t("parties.importOffers.gstin", { defaultValue: "Business GSTIN" })}
            <input
              id={`${ids}-gstin`}
              value={gstin}
              maxLength={15}
              onChange={(e) => setGstin(e.target.value.toUpperCase())}
              className="mt-1 min-h-11 rounded-md border border-input bg-background px-2 font-mono uppercase"
            />
          </label>
          <label htmlFor={`${ids}-period`} className="flex flex-col text-xs font-medium">
            {t("parties.importOffers.period", { defaultValue: "Tax period (YYYY-MM)" })}
            <input
              id={`${ids}-period`}
              value={period}
              placeholder="2026-05"
              onChange={(e) => setPeriod(e.target.value)}
              className="mt-1 min-h-11 rounded-md border border-input bg-background px-2 font-mono"
            />
          </label>
          <Button type="button" disabled={busy} onClick={() => void onFind()}>
            {t("parties.importOffers.findSuppliers", { defaultValue: "Find imported suppliers" })}
          </Button>
        </div>
      ) : (
        <div className="space-y-2">
          <label htmlFor={`${ids}-irn`} className="block text-xs font-medium">
            {t("parties.importOffers.irnJson", { defaultValue: "Paste the IRP signed response JSON" })}
          </label>
          <textarea
            id={`${ids}-irn`}
            value={responseJson}
            rows={4}
            onChange={(e) => setResponseJson(e.target.value)}
            className="w-full rounded-md border border-input bg-background p-2 font-mono text-xs"
          />
          <Button type="button" disabled={busy || !responseJson.trim()} onClick={() => void onFind()}>
            {t("parties.importOffers.findFromIrn", { defaultValue: "Find parties in IRN response" })}
          </Button>
        </div>
      )}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      {status && (
        <p role="status" className="text-xs">
          {status}
        </p>
      )}
      {candidates.length > 0 && (
        <ul className="m-0 list-none space-y-2 p-0">
          {candidates.map((c) => (
            <li
              key={`${c.source}-${c.role}-${c.gstin}`}
              className="flex flex-wrap items-center justify-between gap-2 rounded border p-2 text-xs"
            >
              <span>
                <span className="font-mono">{c.gstin}</span>{" "}
                {c.name ?? t("parties.importOffers.noName", { defaultValue: "(no name in file)" })}{" "}
                <span className="text-muted-foreground">
                  {c.role} · {c.source}
                  {c.existing_party_name ? ` · existing: ${c.existing_party_name}` : ""}
                </span>
                {c.gstin_message && (
                  <span role="alert" className="text-destructive"> — {c.gstin_message}</span>
                )}
              </span>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={c.action === "invalid"}
                onClick={() => void onApply(c)}
              >
                {c.action === "update"
                  ? t("parties.importOffers.updateParty", { defaultValue: "Update party" })
                  : t("parties.importOffers.createParty", { defaultValue: "Create party" })}
              </Button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
