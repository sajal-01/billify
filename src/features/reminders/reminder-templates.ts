// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

/**
 * Reminder message templates in English and Hindi (B09).
 *
 * The wording is a suggestion the user can edit before sharing; nothing here
 * sends a message. Amounts and dates are passed in as already-formatted strings
 * from Rust, so this module only substitutes placeholders.
 */

export type ReminderLanguage = "en" | "hi";

export type ReminderTone = "gentle" | "firm";

export type ReminderTemplateVariant = {
  id: ReminderTone;
  labelEn: string;
  labelHi: string;
  en: string;
  hi: string;
};

export const REMINDER_TEMPLATES: readonly ReminderTemplateVariant[] = [
  {
    id: "gentle",
    labelEn: "Gentle",
    labelHi: "विनम्र",
    en:
      "Dear {{party_name}},\n\nA gentle reminder that invoice {{invoice_number}} for {{amount}} is due on {{due_date}} ({{days_overdue}} days past due). Please arrange payment at your convenience.\n\nThank you,\n{{business_name}}",
    hi:
      "प्रिय {{party_name}},\n\nसौम्य स्मरण: चालान {{invoice_number}} की राशि {{amount}} {{due_date}} को देय है ({{days_overdue}} दिन विलंबित)। कृपया सुविधानुसार भुगतान करें।\n\nधन्यवाद,\n{{business_name}}",
  },
  {
    id: "firm",
    labelEn: "Firm",
    labelHi: "सख्त",
    en:
      "Dear {{party_name}},\n\nInvoice {{invoice_number}} for {{amount}} was due on {{due_date}} and is now {{days_overdue}} days overdue. Please settle the outstanding amount at the earliest to avoid further follow-up.\n\nRegards,\n{{business_name}}",
    hi:
      "प्रिय {{party_name}},\n\nचालान {{invoice_number}} की राशि {{amount}} {{due_date}} को देय थी और अब {{days_overdue}} दिन विलंबित है। कृपया शीघ्र भुगतान करें।\n\nसादर,\n{{business_name}}",
  },
];

export type ReminderPlaceholders = {
  party_name: string;
  invoice_number: string;
  amount: string;
  due_date: string;
  days_overdue: string;
  business_name: string;
};

/** Replaces each `{{key}}` placeholder with its value; unknown keys stay. */
export function fillReminderTemplate(
  template: string,
  values: ReminderPlaceholders,
): string {
  return template.replace(/\{\{\s*([a-z_]+)\s*\}\}/g, (match, key: string) => {
    if (key in values) return values[key as keyof ReminderPlaceholders];
    return match;
  });
}

export function reminderTemplateText(
  template: ReminderTemplateVariant,
  language: ReminderLanguage,
): string {
  return language === "hi" ? template.hi : template.en;
}

/** A short message for sharing any document (invoice, bill, or ledger). */
export function documentShareMessage(input: {
  documentLabel: string;
  documentNumber: string | null;
  partyName: string;
  amount: string;
  businessName: string;
  language: ReminderLanguage;
}): string {
  const number = input.documentNumber?.trim() || input.documentLabel;
  if (input.language === "hi") {
    return `प्रिय ${input.partyName},\n\nकृपया संलग्न ${input.documentLabel} ${number} (कुल ${input.amount}) देखें।\n\nधन्यवाद,\n${input.businessName}`;
  }
  return `Dear ${input.partyName},\n\nPlease find the attached ${input.documentLabel} ${number} for ${input.amount}.\n\nThank you,\n${input.businessName}`;
}
