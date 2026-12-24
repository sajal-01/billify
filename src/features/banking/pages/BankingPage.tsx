// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { DatePickerInput } from "@/components/ui/date-picker-input";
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
  useBankDrafts,
  useBankStatementLines,
  useCommitBankStatementImport,
  useConfirmBankMatch,
  useCreateBankAccount,
  useCreateBankDraft,
  useDiscardBankDraft,
  useMatchProposals,
  usePostBankDraft,
  usePdcRegister,
  usePreviewBankStatementImport,
  useReconciliationStatement,
  useSetBankChargeAccountSetting,
  useUnmatchBankLine,
} from "@/features/banking/api/banking-api";
import { usePartiesList } from "@/features/parties/api/parties-api";
import { useReversePayment, useUpdateChequeStatus } from "@/features/payments/api/payments-api";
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
        <table data-slot="table" className="w-full text-sm">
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

export function BankMatchesTab() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const accountsQuery = useBankAccounts(true);
  const accounts = accountsQuery.data ?? [];
  const [bankAccountId, setBankAccountId] = useState("");
  const effectiveAccountId = accounts.some((a) => a.id === bankAccountId)
    ? bankAccountId
    : accounts[0]?.id ?? "";
  const proposalsQuery = useMatchProposals(
    { bank_account_id: effectiveAccountId, date_window_days: null },
    effectiveAccountId !== "",
  );
  const linesQuery = useBankStatementLines({
    bank_account_id: effectiveAccountId || null,
    status: null,
    limit: 200,
    offset: 0,
  });
  const draftsQuery = useBankDrafts({
    line_id: null,
    bank_account_id: effectiveAccountId || null,
  });
  const partiesQuery = usePartiesList(scope, {
    search: "",
    partyType: "all",
    activeFilter: "active",
    sortBy: "name",
    sortDir: "asc",
    limit: 200,
    offset: 0,
  });
  const confirmMutation = useConfirmBankMatch();
  const unmatchMutation = useUnmatchBankLine();
  const createDraftMutation = useCreateBankDraft();
  const postDraftMutation = usePostBankDraft();
  const discardDraftMutation = useDiscardBankDraft();
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [draftChoice, setDraftChoice] = useState<Record<string, { kind: string; partyId: string }>>({});

  const matchedLines = (linesQuery.data ?? []).filter((l) => l.status === "matched");

  async function handleConfirm(lineId: string, paymentIds: string[]) {
    setError(null);
    setStatus(null);
    try {
      await confirmMutation.mutateAsync({ line_id: lineId, payment_ids: paymentIds });
      setStatus(t("banking.confirmMatchDone"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
    }
  }

  async function handleUnmatch(lineId: string) {
    setError(null);
    setStatus(null);
    try {
      await unmatchMutation.mutateAsync(lineId);
      setStatus(t("banking.unmatchDone"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
    }
  }

  async function handleCreateDraft(lineId: string) {
    const choice = draftChoice[lineId] ?? { kind: "charge", partyId: "" };
    setError(null);
    setStatus(null);
    try {
      await createDraftMutation.mutateAsync({
        line_id: lineId,
        kind: choice.kind,
        party_id: choice.partyId || null,
        expense_account_id: null,
        description: null,
      });
      setStatus(t("banking.draftCreated"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
    }
  }

  async function handlePostDraft(draftId: string) {
    setError(null);
    setStatus(null);
    try {
      await postDraftMutation.mutateAsync(draftId);
      setStatus(t("banking.draftPosted"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
    }
  }

  async function handleDiscardDraft(draftId: string) {
    setError(null);
    setStatus(null);
    try {
      await discardDraftMutation.mutateAsync(draftId);
      setStatus(t("banking.draftDiscarded"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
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
      <div>
        <label htmlFor="match_bank" className="block text-xs font-medium">
          {t("banking.bankAccount")}
        </label>
        <select
          id="match_bank"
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

      <div className="space-y-2">
        <h2 className="m-0 text-base font-semibold">{t("banking.proposals")}</h2>
        {(proposalsQuery.data ?? []).length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("banking.noProposals")}</p>
        ) : (
          <ul className="m-0 list-none space-y-2 p-0">
            {(proposalsQuery.data ?? []).map((entry) => (
              <li key={entry.line.id} className="rounded-md border p-3">
                <p className="m-0 text-sm font-medium">
                  {entry.line.txn_date} · {entry.line.description} ·{" "}
                  {formatINR(entry.line.credit !== "0.00" ? entry.line.credit : entry.line.debit)}
                </p>
                {entry.proposals.length === 0 ? (
                  <div className="mt-2 flex flex-wrap items-end gap-2">
                    <select
                      aria-label={`${t("banking.draftKind")} ${entry.line.id}`}
                      className="min-h-8 rounded-md border border-input bg-background px-2"
                      value={draftChoice[entry.line.id]?.kind ?? "charge"}
                      onChange={(e) =>
                        setDraftChoice((prev) => ({
                          ...prev,
                          [entry.line.id]: {
                            kind: e.target.value,
                            partyId: prev[entry.line.id]?.partyId ?? "",
                          },
                        }))
                      }
                    >
                      <option value="charge">{t("banking.draftCharge")}</option>
                      <option value="receipt">{t("banking.draftReceipt")}</option>
                      <option value="payment">{t("banking.draftPayment")}</option>
                    </select>
                    {(draftChoice[entry.line.id]?.kind ?? "charge") !== "charge" && (
                      <select
                        aria-label={`${t("banking.draftParty")} ${entry.line.id}`}
                        className="min-h-8 rounded-md border border-input bg-background px-2"
                        value={draftChoice[entry.line.id]?.partyId ?? ""}
                        onChange={(e) =>
                          setDraftChoice((prev) => ({
                            ...prev,
                            [entry.line.id]: {
                              kind: prev[entry.line.id]?.kind ?? "charge",
                              partyId: e.target.value,
                            },
                          }))
                        }
                      >
                        <option value="">{t("banking.draftParty")}</option>
                        {(partiesQuery.data?.items ?? []).map((party) => (
                          <option key={party.id} value={party.id}>
                            {party.name}
                          </option>
                        ))}
                      </select>
                    )}
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => void handleCreateDraft(entry.line.id)}
                    >
                      {t("banking.createDraft")}
                    </Button>
                  </div>
                ) : (
                  <ul className="mt-2 space-y-1">
                    {entry.proposals.map((proposal) => (
                      <li key={proposal.payment_ids.join(",")} className="flex flex-wrap items-center justify-between gap-2 text-sm">
                        <span>
                          {proposal.reason}: {proposal.doc_numbers.join(" + ")} ({formatINR(proposal.total)})
                        </span>
                        <Button
                          type="button"
                          size="sm"
                          onClick={() =>
                            void handleConfirm(entry.line.id, proposal.payment_ids)
                          }
                        >
                          {t("banking.confirm")}
                        </Button>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="space-y-2">
        <h2 className="m-0 text-base font-semibold">{t("banking.matched")}</h2>
        {matchedLines.length === 0 ? (
          <p className="text-sm text-muted-foreground">—</p>
        ) : (
          <ul className="m-0 list-none space-y-1 p-0">
            {matchedLines.map((line) => (
              <li key={line.id} className="flex items-center justify-between gap-2 rounded border p-2 text-sm">
                <span>
                  {line.txn_date} · {line.description} ·{" "}
                  {formatINR(line.credit !== "0.00" ? line.credit : line.debit)}
                </span>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => void handleUnmatch(line.id)}
                >
                  {t("banking.unmatch")}
                </Button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="space-y-2">
        <h2 className="m-0 text-base font-semibold">{t("banking.drafts")}</h2>
        {(draftsQuery.data ?? []).length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("banking.noDrafts")}</p>
        ) : (
          <ul className="m-0 list-none space-y-2 p-0">
            {(draftsQuery.data ?? []).map((draft) => (
              <li key={draft.id} className="flex flex-wrap items-center justify-between gap-2 rounded border p-2 text-sm">
                <span>
                  {draft.txn_date} · {draft.kind} · {formatINR(draft.amount)} · {draft.status}
                  {draft.party_name ? ` · ${draft.party_name}` : ""}
                </span>
                {draft.status === "draft" && (
                  <span className="flex gap-1">
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => void handlePostDraft(draft.id)}
                    >
                      {t("banking.postDraft")}
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => void handleDiscardDraft(draft.id)}
                    >
                      {t("banking.discardDraft")}
                    </Button>
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

export function BankReconciliationTab() {
  const { t } = useTranslation();
  const [bankAccountId, setBankAccountId] = useState("");
  const [asOf, setAsOf] = useState(() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  });
  const accountsQuery = useBankAccounts(true);
  const accounts = accountsQuery.data ?? [];
  const effectiveAccountId = accounts.some((a) => a.id === bankAccountId)
    ? bankAccountId
    : accounts[0]?.id ?? "";
  const statementQuery = useReconciliationStatement(
    { bank_account_id: effectiveAccountId, as_of_date: asOf },
    effectiveAccountId !== "" && /^\d{4}-\d{2}-\d{2}$/.test(asOf),
  );
  const data = statementQuery.data;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end gap-3">
        <div>
          <label htmlFor="recon_bank" className="block text-xs font-medium">
            {t("banking.bankAccount")}
          </label>
          <select
            id="recon_bank"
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
          <label htmlFor="recon_asof" className="block text-xs font-medium">
            {t("banking.asOfDate")}
          </label>
          <DatePickerInput
            id="recon_asof"
            value={asOf}
            onValueChange={setAsOf}
          />
        </div>
      </div>
      {data && (
        <table data-slot="table" className="w-full max-w-xl text-sm">
          <tbody>
            <tr className="border-b">
              <td className="p-2">{t("banking.bookBalance")}</td>
              <td className="p-2 text-right">
                {formatINR(data.book_balance)} {data.book_side}
              </td>
            </tr>
            <tr className="border-b">
              <td className="p-2">{t("banking.statementBalance")}</td>
              <td className="p-2 text-right">{formatINR(data.statement_balance)}</td>
            </tr>
            <tr className="border-b">
              <td className="p-2">{t("banking.addBookOnlyDebits")}</td>
              <td className="p-2 text-right">{formatINR(data.book_only_debits)}</td>
            </tr>
            <tr className="border-b">
              <td className="p-2">{t("banking.lessBookOnlyCredits")}</td>
              <td className="p-2 text-right">{formatINR(data.book_only_credits)}</td>
            </tr>
            <tr className="border-b">
              <td className="p-2">{t("banking.adjustedStatementBalance")}</td>
              <td className="p-2 text-right font-medium">
                {formatINR(data.adjusted_statement_balance)}
              </td>
            </tr>
            <tr>
              <td className="p-2 font-semibold">{t("banking.difference")}</td>
              <td className="p-2 text-right font-semibold">
                {formatINR(data.difference)} {data.difference_side}
              </td>
            </tr>
          </tbody>
        </table>
      )}
    </div>
  );
}

export function BankPdcTab() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const today = (() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  })();
  const [status, setStatus] = useState("pending");
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const registerQuery = usePdcRegister({
    as_of_date: today,
    status,
    bank_account_id: null,
  });
  const clearMutation = useUpdateChequeStatus(scope);
  const reverseMutation = useReversePayment(scope);

  async function handleClear(paymentId: string) {
    setError(null);
    setMessage(null);
    try {
      await clearMutation.mutateAsync({ paymentId, chequeStatus: "cleared" });
      setMessage(t("banking.pdcCleared"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
    }
  }

  async function handleBounce(row: { payment_id: string; doc_number: string }) {
    setError(null);
    setMessage(null);
    try {
      await reverseMutation.mutateAsync({
        paymentId: row.payment_id,
        reversalDate: today,
        reason: `Cheque ${row.doc_number} dishonoured`,
        markChequeBounced: true,
      });
      setMessage(t("banking.pdcBounced"));
    } catch (err) {
      setError(err instanceof IpcError ? err.message : t("banking.saveFailed"));
    }
  }

  return (
    <div className="space-y-3">
      {message && (
        <p role="status" className="m-0 text-sm text-success">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {error}
        </p>
      )}
      <div>
        <label htmlFor="pdc_status" className="block text-xs font-medium">
          {t("banking.status")}
        </label>
        <select
          id="pdc_status"
          className="mt-1 min-h-11 rounded-md border border-input bg-background px-2"
          value={status}
          onChange={(e) => setStatus(e.target.value)}
        >
          <option value="pending">{t("banking.pdcPending")}</option>
          <option value="cleared">{t("banking.pdcClearedStatus")}</option>
          <option value="bounced">{t("banking.pdcBouncedStatus")}</option>
          <option value="all">{t("banking.pdcAll")}</option>
        </select>
      </div>
      <div className="overflow-x-auto rounded-md border">
        <table data-slot="table" className="w-full text-sm">
          <thead>
            <tr className="border-b text-left">
              <th className="p-2">{t("banking.pdcDoc")}</th>
              <th className="p-2">{t("banking.draftParty")}</th>
              <th className="p-2">{t("banking.pdcCheque")}</th>
              <th className="p-2">{t("banking.pdcDate")}</th>
              <th className="p-2">{t("banking.pdcAmount")}</th>
              <th className="p-2">{t("banking.status")}</th>
              <th className="p-2">{t("banking.actions")}</th>
            </tr>
          </thead>
          <tbody>
            {(registerQuery.data ?? []).map((row) => (
              <tr key={row.payment_id} className="border-b">
                <td className="p-2">{row.doc_number}</td>
                <td className="p-2">{row.party_name}</td>
                <td className="p-2">{row.cheque_number ?? "—"}</td>
                <td className="p-2">
                  {row.cheque_date ?? "—"}
                  {row.overdue && (
                    <span className="ms-1 text-xs text-destructive">
                      ({Math.abs(row.days_until_due)}d)
                    </span>
                  )}
                </td>
                <td className="p-2">{formatINR(row.amount)}</td>
                <td className="p-2">{row.cheque_status}</td>
                <td className="p-2">
                  {row.cheque_status === "pending" && row.payment_status === "posted" && (
                    <span className="flex gap-1">
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => void handleClear(row.payment_id)}
                      >
                        {t("banking.pdcClear")}
                      </Button>
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => void handleBounce(row)}
                      >
                        {t("banking.pdcBounce")}
                      </Button>
                    </span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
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
          <TabsTrigger value="matches">{t("banking.matchesTab")}</TabsTrigger>
          <TabsTrigger value="statement">{t("banking.statementTab")}</TabsTrigger>
          <TabsTrigger value="pdc">{t("banking.pdcTab")}</TabsTrigger>
        </TabsList>
        <TabsContent value="accounts" className="mt-3">
          <BankAccountsTab />
        </TabsContent>
        <TabsContent value="import" className="mt-3">
          <BankStatementImportTab />
        </TabsContent>
        <TabsContent value="matches" className="mt-3">
          <BankMatchesTab />
        </TabsContent>
        <TabsContent value="statement" className="mt-3">
          <BankReconciliationTab />
        </TabsContent>
        <TabsContent value="pdc" className="mt-3">
          <BankPdcTab />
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
            <table data-slot="table" className="w-full text-xs">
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
          <table data-slot="table" className="w-full text-sm">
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
