// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { BellRing, MessageSquare, Check, Ban } from "lucide-react";
import { PageHeader } from "@/components/common/PageHeader";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { useBusinessSettings } from "@/features/setup/api/setup-api";
import { useSalesInvoiceDetail } from "@/features/sales/api/sales-api";
import { ShareDocumentDialog } from "@/features/sharing/components/ShareDocumentDialog";
import {
  useDueSoonSetting,
  useMarkReminded,
  usePaymentReminders,
  useSetDueSoonSetting,
  useSetReminderOptOut,
} from "@/features/sharing/api/sharing-api";
import {
  REMINDER_TEMPLATES,
  fillReminderTemplate,
  reminderTemplateText,
  type ReminderLanguage,
  type ReminderTone,
} from "@/features/reminders/reminder-templates";
import type { PaymentReminderDto } from "@/types/generated/bindings";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate(),
  ).padStart(2, "0")}`;
}

const BUCKETS = [
  ["90_plus", "reminders.bucket_90_plus"],
  ["61_90", "reminders.bucket_61_90"],
  ["31_60", "reminders.bucket_31_60"],
  ["0_30", "reminders.bucket_0_30"],
] as const;

export function RemindersPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [showOptedOut, setShowOptedOut] = useState(false);
  const [language, setLanguage] = useState<ReminderLanguage>("en");
  const [tone, setTone] = useState<ReminderTone>("gentle");
  const [activeReminder, setActiveReminder] =
    useState<PaymentReminderDto | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dueSoonDraft, setDueSoonDraft] = useState<string>("");

  const remindersQuery = usePaymentReminders({
    as_of_date: todayISO(),
    include_opted_out: showOptedOut,
  });
  const settingsQuery = useBusinessSettings(scope);
  const dueSoonQuery = useDueSoonSetting();
  const setDueSoon = useSetDueSoonSetting();
  const markReminded = useMarkReminded();
  const setOptOut = useSetReminderOptOut();

  const activeInvoiceQuery = useSalesInvoiceDetail(
    scope,
    activeReminder?.invoice_id,
  );

  const businessName =
    settingsQuery.data?.profile.trade_name?.trim() ||
    settingsQuery.data?.profile.legal_name ||
    "Business";

  const reminders = useMemo(() => remindersQuery.data ?? [], [remindersQuery.data]);
  const grouped = useMemo(() => {
    const map = new Map<string, PaymentReminderDto[]>();
    for (const bucket of BUCKETS) map.set(bucket[0], []);
    for (const reminder of reminders) {
      const list = map.get(reminder.ageing_bucket);
      if (list) list.push(reminder);
      else {
        map.set(reminder.ageing_bucket, [reminder]);
      }
    }
    return map;
  }, [reminders]);

  const template = useMemo(
    () => REMINDER_TEMPLATES.find((entry) => entry.id === tone) ?? REMINDER_TEMPLATES[0],
    [tone],
  );

  const initialMessage = useMemo(() => {
    if (!activeReminder) return "";
    return fillReminderTemplate(reminderTemplateText(template, language), {
      party_name: activeReminder.party_name,
      invoice_number: activeReminder.doc_number ?? activeReminder.invoice_id,
      amount: activeReminder.outstanding_amount,
      due_date: formatDate(activeReminder.effective_due_date),
      days_overdue: String(activeReminder.days_past_due),
      business_name: businessName,
    });
  }, [activeReminder, template, language, businessName]);

  async function handleMarkReminded(partyId: string) {
    setError(null);
    setStatus(null);
    try {
      const date = todayISO();
      await markReminded.mutateAsync({ party_id: partyId, reminded_on: date });
      setStatus(t("reminders.markRemindedDone", { date }));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("reminders.shareFailed"));
    }
  }

  async function handleToggleOptOut(partyId: string, optOut: boolean) {
    setError(null);
    setStatus(null);
    try {
      await setOptOut.mutateAsync({ party_id: partyId, opt_out: optOut });
      setStatus(optOut ? t("reminders.optOutDone") : t("reminders.optInDone"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("reminders.shareFailed"));
    }
  }

  async function handleSaveDueSoon() {
    setError(null);
    setStatus(null);
    const days = Number.parseInt(dueSoonDraft.trim(), 10);
    if (!/^\d+$/.test(dueSoonDraft.trim()) || days < 1 || days > 90) {
      setError(t("reminders.dueSoonInvalid"));
      return;
    }
    try {
      await setDueSoon.mutateAsync({ due_soon_days: days });
      setStatus(t("reminders.dueSoonSaved"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("reminders.dueSoonInvalid"));
    }
  }

  return (
    <section aria-label={t("reminders.title")} className="space-y-4">
      <PageHeader
        title={t("reminders.title")}
        description={t("reminders.subtitle")}
      />

      <div className="flex flex-wrap items-end gap-4 rounded-md border p-3">
        <div>
          <label htmlFor="reminder-tone" className="block text-xs font-medium">
            {t("reminders.tone")}
          </label>
          <select
            id="reminder-tone"
            className="mt-1 min-h-11 rounded-md border border-input bg-background px-2"
            value={tone}
            onChange={(e) => setTone(e.target.value as ReminderTone)}
          >
            {REMINDER_TEMPLATES.map((entry) => (
              <option key={entry.id} value={entry.id}>
                {language === "hi" ? entry.labelHi : entry.labelEn}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label htmlFor="reminder-language" className="block text-xs font-medium">
            {t("reminders.language")}
          </label>
          <select
            id="reminder-language"
            className="mt-1 min-h-11 rounded-md border border-input bg-background px-2"
            value={language}
            onChange={(e) => setLanguage(e.target.value as ReminderLanguage)}
          >
            <option value="en">English</option>
            <option value="hi">हिन्दी</option>
          </select>
        </div>
        <label className="flex min-h-11 items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={showOptedOut}
            onChange={(e) => setShowOptedOut(e.target.checked)}
          />
          {t("reminders.showOptedOut")}
        </label>
        <div>
          <label htmlFor="due-soon-days" className="block text-xs font-medium">
            {t("reminders.dueSoonSetting")}
          </label>
          <div className="mt-1 flex gap-1">
            <Input
              id="due-soon-days"
              className="w-24"
              inputMode="numeric"
              value={dueSoonDraft}
              placeholder={String(dueSoonQuery.data?.due_soon_days ?? 7)}
              onChange={(e) => setDueSoonDraft(e.target.value)}
            />
            <Button type="button" variant="outline" onClick={() => void handleSaveDueSoon()}>
              {t("reminders.saveDueSoon")}
            </Button>
          </div>
        </div>
      </div>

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

      {remindersQuery.isPending && (
        <p role="status">{t("reminders.loading")}</p>
      )}
      {remindersQuery.isError && (
        <p role="alert">{t("reminders.errorLoad")}</p>
      )}
      {remindersQuery.data && reminders.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("reminders.empty")}</p>
      )}

      {remindersQuery.data && reminders.length > 0 && (
        <div className="space-y-6">
          {BUCKETS.map(([bucket, labelKey]) => {
            const rows = grouped.get(bucket) ?? [];
            if (rows.length === 0) return null;
            return (
              <div key={bucket}>
                <h2 className="mb-2 flex items-center gap-2 text-base font-semibold">
                  <BellRing aria-hidden="true" size={16} />
                  {t(labelKey)} ({rows.length})
                </h2>
                <div className="overflow-x-auto rounded-md border">
                  <table data-slot="table" className="w-full text-sm">
                    <thead>
                      <tr className="border-b text-left">
                        <th className="p-2">{t("reminders.party")}</th>
                        <th className="p-2">{t("reminders.invoice")}</th>
                        <th className="p-2">{t("reminders.dueDate")}</th>
                        <th className="p-2">{t("reminders.daysOverdue")}</th>
                        <th className="p-2">{t("reminders.outstanding")}</th>
                        <th className="p-2">{t("reminders.lastReminded")}</th>
                        <th className="p-2">{t("reminders.actions")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {rows.map((reminder) => (
                        <tr key={reminder.invoice_id} className="border-b">
                          <td className="p-2">
                            {reminder.party_name}
                            {reminder.opt_out && (
                              <span className="ms-1 text-xs text-muted-foreground">
                                ({t("reminders.optOut")})
                              </span>
                            )}
                          </td>
                          <td className="p-2">{reminder.doc_number ?? "—"}</td>
                          <td className="p-2">
                            {formatDate(reminder.effective_due_date)}
                          </td>
                          <td className="p-2">{reminder.days_past_due}</td>
                          <td className="p-2">
                            {formatINR(reminder.outstanding_amount)}
                          </td>
                          <td className="p-2">
                            {reminder.last_reminded_on
                              ? formatDate(reminder.last_reminded_on)
                              : t("reminders.neverReminded")}
                          </td>
                          <td className="p-2">
                            <div className="flex flex-wrap gap-1">
                              <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => setActiveReminder(reminder)}
                              >
                                <MessageSquare aria-hidden="true" className="size-4" />
                                {t("reminders.remind")}
                              </Button>
                              <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() =>
                                  void handleMarkReminded(reminder.party_id)
                                }
                              >
                                <Check aria-hidden="true" className="size-4" />
                                {t("reminders.markReminded")}
                              </Button>
                              <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() =>
                                  void handleToggleOptOut(
                                    reminder.party_id,
                                    !reminder.opt_out,
                                  )
                                }
                              >
                                <Ban aria-hidden="true" className="size-4" />
                                {reminder.opt_out
                                  ? t("reminders.optInAction")
                                  : t("reminders.optOutAction")}
                              </Button>
                            </div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <ShareDocumentDialog
        key={activeReminder?.invoice_id ?? "none"}
        open={activeReminder !== null}
        onOpenChange={(open) => {
          if (!open) setActiveReminder(null);
        }}
        scope={scope}
        document={
          activeReminder && activeInvoiceQuery.data
            ? { kind: "sales_invoice", invoice: activeInvoiceQuery.data }
            : null
        }
        partyName={activeReminder?.party_name ?? ""}
        partyPhone={activeReminder?.party_phone ?? null}
        partyEmail={activeReminder?.party_email ?? null}
        initialMessage={initialMessage}
        subject={t("reminders.title")}
      />
    </section>
  );
}
