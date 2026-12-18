// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  commands,
  type ApprovalRequestDto,
  type ApprovalRuleDto,
  type CreateUserInput,
  type ListAuditLogInput,
  type UserDto,
} from "@/types/generated/bindings";

export const usersKey = ["auth", "users"] as const;
export const approvalRulesKey = ["approvals", "rules"] as const;
export const approvalRequestsKey = ["approvals", "requests"] as const;
export const auditLogKey = ["audit-log"] as const;

export const roleLabels: Record<string, string> = {
  owner: "Owner",
  accountant: "Accountant",
  cashier: "Cashier",
  stock_keeper: "Stock keeper",
};

export const roleOptions = [
  "owner",
  "accountant",
  "cashier",
  "stock_keeper",
] as const;

export function useUsers(enabled = true) {
  return useQuery({
    queryKey: usersKey,
    queryFn: () => unwrapCommand(commands.listUsers()),
    enabled,
  });
}

export function useCreateUser() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateUserInput) =>
      unwrapCommand(commands.createUser(input)),
    onSuccess: () => void client.invalidateQueries({ queryKey: usersKey }),
  });
}

export function useUpdateUserRole() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, role }: { id: string; role: string }) =>
      unwrapCommand(commands.updateUserRole(id, role)),
    onSuccess: () => void client.invalidateQueries({ queryKey: usersKey }),
  });
}

export function useSetUserActive() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, active }: { id: string; active: boolean }) =>
      unwrapCommand(commands.setUserActive(id, active)),
    onSuccess: () => void client.invalidateQueries({ queryKey: usersKey }),
  });
}

export function useResetUserPassword() {
  return useMutation({
    mutationFn: ({ id, newPassword }: { id: string; newPassword: string }) =>
      unwrapCommand(commands.resetUserPassword(id, newPassword)),
  });
}

export function useApprovalRules(enabled = true) {
  return useQuery({
    queryKey: approvalRulesKey,
    queryFn: () => unwrapCommand(commands.getApprovalRules()),
    enabled,
  });
}

export function useSetApprovalRule() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({
      action,
      enabled,
      threshold,
    }: {
      action: string;
      enabled: boolean;
      threshold: string | null;
    }) =>
      unwrapCommand(
        commands.setApprovalRule(action, enabled, threshold),
      ),
    onSuccess: () =>
      void client.invalidateQueries({ queryKey: approvalRulesKey }),
  });
}

export function useApprovalRequests(status?: string, enabled = true) {
  return useQuery({
    queryKey: [...approvalRequestsKey, status ?? "all"],
    queryFn: () =>
      unwrapCommand(commands.listApprovalRequests(status ?? null)),
    enabled,
  });
}

export function useApproveRequest() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) =>
      unwrapCommand(commands.approveApprovalRequest(id)),
    onSuccess: () =>
      void client.invalidateQueries({ queryKey: approvalRequestsKey }),
  });
}

export function useRejectRequest() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) =>
      unwrapCommand(commands.rejectApprovalRequest(id)),
    onSuccess: () =>
      void client.invalidateQueries({ queryKey: approvalRequestsKey }),
  });
}

export function useAuditLog(input: ListAuditLogInput, enabled = true) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  return useQuery({
    queryKey: [...auditLogKey, businessId ?? "", input],
    queryFn: () => unwrapCommand(commands.listAuditLog(input)),
    enabled,
  });
}

export async function exportAuditLogCsv(
  input: ListAuditLogInput,
): Promise<string> {
  return unwrapCommand(commands.exportAuditLog(input));
}

export type {
  ApprovalRequestDto,
  ApprovalRuleDto,
  ListAuditLogInput,
  UserDto,
};
