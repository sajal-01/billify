// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Banknote, Plus } from "lucide-react";
import { PageHeader } from "@/components/common/PageHeader";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { useAccountsList } from "@/features/reports/api/reports-api";
import {
  useBankAccounts,
  useBankChargeAccountSetting,
  useCreateBankAccount,
  useSetBankChargeAccountSetting,
} from "@/features/banking/api/banking-api";

/**
 * B10: bank accounts mapped to ledger accounts.
 *
 * Receipts and payments that name a bank account post to that account's
 * ledger account; an unmapped name keeps the historical default (acct-1010).
 */
export function BankAccountsTab() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const accountsQuery = useBankAccounts(false);
  const ledgerQuery = useAccountsList(scope, true);
  const chargeSettingQuery = useBankChargeAccountSetting();
  const createMutation = useCreateBankAccount();
  const setChargeMutation = useSetBankChargeAccountSetting();

  const [name, setName] = useState("");
  const [bankName, setBankName] = useState("");
  const [accountNumber, setAccountNumber] = useState("");
  const [ledgerId, setLedgerId] = useState("");
  const [openingBalance, setOpeningBalance] = useState("");
  const [isDefault, setIsDefault] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const assetAccounts = (ledgerQuery.data ?? []).filter(
    (account) => account.account_type === "asset" && account.is_active,
  );
  const expenseAccounts = (ledgerQuery.data ?? []).filter(
    (account) => account.account_type === "expense" && account.is_active,
  );
  const effectiveLedgerId = assetAccounts.some((a) => a.id === ledgerId)
    ? ledgerId
    : assetAccounts[0]?.id ?? "";

  async function handleCreate() {
    setError(null);
    setStatus(null);
    try {
      await createMutation.mutateAsync({
        name: name.trim(),
        bank_name: bankName.trim() || null,
        account_number: accountNumber.trim() || null,
        ledger_account_id: effectiveLedgerId,
        opening_balance: openingBalance.trim() || null,
        is_default: isDefault,
      });
      setName("");
      setBankName("");
      setAccountNumber("");
      setOpeningBalance("");
      setIsDefault(false);
      setStatus(t("banking.accountSaved"));
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("banking.saveFailed"),
      );
    }
  }

  async function handleChargeAccount(accountId: string) {
    setError(null);
    setStatus(null);
    try {
      await setChargeMutation.mutateAsync({
        account_id: accountId || null,
      });
      setStatus(t("banking.chargeAccountSaved"));
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("banking.saveFailed"),
      );
    }
  }

  return (
    <div className="space-y-4">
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

      <div className="overflow-x-auto rounded-md border">
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b text-left">
              <th className="p-2">{t("banking.name")}</th>
              <th className="p-2">{t("banking.bankName")}</th>
              <th className="p-2">{t("banking.ledgerAccount")}</th>
              <th className="p-2">{t("banking.openingBalance")}</th>
              <th className="p-2">{t("banking.status")}</th>
            </tr>
          </thead>
          <tbody>
            {(accountsQuery.data ?? []).map((account) => (
              <tr key={account.id} className="border-b">
                <td className="p-2 font-medium">
                  {account.name}
                  {account.is_default && (
                    <span className="ms-1 text-xs text-muted-foreground">
                      ({t("banking.default")})
                    </span>
                  )}
                </td>
                <td className="p-2">{account.bank_name ?? "—"}</td>
                <td className="p-2">
                  {account.ledger_account_code} · {account.ledger_account_name}
                </td>
                <td className="p-2">{formatINR(account.opening_balance)}</td>
                <td className="p-2">
                  {account.is_active
                    ? t("banking.active")
                    : t("banking.inactive")}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="space-y-2 rounded-md border p-3">
        <h2 className="m-0 flex items-center gap-2 text-base font-semibold">
          <Plus aria-hidden="true" size={16} />
          {t("banking.addAccount")}
        </h2>
        <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
          <div>
            <label htmlFor="bank_name_input" className="block text-xs font-medium">
              {t("banking.name")}
            </label>
            <Input
              id="bank_name_input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t("banking.namePlaceholder")}
            />
          </div>
          <div>
            <label htmlFor="bank_bank_name" className="block text-xs font-medium">
              {t("banking.bankName")}
            </label>
            <Input
              id="bank_bank_name"
              value={bankName}
              onChange={(e) => setBankName(e.target.value)}
            />
          </div>
          <div>
            <label htmlFor="bank_acct_no" className="block text-xs font-medium">
              {t("banking.accountNumber")}
            </label>
            <Input
              id="bank_acct_no"
              value={accountNumber}
              onChange={(e) => setAccountNumber(e.target.value)}
            />
          </div>
          <div>
            <label htmlFor="bank_ledger" className="block text-xs font-medium">
              {t("banking.ledgerAccount")}
            </label>
            <select
              id="bank_ledger"
              className="mt-1 min-h-8 w-full rounded-md border border-input bg-background px-2"
              value={effectiveLedgerId}
              onChange={(e) => setLedgerId(e.target.value)}
            >
              {assetAccounts.map((account) => (
                <option key={account.id} value={account.id}>
                  {account.code} · {account.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="bank_opening" className="block text-xs font-medium">
              {t("banking.openingBalance")}
            </label>
            <Input
              id="bank_opening"
              inputMode="decimal"
              placeholder="0.00"
              value={openingBalance}
              onChange={(e) => setOpeningBalance(e.target.value)}
            />
          </div>
          <label className="flex min-h-8 items-center gap-2 self-end text-sm">
            <input
              type="checkbox"
              checked={isDefault}
              onChange={(e) => setIsDefault(e.target.checked)}
            />
            {t("banking.makeDefault")}
          </label>
        </div>
        <Button
          type="button"
          disabled={createMutation.isPending || name.trim() === "" || !effectiveLedgerId}
          onClick={() => void handleCreate()}
        >
          <Banknote aria-hidden="true" className="size-4" />
          {t("banking.addAccount")}
        </Button>
      </div>

      <div className="space-y-2 rounded-md border p-3">
        <label htmlFor="bank_charge_acct" className="block text-sm font-medium">
          {t("banking.chargeAccountSetting")}
        </label>
        <p className="m-0 text-xs text-muted-foreground">
          {t("banking.chargeAccountHint", {
            current: chargeSettingQuery.data?.account_name ?? "",
          })}
        </p>
        <select
          id="bank_charge_acct"
          className="min-h-11 rounded-md border border-input bg-background px-2"
          value={chargeSettingQuery.data?.configured_account_id ?? ""}
          onChange={(e) => void handleChargeAccount(e.target.value)}
          disabled={setChargeMutation.isPending}
        >
          <option value="">{t("banking.chargeAccountDefault")}</option>
          {expenseAccounts.map((account) => (
            <option key={account.id} value={account.id}>
              {account.code} · {account.name}
            </option>
          ))}
        </select>
      </div>
    </div>
  );
}

export function BankingPage() {
  const { t } = useTranslation();
  return (
    <section aria-label={t("banking.title")} className="space-y-4">
      <PageHeader title={t("banking.title")} description={t("banking.subtitle")} />
      <BankAccountsTab />
    </section>
  );
}
