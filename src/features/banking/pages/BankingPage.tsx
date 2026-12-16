// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useRef, useState, type ChangeEvent } from "react";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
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
  useBankStatementLines,
  useCommitBankStatementImport,
  useCreateBankAccount,
  usePreviewBankStatementImport,
  useSetBankChargeAccountSetting,
} from "@/features/banking/api/banking-api";
import type {
  StatementColumnMapping,
  StatementPreviewResult,
} from "@/types/generated/bindings";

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
      <Tabs defaultValue="accounts">
        <TabsList>
          <TabsTrigger value="accounts">{t("banking.accountsTab")}</TabsTrigger>
          <TabsTrigger value="import">{t("banking.importTab")}</TabsTrigger>
        </TabsList>
        <TabsContent value="accounts" className="mt-3">
          <BankAccountsTab />
        </TabsContent>
        <TabsContent value="import" className="mt-3">
          <BankStatementImportTab />
        </TabsContent>
      </Tabs>
    </section>
  );
}


export function BankStatementImportTab() {
  const { t } = useTranslation();
  const accountsQuery = useBankAccounts(true);
  const accounts = accountsQuery.data ?? [];
  const [bankAccountId, setBankAccountId] = useState("");
  const effectiveAccountId = accounts.some((a) => a.id === bankAccountId)
    ? bankAccountId
    : accounts[0]?.id ?? "";
  const [fileBytes, setFileBytes] = useState<number[] | null>(null);
  const [fileName, setFileName] = useState<string | null>(null);
  const [preview, setPreview] = useState<StatementPreviewResult | null>(null);
  const [mapping, setMapping] = useState<StatementColumnMapping | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  const previewMutation = usePreviewBankStatementImport();
  const commitMutation = useCommitBankStatementImport();
  const linesQuery = useBankStatementLines({
    bank_account_id: effectiveAccountId || null,
    status: null,
    limit: 200,
    offset: 0,
  });

  async function handleFile(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file || !effectiveAccountId) return;
    setError(null);
    setStatus(null);
    try {
      const buffer = await file.arrayBuffer();
      const bytes = Array.from(new Uint8Array(buffer));
      setFileBytes(bytes);
      setFileName(file.name);
      const result = await previewMutation.mutateAsync({
        bytes,
        file_name: file.name,
        bank_account_id: effectiveAccountId,
        mapping: null,
      });
      setPreview(result);
      setMapping(result.mapping);
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("banking.importFailed"),
      );
      setPreview(null);
    }
  }

  async function rePreview(next: StatementColumnMapping) {
    if (!fileBytes || !effectiveAccountId) return;
    setMapping(next);
    setError(null);
    try {
      const result = await previewMutation.mutateAsync({
        bytes: fileBytes,
        file_name: fileName,
        bank_account_id: effectiveAccountId,
        mapping: next,
      });
      setPreview(result);
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("banking.importFailed"),
      );
    }
  }

  async function handleCommit() {
    if (!fileBytes || !mapping || !effectiveAccountId) return;
    setError(null);
    setStatus(null);
    try {
      const result = await commitMutation.mutateAsync({
        bytes: fileBytes,
        file_name: fileName,
        bank_account_id: effectiveAccountId,
        mapping,
      });
      setStatus(
        t("banking.imported", {
          added: result.imported_count,
          duplicates: result.duplicate_count,
        }),
      );
      setPreview(null);
      setFileBytes(null);
      setFileName(null);
      setMapping(null);
      if (fileRef.current) fileRef.current.value = "";
      void linesQuery.refetch();
    } catch (err) {
      setError(
        err instanceof IpcError ? err.message : t("banking.importFailed"),
      );
    }
  }

  const headers = preview?.headers ?? [];
  function colValue(field: keyof StatementColumnMapping): string {
    const value = mapping?.[field];
    return typeof value === "number" ? String(value) : "";
  }
  function setCol(field: keyof StatementColumnMapping, raw: string) {
    if (!mapping) return;
    const next = { ...mapping };
    if (field === "date_col" || field === "description_col") {
      next[field] = raw === "" ? 0 : Number.parseInt(raw, 10);
    } else {
      next[field] = raw === "" ? null : Number.parseInt(raw, 10);
    }
    void rePreview(next);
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
      <div className="flex flex-wrap items-end gap-3">
        <div>
          <label htmlFor="stmt_bank" className="block text-xs font-medium">
            {t("banking.bankAccount")}
          </label>
          <select
            id="stmt_bank"
            className="mt-1 min-h-11 rounded-md border border-input bg-background px-2"
            value={effectiveAccountId}
            onChange={(e) => setBankAccountId(e.target.value)}
          >
            {accounts.map((account) => (
              <option key={account.id} value={account.id}>
                {account.name}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label htmlFor="stmt_file" className="block text-xs font-medium">
            {t("banking.statementFile")}
          </label>
          <input
            ref={fileRef}
            id="stmt_file"
            type="file"
            accept=".csv,.xlsx,text/csv"
            onChange={(e) => void handleFile(e)}
            className="mt-1 min-h-11 max-w-full"
          />
        </div>
      </div>

      {previewMutation.isPending && <p role="status">{t("banking.previewing")}</p>}

      {preview && headers.length > 0 && mapping && (
        <div className="space-y-3 rounded-md border p-3">
          <p className="m-0 text-sm font-medium" role="status">
            {t("banking.previewSummary", {
              total: preview.total_rows,
              valid: preview.valid_rows,
              duplicates: preview.duplicate_rows,
              errors: preview.error_rows,
            })}
          </p>
          <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
            {(
              [
                ["date_col", "banking.colDate", true],
                ["description_col", "banking.colDescription", true],
                ["reference_col", "banking.colReference", false],
                ["debit_col", "banking.colDebit", false],
                ["credit_col", "banking.colCredit", false],
                ["amount_col", "banking.colAmount", false],
                ["type_col", "banking.colType", false],
                ["balance_col", "banking.colBalance", false],
              ] as const
            ).map(([field, labelKey, required]) => (
              <div key={field}>
                <label htmlFor={`map_${field}`} className="block text-xs font-medium">
                  {t(labelKey)}
                </label>
                <select
                  id={`map_${field}`}
                  className="mt-1 min-h-8 w-full rounded-md border border-input bg-background px-2"
                  value={colValue(field)}
                  onChange={(e) => setCol(field, e.target.value)}
                >
                  <option value="">{required ? t("banking.colRequired") : "—"}</option>
                  {headers.map((header, idx) => (
                    <option key={idx} value={String(idx)}>
                      {header || `#${idx + 1}`}
                    </option>
                  ))}
                </select>
              </div>
            ))}
          </div>
          <div className="max-h-72 overflow-auto rounded border">
            <table className="w-full text-xs">
              <thead>
                <tr className="border-b bg-muted">
                  <th className="p-2">{t("banking.row")}</th>
                  <th className="p-2">{t("banking.colDate")}</th>
                  <th className="p-2">{t("banking.colDescription")}</th>
                  <th className="p-2">{t("banking.colDebit")}</th>
                  <th className="p-2">{t("banking.colCredit")}</th>
                  <th className="p-2">{t("banking.status")}</th>
                </tr>
              </thead>
              <tbody>
                {preview.rows.map((row) => (
                  <tr key={row.row_number} className="border-b">
                    <td className="p-2">{row.row_number}</td>
                    <td className="p-2">{row.txn_date || "—"}</td>
                    <td className="p-2">{row.description}</td>
                    <td className="p-2">{formatINR(row.debit)}</td>
                    <td className="p-2">{formatINR(row.credit)}</td>
                    <td className="p-2">
                      {!row.valid ? (
                        <span className="text-destructive">{row.errors.join("; ")}</span>
                      ) : row.duplicate ? (
                        <span className="text-muted-foreground">
                          {t("banking.duplicate")}
                        </span>
                      ) : (
                        <span className="text-success">{t("banking.valid")}</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Button
            type="button"
            disabled={
              commitMutation.isPending ||
              preview.error_rows > 0 ||
              preview.valid_rows === 0
            }
            onClick={() => void handleCommit()}
          >
            {commitMutation.isPending
              ? t("banking.importing")
              : t("banking.commitImport")}
          </Button>
        </div>
      )}

      <div className="space-y-2">
        <h2 className="m-0 text-base font-semibold">{t("banking.statementLines")}</h2>
        <div className="overflow-x-auto rounded-md border">
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b text-left">
                <th className="p-2">{t("banking.colDate")}</th>
                <th className="p-2">{t("banking.colDescription")}</th>
                <th className="p-2">{t("banking.colDebit")}</th>
                <th className="p-2">{t("banking.colCredit")}</th>
                <th className="p-2">{t("banking.status")}</th>
              </tr>
            </thead>
            <tbody>
              {(linesQuery.data ?? []).map((line) => (
                <tr key={line.id} className="border-b">
                  <td className="p-2">{line.txn_date}</td>
                  <td className="p-2">{line.description}</td>
                  <td className="p-2">{formatINR(line.debit)}</td>
                  <td className="p-2">{formatINR(line.credit)}</td>
                  <td className="p-2">{line.status}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
