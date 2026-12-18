// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useState } from "react";
import { Copy, FileDown, FolderOpen, Mail, MessageCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { IpcError } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { useBusinessSettings, useStates } from "@/features/setup/api/setup-api";
import { useExportSalesInvoicePdf } from "@/features/sales/api/sales-api";
import { useExportPurchasePdf } from "@/features/purchases/api/purchases-api";
import { useExportPartyLedgerPdf } from "@/features/payments/api/payments-api";
import {
  buildSharePdfBytes,
  type ShareDocument,
} from "@/features/sharing/lib/share-pdf";
import {
  useOpenShareUrl,
  useRevealExportedFile,
} from "@/features/sharing/api/sharing-api";
import { parsePhoneValue } from "@/lib/phone";
import type { ExportedPdfResult } from "@/types/generated/bindings";

/** Mirrors the Rust normaliser in services/sharing.rs for the disabled check. */
export function canWhatsApp(phone: string | null | undefined): boolean {
  const raw = (phone ?? "").trim();
  if (!raw) return false;
  const parsed = parsePhoneValue(raw);
  const digits = parsed.localNumber.replace(/\D/g, "");
  if (parsed.dialCode && raw.startsWith("+")) {
    return digits.length >= 8 && digits.length <= 14;
  }
  return digits.length === 10 || (digits.length === 12 && digits.startsWith("91"));
}

export interface ShareDocumentDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  scope: QueryScope | null;
  document: ShareDocument | null;
  partyName: string;
  partyPhone: string | null;
  partyEmail: string | null;
  /** Prefilled, editable message (template already filled in). */
  initialMessage: string;
  subject: string;
  /** Optional callback after a successful save, e.g. to mark reminded. */
  onSaved?: () => void;
}

/**
 * B09: share a document offline. Saves the PDF on this device, reveals it in
 * the file manager, and opens the user's own WhatsApp or email client with an
 * editable message. The user attaches the saved file and presses send.
 */
export function ShareDocumentDialog({
  open,
  onOpenChange,
  scope,
  document,
  partyName,
  partyPhone,
  partyEmail,
  initialMessage,
  subject,
  onSaved,
}: ShareDocumentDialogProps) {
  const { t } = useTranslation();
  // The caller re-mounts this dialog per reminder via `key`, so the editable
  // message starts from `initialMessage` and edits stay local.
  const [message, setMessage] = useState(initialMessage);
  const [saved, setSaved] = useState<ExportedPdfResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const settingsQuery = useBusinessSettings(scope);
  const statesQuery = useStates();
  const exportSales = useExportSalesInvoicePdf();
  const exportPurchase = useExportPurchasePdf();
  const exportLedger = useExportPartyLedgerPdf();
  const openShare = useOpenShareUrl();
  const reveal = useRevealExportedFile();

  const business = settingsQuery.data?.profile;
  const stateNames = useMemo(() => {
    const map: Record<string, string> = {};
    for (const state of statesQuery.data ?? []) {
      map[state.code] = state.name;
    }
    return map;
  }, [statesQuery.data]);

  const whatsappOk = canWhatsApp(partyPhone);
  const emailOk = Boolean(partyEmail?.trim() && partyEmail.includes("@") && partyEmail.includes("."));

  const saving =
    exportSales.isPending || exportPurchase.isPending || exportLedger.isPending;

  async function handleSave() {
    if (!document || !business) return;
    setError(null);
    setStatus(null);
    try {
      const bytes = await buildSharePdfBytes(document, {
        business,
        stateNames,
      });
      const payload = Array.from(bytes);
      let result: ExportedPdfResult;
      if (document.kind === "sales_invoice") {
        result = await exportSales.mutateAsync({
          invoice_id: document.invoice.id,
          template: "a4",
          copy_label: "original",
          pdf_bytes: payload,
        });
      } else if (document.kind === "purchase_bill") {
        result = await exportPurchase.mutateAsync({
          bill_id: document.bill.id,
          template: "a4",
          copy_label: "original",
          pdf_bytes: payload,
        });
      } else {
        result = await exportLedger.mutateAsync({
          party_id: document.ledger.party_id,
          pdf_bytes: payload,
        });
      }
      setSaved(result);
      setStatus(t("sharing.saved", { path: result.export_path }));
      onSaved?.();
    } catch (err) {
      if (err instanceof IpcError && err.code === "DIALOG_CANCELLED") return;
      setError(
        err instanceof IpcError ? err.message : t("sharing.saveFailed"),
      );
    }
  }

  async function handleReveal() {
    if (!saved) return;
    setError(null);
    try {
      await reveal.mutateAsync(saved.export_path);
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("sharing.revealFailed"),
      );
    }
  }

  async function handleOpen(kind: "whatsapp" | "email") {
    setError(null);
    setStatus(null);
    try {
      await openShare.mutateAsync({
        kind,
        phone: kind === "whatsapp" ? partyPhone : null,
        email: kind === "email" ? partyEmail : null,
        subject: kind === "email" ? subject : null,
        message,
      });
      setStatus(
        kind === "whatsapp"
          ? t("sharing.openedWhatsapp")
          : t("sharing.openedEmail"),
      );
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("sharing.openFailed"),
      );
    }
  }

  async function handleCopy() {
    setError(null);
    try {
      await navigator.clipboard.writeText(message);
      setStatus(t("sharing.copied"));
    } catch {
      setError(t("sharing.copyFailed"));
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("sharing.title")}</DialogTitle>
          <DialogDescription>
            {t("sharing.subtitle", { name: partyName })}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-4">
          <div
            role="note"
            className="rounded-md border border-amber-500/50 bg-amber-500/10 p-2 text-sm"
          >
            {t("sharing.attachNotice")}
          </div>

          <div className="space-y-1">
            <p className="m-0 text-xs text-muted-foreground">
              {t("sharing.stepSave")}
            </p>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                onClick={() => void handleSave()}
                disabled={saving || !document || !business}
              >
                <FileDown aria-hidden="true" className="size-4" />
                {saving ? t("sharing.saving") : t("sharing.savePdf")}
              </Button>
              <Button
                type="button"
                variant="outline"
                disabled={!saved}
                onClick={() => void handleReveal()}
              >
                <FolderOpen aria-hidden="true" className="size-4" />
                {t("sharing.showInFolder")}
              </Button>
            </div>
          </div>

          <div className="space-y-1">
            <label htmlFor="share-message" className="text-sm font-medium">
              {t("sharing.message")}
            </label>
            <textarea
              id="share-message"
              value={message}
              onChange={(e) => setMessage(e.target.value)}
              rows={6}
              className="w-full rounded-md border border-input bg-background p-2 text-sm"
            />
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void handleCopy()}
            >
              <Copy aria-hidden="true" className="size-4" />
              {t("sharing.copyMessage")}
            </Button>
          </div>

          <div className="space-y-1">
            <p className="m-0 text-xs text-muted-foreground">
              {t("sharing.stepSend")}
            </p>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                variant="outline"
                disabled={!whatsappOk || message.trim() === ""}
                onClick={() => void handleOpen("whatsapp")}
              >
                <MessageCircle aria-hidden="true" className="size-4" />
                {t("sharing.openWhatsapp")}
              </Button>
              <Button
                type="button"
                variant="outline"
                disabled={!emailOk || message.trim() === ""}
                onClick={() => void handleOpen("email")}
              >
                <Mail aria-hidden="true" className="size-4" />
                {t("sharing.openEmail")}
              </Button>
            </div>
            {!whatsappOk && (
              <p className="m-0 text-xs text-muted-foreground">
                {t("sharing.noPhone")}
              </p>
            )}
            {!emailOk && (
              <p className="m-0 text-xs text-muted-foreground">
                {t("sharing.noEmail")}
              </p>
            )}
          </div>

          {saved && (
            <p role="status" className="m-0 text-xs text-muted-foreground">
              {t("sharing.savedTo", { name: saved.file_name })}
            </p>
          )}
          {status && (
            <p role="status" className="m-0 text-sm text-success">
              {status}
            </p>
          )}
          {error && (
            <p role="alert" className="m-0 text-sm text-destructive">
              {error}
            </p>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
