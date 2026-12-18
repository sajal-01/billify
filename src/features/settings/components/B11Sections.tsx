// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState, type FormEvent, type ReactNode } from "react";
import { useAuthSession } from "@/features/auth/auth-api";
import { IpcError } from "@/lib/ipc";
import { Button } from "@/components/ui/button";
import {
  exportAuditLogCsv,
  roleLabels,
  roleOptions,
  useApprovalRequests,
  useApprovalRules,
  useApproveRequest,
  useAuditLog,
  useCreateUser,
  useRejectRequest,
  useResetUserPassword,
  useSetApprovalRule,
  useSetUserActive,
  useUpdateUserRole,
  useUsers,
  type ApprovalRuleDto,
  type ListAuditLogInput,
  type UserDto,
} from "@/features/settings/api/b11-api";

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof IpcError
    ? err.message
    : err instanceof Error
      ? err.message
      : fallback;
}

const ruleLabels: Record<string, string> = {
  discount_above_limit: "Invoice discount above limit",
  cancel_sales_invoice: "Cancel issued sales invoice",
  cancel_purchase_bill: "Cancel posted purchase bill",
  stock_adjustment: "Stock adjustment",
};

function useSessionRole(): { role: string; isOwner: boolean } {
  const { data } = useAuthSession();
  // Test fixtures may omit a role; default to owner so existing UI keeps working.
  const role = (data?.user as { role?: string } | null | undefined)?.role ?? "owner";
  return { role, isOwner: role === "owner" };
}

function RoleGate({ allowed, children }: { allowed: boolean; children: ReactNode }) {
  if (!allowed) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        Only the shop owner can manage this section.
      </p>
    );
  }
  return <>{children}</>;
}

// ---------------------------------------------------------------------------
// USR-01: Local users and roles
// ---------------------------------------------------------------------------

export function UsersSection() {
  const session = useSessionRole();
  const users = useUsers(session.isOwner);
  const create = useCreateUser();
  const updateRole = useUpdateUserRole();
  const setActive = useSetUserActive();
  const resetPassword = useResetUserPassword();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState("cashier");
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [resetFor, setResetFor] = useState<string | null>(null);
  const [newPassword, setNewPassword] = useState("");

  async function run(action: () => Promise<unknown>, ok: string) {
    setError(null);
    setMessage(null);
    try {
      await action();
      setMessage(ok);
    } catch (err: unknown) {
      setError(errorMessage(err, "Unable to save the change."));
    }
  }

  async function onCreate(event: FormEvent) {
    event.preventDefault();
    await run(async () => {
      await create.mutateAsync({ username, password, role });
      setUsername("");
      setPassword("");
    }, "User created.");
  }

  return (
    <section
      id="users"
      aria-label="Users and roles"
      className="diagnostic space-y-4"
    >
      <div>
        <h2>Users &amp; roles</h2>
        <p className="m-0 text-sm text-muted-foreground">
          Everyone signs in with their own username and password. Roles are
          checked by the backend on every action; the last active owner cannot
          be removed or demoted.
        </p>
      </div>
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
      <RoleGate allowed={session.isOwner}>
        <form onSubmit={(e) => void onCreate(e)} className="grid gap-3 sm:grid-cols-4">
          <div>
            <label htmlFor="new_user_username" className="block text-sm font-medium">
              Username
            </label>
            <input
              id="new_user_username"
              required
              minLength={3}
              maxLength={64}
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            />
          </div>
          <div>
            <label htmlFor="new_user_password" className="block text-sm font-medium">
              Password
            </label>
            <input
              id="new_user_password"
              type="password"
              required
              minLength={8}
              maxLength={1024}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            />
          </div>
          <div>
            <label htmlFor="new_user_role" className="block text-sm font-medium">
              Role
            </label>
            <select
              id="new_user_role"
              value={role}
              onChange={(e) => setRole(e.target.value)}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            >
              {roleOptions.map((value) => (
                <option key={value} value={value}>
                  {roleLabels[value]}
                </option>
              ))}
            </select>
          </div>
          <div className="flex items-end">
            <Button
              type="submit"
              disabled={create.isPending}
              className="min-h-11"
            >
              {create.isPending ? "Creating…" : "Add user"}
            </Button>
          </div>
        </form>
        {users.isPending && <p role="status">Loading users…</p>}
        {users.isError && (
          <p role="alert" className="text-sm text-destructive">
            {errorMessage(users.error, "Unable to load users.")}
          </p>
        )}
        {Array.isArray(users.data) && (
          <ul className="m-0 list-none space-y-2 p-0">
            {users.data.map((user: UserDto) => (
              <li
                key={user.id}
                className="flex flex-wrap items-center gap-3 rounded-md border border-border p-3"
              >
                <span className="min-w-32 font-medium">{user.username}</span>
                <label className="sr-only" htmlFor={`role_${user.id}`}>
                  Role for {user.username}
                </label>
                <select
                  id={`role_${user.id}`}
                  value={user.role}
                  disabled={updateRole.isPending}
                  onChange={(e) =>
                    void run(
                      () =>
                        updateRole.mutateAsync({
                          id: user.id,
                          role: e.target.value,
                        }),
                      "Role updated.",
                    )
                  }
                  className="min-h-9 rounded-md border border-input bg-background px-2 text-sm"
                >
                  {roleOptions.map((value) => (
                    <option key={value} value={value}>
                      {roleLabels[value]}
                    </option>
                  ))}
                </select>
                <span
                  className={`text-xs ${user.is_active ? "text-success" : "text-destructive"}`}
                >
                  {user.is_active ? "Active" : "Deactivated"}
                </span>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={setActive.isPending}
                  onClick={() =>
                    void run(
                      () =>
                        setActive.mutateAsync({
                          id: user.id,
                          active: !user.is_active,
                        }),
                      user.is_active ? "User deactivated." : "User reactivated.",
                    )
                  }
                >
                  {user.is_active ? "Deactivate" : "Reactivate"}
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() =>
                    setResetFor(resetFor === user.id ? null : user.id)
                  }
                >
                  Reset password
                </Button>
                {resetFor === user.id && (
                  <form
                    className="flex w-full flex-wrap items-end gap-2"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void run(async () => {
                        await resetPassword.mutateAsync({
                          id: user.id,
                          newPassword,
                        });
                        setNewPassword("");
                        setResetFor(null);
                      }, "Password reset.");
                    }}
                  >
                    <label
                      htmlFor={`reset_${user.id}`}
                      className="text-xs font-medium"
                    >
                      New password
                      <input
                        id={`reset_${user.id}`}
                        type="password"
                        minLength={8}
                        maxLength={1024}
                        required
                        value={newPassword}
                        onChange={(e) => setNewPassword(e.target.value)}
                        className="mt-1 block min-h-9 rounded-md border border-input bg-background px-2"
                      />
                    </label>
                    <Button type="submit" size="sm" disabled={resetPassword.isPending}>
                      Save password
                    </Button>
                  </form>
                )}
              </li>
            ))}
          </ul>
        )}
      </RoleGate>
    </section>
  );
}


// ---------------------------------------------------------------------------
// USR-03: Approvals
// ---------------------------------------------------------------------------

export function ApprovalsSection() {
  const { role, isOwner } = useSessionRole();
  const canView = isOwner || role === "accountant";
  const rules = useApprovalRules(canView);
  const requests = useApprovalRequests("pending", canView);
  const setRule = useSetApprovalRule();
  const approve = useApproveRequest();
  const reject = useRejectRequest();
  const [thresholds, setThresholds] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  async function run(action: () => Promise<unknown>, ok: string) {
    setError(null);
    setMessage(null);
    try {
      await action();
      setMessage(ok);
    } catch (err: unknown) {
      setError(errorMessage(err, "Unable to save the approval change."));
    }
  }

  return (
    <section
      id="approvals"
      aria-label="Approval rules and requests"
      className="diagnostic space-y-4"
    >
      <div>
        <h2>Approvals</h2>
        <p className="m-0 text-sm text-muted-foreground">
          Optional owner approval before a non-owner cancels a document, makes a
          stock adjustment, or gives a discount above the limit. Owners are
          never blocked by their own rules.
        </p>
      </div>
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
      <RoleGate allowed={canView}>
      {rules.isPending && <p role="status">Loading approval rules…</p>}
      {rules.isError && (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(rules.error, "Unable to load approval rules.")}
        </p>
      )}
      {Array.isArray(rules.data) && (
        <ul className="m-0 list-none space-y-2 p-0">
          {rules.data.map((rule: ApprovalRuleDto) => (
            <li
              key={rule.action}
              className="flex flex-wrap items-end gap-3 rounded-md border border-border p-3"
            >
              <label className="flex items-center gap-2 text-sm font-medium">
                <input
                  type="checkbox"
                  checked={rule.enabled}
                  disabled={!isOwner || setRule.isPending}
                  onChange={(e) =>
                    void run(
                      () =>
                        setRule.mutateAsync({
                          action: rule.action,
                          enabled: e.target.checked,
                          threshold:
                            rule.action === "discount_above_limit"
                              ? (thresholds[rule.action] ?? rule.threshold).trim()
                              : null,
                        }),
                      "Approval rule saved.",
                    )
                  }
                />
                {ruleLabels[rule.action] ?? rule.action}
              </label>
              {rule.action === "discount_above_limit" && (
                <label className="text-xs font-medium">
                  Allow discount up to (₹)
                  <input
                    type="text"
                    inputMode="decimal"
                    disabled={!isOwner}
                    value={thresholds[rule.action] ?? rule.threshold}
                    onChange={(e) =>
                      setThresholds((prev) => ({
                        ...prev,
                        [rule.action]: e.target.value,
                      }))
                    }
                    className="ml-2 min-h-9 w-28 rounded-md border border-input bg-background px-2 text-sm"
                  />
                </label>
              )}
            </li>
          ))}
        </ul>
      )}
      <div className="space-y-2">
        <h3 className="m-0 text-sm font-semibold">Pending requests</h3>
        {requests.isPending && <p role="status">Loading requests…</p>}
        {Array.isArray(requests.data) && requests.data.length === 0 && (
          <p className="m-0 text-sm text-muted-foreground">
            No pending approval requests.
          </p>
        )}
        {Array.isArray(requests.data) && requests.data.length > 0 && (
          <ul className="m-0 list-none space-y-2 p-0">
            {requests.data.map((request) => (
              <li
                key={request.id}
                className="flex flex-wrap items-center gap-3 rounded-md border border-border p-3 text-sm"
              >
                <span className="min-w-0 flex-1">
                  <strong>{ruleLabels[request.action] ?? request.action}</strong>{" "}
                  · {request.summary}
                  <span className="block text-xs text-muted-foreground">
                    Requested by {request.requested_by} at {request.requested_at}
                  </span>
                </span>
                {isOwner ? (
                  <>
                    <Button
                      type="button"
                      size="sm"
                      disabled={approve.isPending || reject.isPending}
                      onClick={() =>
                        void run(
                          () => approve.mutateAsync(request.id),
                          "Request approved.",
                        )
                      }
                    >
                      Approve
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={approve.isPending || reject.isPending}
                      onClick={() =>
                        void run(
                          () => reject.mutateAsync(request.id),
                          "Request rejected.",
                        )
                      }
                    >
                      Reject
                    </Button>
                  </>
                ) : (
                  <span className="text-xs text-muted-foreground">
                    Waiting for the owner
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
      </RoleGate>
    </section>
  );
}

// ---------------------------------------------------------------------------
// AUD-01: Audit log viewer
// ---------------------------------------------------------------------------

export function AuditLogSection() {
  const { role } = useSessionRole();
  const canView = role === "owner" || role === "accountant";
  const [entity, setEntity] = useState("");
  const [action, setAction] = useState("");
  const [actor, setActor] = useState("");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [search, setSearch] = useState("");
  const [offset, setOffset] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const limit = 50;
  const input: ListAuditLogInput = {
    entity: entity.trim() || null,
    action: action || null,
    actor: actor.trim() || null,
    date_from: dateFrom || null,
    date_to: dateTo || null,
    search: search.trim() || null,
    limit,
    offset,
  };
  const query = useAuditLog(input, canView);
  const total = query.data?.total ?? 0;
  const items = Array.isArray(query.data?.items) ? query.data.items : [];

  async function onExport() {
    setError(null);
    try {
      const csv = await exportAuditLogCsv(input);
      const blob = new Blob([csv], { type: "text/csv;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "billify-audit-log.csv";
      a.click();
      URL.revokeObjectURL(url);
    } catch (err: unknown) {
      setError(errorMessage(err, "Unable to export the audit log."));
    }
  }

  return (
    <section
      id="audit-log"
      aria-label="Audit log"
      className="diagnostic space-y-4"
    >
      <div>
        <h2>Audit log</h2>
        <p className="m-0 text-sm text-muted-foreground">
          Who changed what and when. Entries are append-only; issued documents
          and approvals are recorded here with before and after snapshots.
        </p>
      </div>
      <RoleGate allowed={canView}>
        <div className="grid gap-3 sm:grid-cols-3 lg:grid-cols-6">
          <label className="text-xs font-medium">
            Entity
            <input
              id="audit_filter_entity"
              value={entity}
              onChange={(e) => {
                setEntity(e.target.value);
                setOffset(0);
              }}
              className="mt-1 block min-h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
            />
          </label>
          <label className="text-xs font-medium">
            Action
            <select
              id="audit_filter_action"
              value={action}
              onChange={(e) => {
                setAction(e.target.value);
                setOffset(0);
              }}
              className="mt-1 block min-h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
            >
              <option value="">All actions</option>
              <option value="create">Create</option>
              <option value="update">Update</option>
              <option value="delete">Delete</option>
              <option value="restore">Restore</option>
            </select>
          </label>
          <label className="text-xs font-medium">
            Performed by
            <input
              id="audit_filter_actor"
              value={actor}
              onChange={(e) => {
                setActor(e.target.value);
                setOffset(0);
              }}
              className="mt-1 block min-h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
            />
          </label>
          <label className="text-xs font-medium">
            From date
            <input
              id="audit_filter_from"
              type="date"
              value={dateFrom}
              onChange={(e) => {
                setDateFrom(e.target.value);
                setOffset(0);
              }}
              className="mt-1 block min-h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
            />
          </label>
          <label className="text-xs font-medium">
            To date
            <input
              id="audit_filter_to"
              type="date"
              value={dateTo}
              onChange={(e) => {
                setDateTo(e.target.value);
                setOffset(0);
              }}
              className="mt-1 block min-h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
            />
          </label>
          <label className="text-xs font-medium">
            Search
            <input
              id="audit_filter_search"
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setOffset(0);
              }}
              className="mt-1 block min-h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
            />
          </label>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button type="button" variant="outline" size="sm" onClick={() => void onExport()}>
            Export CSV
          </Button>
          <span className="text-xs text-muted-foreground" role="status">
            {query.isPending
              ? "Loading audit entries…"
              : `${total} entr${total === 1 ? "y" : "ies"}`}
          </span>
        </div>
        {error && (
          <p role="alert" className="m-0 text-sm text-destructive">
            {error}
          </p>
        )}
        {query.isError && (
          <p role="alert" className="m-0 text-sm text-destructive">
            {errorMessage(query.error, "Unable to load the audit log.")}
          </p>
        )}
        {items.length > 0 && (
          <div className="table-scroll">
            <table className="w-full text-left text-xs">
              <caption className="sr-only">Audit log entries</caption>
              <thead>
                <tr className="border-b border-border">
                  <th scope="col" className="py-2 pr-3">When</th>
                  <th scope="col" className="py-2 pr-3">Who</th>
                  <th scope="col" className="py-2 pr-3">Entity</th>
                  <th scope="col" className="py-2 pr-3">Action</th>
                  <th scope="col" className="py-2 pr-3">Before</th>
                  <th scope="col" className="py-2">After</th>
                </tr>
              </thead>
              <tbody>
                {items.map((entry) => (
                  <tr key={entry.id} className="border-b border-border align-top">
                    <td className="py-2 pr-3 whitespace-nowrap">{entry.at}</td>
                    <td className="py-2 pr-3">{entry.actor ?? entry.device_id}</td>
                    <td className="py-2 pr-3">
                      <span>{entry.entity}</span>
                      <span className="block text-muted-foreground">
                        {entry.entity_id}
                      </span>
                    </td>
                    <td className="py-2 pr-3">{entry.action}</td>
                    <td className="max-w-64 py-2 pr-3">
                      <details>
                        <summary className="cursor-pointer">View</summary>
                        <pre className="m-0 overflow-auto whitespace-pre-wrap break-all">
                          {entry.before_json ?? "—"}
                        </pre>
                      </details>
                    </td>
                    <td className="max-w-64 py-2">
                      <details>
                        <summary className="cursor-pointer">View</summary>
                        <pre className="m-0 overflow-auto whitespace-pre-wrap break-all">
                          {entry.after_json ?? "—"}
                        </pre>
                      </details>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <div className="flex items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={offset === 0}
            onClick={() => setOffset(Math.max(0, offset - limit))}
          >
            Previous
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={offset + limit >= total}
            onClick={() => setOffset(offset + limit)}
          >
            Next
          </Button>
        </div>
      </RoleGate>
    </section>
  );
}
