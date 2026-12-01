// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import {
  createAccountSchema,
  type CreateAccountFormValues,
} from "@/features/reports/schemas/account-schema";
import {
  useAccountsList,
  useCreateAccount,
  useSetAccountActive,
} from "@/features/reports/api/reports-api";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { IpcError } from "@/lib/ipc";

export function ChartOfAccountsTab({ scope }: { scope: QueryScope | null }) {
  const accountsQuery = useAccountsList(scope, false);
  const createMut = useCreateAccount(scope);
  const toggleMut = useSetAccountActive(scope);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);

  const {
    register,
    handleSubmit,
    reset,
    control,
    setError,
    formState: { errors },
  } = useForm<CreateAccountFormValues>({
    resolver: zodResolver(createAccountSchema),
    defaultValues: {
      code: "",
      name: "",
      account_type: "expense",
      parent_id: "",
    },
  });

  const selectedType = useWatch({ control, name: "account_type" });
  const accounts = accountsQuery.data ?? [];
  const matchingParents = accounts.filter(
    (a) => a.is_active && a.account_type === selectedType,
  );

  async function onSubmit(values: CreateAccountFormValues) {
    setSubmitError(null);
    try {
      await createMut.mutateAsync({
        code: values.code.trim(),
        name: values.name.trim(),
        account_type: values.account_type,
        parent_id: values.parent_id?.trim() || null,
      });
      reset();
      setDialogOpen(false);
    } catch (err) {
      if (err instanceof IpcError) {
        setSubmitError(err.message);
        if (err.fields) {
          for (const [k, msg] of Object.entries(err.fields)) {
            if (
              k === "code" ||
              k === "name" ||
              k === "account_type" ||
              k === "parent_id"
            ) {
              setError(k, { message: msg });
            }
          }
        }
      } else {
        setSubmitError("Unable to create custom account.");
      }
    }
  }

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="m-0 text-base font-semibold">Chart of Accounts</h2>
          <p className="m-0 text-xs text-muted-foreground">
            30 seeded Indian SME system accounts plus custom accounts. System
            accounts cannot be deactivated.
          </p>
        </div>
        <button
          type="button"
          onClick={() => {
            setSubmitError(null);
            setDialogOpen(true);
          }}
          className="min-h-[44px] rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground"
        >
          + Add custom account
        </button>
      </div>

      {dialogOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-labelledby="add_account_title"
          className="diagnostic space-y-3 border-2 border-primary"
        >
          <div className="flex items-center justify-between">
            <h3 id="add_account_title" className="m-0 text-sm font-semibold">
              Add Custom Account
            </h3>
            <button
              type="button"
              onClick={() => setDialogOpen(false)}
              className="text-xs underline"
            >
              Close
            </button>
          </div>
          {submitError && (
            <p role="alert" className="m-0 text-xs text-destructive">
              {submitError}
            </p>
          )}
          <form
            noValidate
            onSubmit={(e) => {
              void handleSubmit(onSubmit)(e);
            }}
            className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4"
          >
            <div>
              <label htmlFor="acct_code" className="block text-xs font-medium">
                Code *
              </label>
              <input
                id="acct_code"
                type="text"
                placeholder="e.g. 5210"
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                {...register("code")}
              />
              {errors.code && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {errors.code.message}
                </p>
              )}
            </div>

            <div>
              <label htmlFor="acct_name" className="block text-xs font-medium">
                Account Name *
              </label>
              <input
                id="acct_name"
                type="text"
                placeholder="e.g. Electricity Expense"
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                {...register("name")}
              />
              {errors.name && (
                <p role="alert" className="mt-1 text-xs text-destructive">
                  {errors.name.message}
                </p>
              )}
            </div>

            <div>
              <label htmlFor="acct_type" className="block text-xs font-medium">
                Type *
              </label>
              <select
                id="acct_type"
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                {...register("account_type")}
              >
                <option value="asset">Asset</option>
                <option value="liability">Liability</option>
                <option value="equity">Equity</option>
                <option value="income">Income</option>
                <option value="expense">Expense</option>
              </select>
            </div>

            <div>
              <label
                htmlFor="acct_parent"
                className="block text-xs font-medium"
              >
                Parent Account (optional)
              </label>
              <select
                id="acct_parent"
                className="mt-1 min-h-[44px] w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                {...register("parent_id")}
              >
                <option value="">None (Top-level)</option>
                {matchingParents.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.code} — {p.name}
                  </option>
                ))}
              </select>
            </div>

            <div className="sm:col-span-2 lg:col-span-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setDialogOpen(false)}
                className="min-h-[44px] rounded-md border border-border px-4 text-sm"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={createMut.isPending}
                className="min-h-[44px] rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground"
              >
                {createMut.isPending ? "Saving…" : "Save account"}
              </button>
            </div>
          </form>
        </div>
      )}

      {accountsQuery.isPending ? (
        <p role="status">Loading chart of accounts…</p>
      ) : accountsQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load chart of accounts.</p>
          <button
            type="button"
            onClick={() => {
              void accountsQuery.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : (
        <div className="overflow-x-auto rounded-md border border-border">
          <table className="w-full text-left text-xs sm:text-sm">
            <thead className="border-b bg-muted">
              <tr>
                <th className="p-2">Code</th>
                <th className="p-2">Name</th>
                <th className="p-2">Type</th>
                <th className="p-2">Origin</th>
                <th className="p-2">Status</th>
                <th className="p-2 text-right">Action</th>
              </tr>
            </thead>
            <tbody>
              {accounts.map((acct) => (
                <tr key={acct.id} className="border-b">
                  <td className="p-2 font-mono">{acct.code}</td>
                  <td className="p-2 font-medium">{acct.name}</td>
                  <td className="p-2 capitalize text-muted-foreground">
                    {acct.account_type}
                  </td>
                  <td className="p-2 text-xs">
                    {acct.is_system ? "System" : "Custom"}
                  </td>
                  <td className="p-2">
                    <span
                      className={`rounded border px-1.5 py-0.5 text-xs ${
                        acct.is_active
                          ? "border-success text-success"
                          : "border-muted-foreground text-muted-foreground"
                      }`}
                    >
                      {acct.is_active ? "Active" : "Inactive"}
                    </span>
                  </td>
                  <td className="p-2 text-right">
                    {acct.is_system ? (
                      <span className="text-xs text-muted-foreground">
                        Protected
                      </span>
                    ) : (
                      <button
                        type="button"
                        disabled={toggleMut.isPending}
                        onClick={() => {
                          void toggleMut.mutateAsync({
                            id: acct.id,
                            isActive: !acct.is_active,
                          });
                        }}
                        className="rounded border border-border px-2.5 py-1 text-xs"
                      >
                        {acct.is_active ? "Deactivate" : "Reactivate"}
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
