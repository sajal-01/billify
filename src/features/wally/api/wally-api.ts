// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  type InfiniteData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { createFeatureQueryKeys } from "@/lib/ipc/query-keys";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type ChatEffort,
  type ChatEvent,
  type ChatFailure,
  type ChatStart,
  type DownloadProgress,
  type ModelTier,
  type Requirement,
  type SetAgentActionPinInput,
  type SetAgentPolicyInput,
  type WallyConversation_Serialize,
  type WallyConversationPage_Serialize,
  type WallyConversationSummary,
  type WallyPreferences,
  type WallySettingsInput,
} from "@/types/generated/bindings";
import { validateWallyInvoice } from "../lib/invoice-review";

export const EVENT_CHUNK = "wally:chunk";
export const EVENT_DONE = "wally:done";
export const EVENT_ERROR = "wally:error";
export const EVENT_MODEL_PROGRESS = "wally:model-progress";
export const EVENT_MODEL_INSTALLED = "wally:model-installed";
export const EVENT_MODEL_ERROR = "wally:model-error";

export const wallyKeys = {
  ...createFeatureQueryKeys("wally"),
  status: () => ["wally", "status"] as const,
  conversations: () => ["wally", "conversations"] as const,
  conversationPageLists: () => ["wally", "conversations", "page"] as const,
  conversationPages: (limit: number) =>
    ["wally", "conversations", "page", limit] as const,
  archivedConversations: () => ["wally", "conversations", "archived"] as const,
  conversation: (id: string) => ["wally", "conversation", id] as const,
  recentActivity: (limit: number) =>
    ["wally", "recent-activity", limit] as const,
};

export const getWallyStatus = () => unwrapCommand(commands.wallyStatus());
export const listWallyConversations = () =>
  unwrapCommand(commands.wallyConversationList());
export const listArchivedWallyConversations = () =>
  unwrapCommand(commands.wallyArchivedConversations());
export const getWallyConversationPage = (offset: number, limit: number) =>
  unwrapCommand(commands.wallyConversationPage(offset, limit));
export const getWallyConversation = (id: string) =>
  unwrapCommand(commands.wallyConversationGet(id));
export const getWallyRecentActivity = (limit = 5) =>
  unwrapCommand(commands.wallyRecentActivity(limit));
export const createWallyConversation = () =>
  unwrapCommand(commands.wallyConversationCreate());
export const deleteWallyConversation = (id: string) =>
  unwrapCommand(commands.wallyConversationDelete(id));
export const archiveWallyConversation = (id: string, archived: boolean) =>
  unwrapCommand(commands.wallyConversationArchive(id, archived));
export const renameWallyConversation = (id: string, title: string) =>
  unwrapCommand(commands.wallyConversationRename(id, title));
export const setWallySettings = (input: WallySettingsInput) =>
  unwrapCommand(commands.wallySettingsSet(input));
export const sendWallyMessage = (
  conversationId: string,
  text: string,
  effort: ChatEffort,
) => unwrapCommand(commands.wallyChatSend(conversationId, text, effort));

export type {
  InvoiceReview,
  WallyPreferences,
} from "@/types/generated/bindings";

export type WallyPreferencesInput = WallyPreferences & {
  reply_style: "concise" | "detailed" | null;
};

export async function extractWallyInvoice(conversationId: string, file: File) {
  const error = validateWallyInvoice(file);
  if (error) throw new Error(error);
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = "";
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  // Do not return the extracted fields to the chat surface.
  const { id } = await unwrapCommand(
    commands.wallyInvoiceExtract(conversationId, file.name, btoa(binary)),
  );
  return id;
}

export const getWallyInvoiceReview = (id: string) =>
  unwrapCommand(commands.wallyInvoiceReview(id));
export const discardWallyInvoice = (id: string) =>
  unwrapCommand(commands.wallyInvoiceDiscard(id));
export const getWallyPreferences = () =>
  unwrapCommand(commands.wallyPreferencesGet());
export const setWallyPreferences = (input: WallyPreferencesInput) =>
  unwrapCommand(commands.wallyPreferencesSet(input));

export const cancelWallyRun = (runId: string) =>
  unwrapCommand(commands.wallyChatCancel(runId));
export const pollWallyRun = (runId: string, cursor: number) =>
  unwrapCommand(commands.wallyChatPoll(runId, cursor));
export const closeWallyRun = (runId: string) =>
  unwrapCommand(commands.wallyChatClose(runId));
export const removeWallyModel = (tier: ModelTier) =>
  unwrapCommand(commands.wallyModelRemove(tier));
export const downloadWallyModel = (tier: ModelTier) =>
  unwrapCommand(commands.wallyModelDownload(tier));
export const cancelWallyDownload = (tier: ModelTier) =>
  unwrapCommand(commands.wallyModelDownloadCancel(tier));
export const acceptWallyTerms = (tier: ModelTier) =>
  unwrapCommand(commands.wallyModelTermsAccept(tier));
export const getWallyRequirement = (tier: ModelTier) =>
  unwrapCommand(commands.wallyModelRequirement(tier));

/** Model download progress, keyed by tier so both rows can stream at once. */
export type ModelProgressMap = Partial<Record<ModelTier, DownloadProgress>>;

/**
 * Subscribe to download lifecycle events for the lifetime of a component.
 *
 * Progress is delivered continuously; installed/error events trigger a status
 * refetch so the catalogue reflects the final truth from the database rather
 * than trusting an event payload.
 */
export async function subscribeToDownloads(options: {
  onProgress: (progress: DownloadProgress) => void;
  onSettled: () => void;
}): Promise<UnlistenFn> {
  const unlisteners = await Promise.all([
    listen<DownloadProgress>(EVENT_MODEL_PROGRESS, ({ payload }) => {
      options.onProgress(payload);
    }),
    listen(EVENT_MODEL_INSTALLED, () => options.onSettled()),
    listen(EVENT_MODEL_ERROR, () => options.onSettled()),
  ]);
  return () => {
    for (const unlisten of unlisteners) unlisten();
  };
}

export type { Requirement };

/** Status changes rarely; refetch on demand rather than polling. */
export function useWallyStatus() {
  return useQuery({
    queryKey: wallyKeys.status(),
    queryFn: getWallyStatus,
    staleTime: 30_000,
  });
}

export function useWallyConversations() {
  return useQuery({
    queryKey: wallyKeys.conversations(),
    queryFn: listWallyConversations,
    staleTime: 10_000,
  });
}

export function useArchivedWallyConversations() {
  return useQuery({
    queryKey: wallyKeys.archivedConversations(),
    queryFn: listArchivedWallyConversations,
    staleTime: 10_000,
  });
}

/** Paged active conversations, oldest pages loaded on demand. */
export function useWallyConversationPages(limit = 20) {
  return useInfiniteQuery({
    queryKey: wallyKeys.conversationPages(limit),
    queryFn: ({ pageParam }) => getWallyConversationPage(pageParam, limit),
    initialPageParam: 0,
    getNextPageParam: (page) => page?.next_offset ?? undefined,
    staleTime: 10_000,
  });
}

export function useWallyConversation(id: string | null) {
  return useQuery({
    queryKey: wallyKeys.conversation(id ?? "none"),
    queryFn: () => getWallyConversation(id as string),
    enabled: id !== null,
    staleTime: 0,
  });
}

/** Recent agent actions for the System health timeline. */
export function useWallyRecentActivity(limit = 5, enabled = true) {
  return useQuery({
    queryKey: wallyKeys.recentActivity(limit),
    queryFn: () => getWallyRecentActivity(limit),
    enabled,
    staleTime: 15_000,
  });
}

export function useCreateWallyConversation() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: createWallyConversation,
    onSuccess: (conversation) => {
      client.setQueryData(
        wallyKeys.conversation(conversation.id),
        conversation,
      );
      void client.invalidateQueries({ queryKey: wallyKeys.conversations() });
    },
  });
}

export function useDeleteWallyConversation() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: deleteWallyConversation,
    onSuccess: (_result, id) => {
      void client.invalidateQueries({ queryKey: wallyKeys.conversations() });
      void client.invalidateQueries({
        queryKey: wallyKeys.archivedConversations(),
      });
      client.removeQueries({ queryKey: wallyKeys.conversation(id) });
    },
  });
}

/** Archive or restore a conversation. */
export function useArchiveWallyConversation() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, archived }: { id: string; archived: boolean }) =>
      archiveWallyConversation(id, archived),
    onSuccess: (_result, { id }) => {
      void client.invalidateQueries({ queryKey: wallyKeys.conversations() });
      void client.invalidateQueries({
        queryKey: wallyKeys.archivedConversations(),
      });
      void client.invalidateQueries({ queryKey: wallyKeys.conversation(id) });
    },
  });
}

export function useRenameWallyConversation() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, title }: { id: string; title: string }) =>
      renameWallyConversation(id, title),
    onSuccess: (_result, { id, title }) => {
      const name = title.trim();
      const renameItem = (item: WallyConversationSummary) =>
        item.id === id ? { ...item, title: name } : item;
      client.setQueryData<WallyConversation_Serialize>(
        wallyKeys.conversation(id),
        (detail) => (detail ? { ...detail, title: name } : detail),
      );
      client.setQueryData<WallyConversationSummary[]>(
        wallyKeys.conversations(),
        (items) => items?.map(renameItem),
      );
      client.setQueryData<WallyConversationSummary[]>(
        wallyKeys.archivedConversations(),
        (items) => items?.map(renameItem),
      );
      client.setQueriesData<InfiniteData<WallyConversationPage_Serialize>>(
        { queryKey: wallyKeys.conversationPageLists() },
        (data) =>
          data
            ? {
                ...data,
                pages: data.pages.map((page) => ({
                  ...page,
                  items: page.items.map(renameItem),
                })),
              }
            : data,
      );
      void client.invalidateQueries({ queryKey: wallyKeys.conversation(id) });
      void client.invalidateQueries({ queryKey: wallyKeys.conversations() });
      void client.invalidateQueries({ queryKey: wallyKeys.recentActivity(5) });
    },
  });
}

export function useSetWallySettings() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: setWallySettings,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: wallyKeys.status() });
    },
  });
}

/**
 * Subscribe to streamed chunks from one run.
 *
 * Chunks belonging to another run are ignored, so a cancelled or superseded
 * turn can never append into the current transcript.
 */
export async function subscribeToRun(options: {
  runId: string;
  onChunk: (event: ChatEvent) => void;
  onDone: (event: ChatEvent) => void;
  onError: (failure: ChatFailure) => void;
}): Promise<UnlistenFn> {
  const { runId, onChunk, onDone, onError } = options;
  const unlisteners = await Promise.all([
    listen<ChatEvent>(EVENT_CHUNK, ({ payload }) => {
      if (payload.run_id === runId) onChunk(payload);
    }),
    listen<ChatEvent>(EVENT_DONE, ({ payload }) => {
      if (payload.run_id === runId) onDone(payload);
    }),
    listen<ChatFailure>(EVENT_ERROR, ({ payload }) => {
      if (payload.run_id === runId) onError(payload);
    }),
  ]);
  return () => {
    for (const unlisten of unlisteners) unlisten();
  };
}

/** Shared shape for the panel's in-flight turn. */
export type WallyRun = {
  runId: string;
  conversationId: string;
  userMessage: ChatStart["user_message"];
};

// ---------------------------------------------------------------------------
// Agent modes, policy, approvals, runs and activity (AGENT-MEGA)
// ---------------------------------------------------------------------------

export const wallyAgentKeys = {
  mode: (conversationId: string | null) =>
    ["wally", "mode", conversationId ?? "none"] as const,
  policy: () => ["wally", "policy"] as const,
  actions: () => ["wally", "actions"] as const,
  pins: () => ["wally", "pins"] as const,
  approvals: (conversationId?: string | null, state?: string | null) =>
    ["wally", "approvals", conversationId ?? "all", state ?? "all"] as const,
  runs: (conversationId?: string | null) =>
    ["wally", "runs", conversationId ?? "all"] as const,
  activity: (limit: number) => ["wally", "activity", limit] as const,
};

export const getConversationMode = (conversationId: string) =>
  unwrapCommand(commands.wallyConversationModeGet(conversationId));
export const setConversationMode = (conversationId: string, mode: string) =>
  unwrapCommand(
    commands.wallyConversationModeSet(conversationId, mode, "user"),
  );
export const getAgentPolicy = () => unwrapCommand(commands.agentPolicyGet());
export const setAgentPolicy = (input: SetAgentPolicyInput) =>
  unwrapCommand(commands.agentPolicySet(input, "user"));
export const listAgentActions = () => unwrapCommand(commands.agentActionList());
export const listAgentPins = () => unwrapCommand(commands.agentPinList());
export const setAgentPin = (input: SetAgentActionPinInput) =>
  unwrapCommand(commands.agentPinSet(input, "user"));
export const listAgentApprovals = (
  state?: string | null,
  conversationId?: string | null,
) =>
  unwrapCommand(
    commands.agentApprovalList(state ?? null, conversationId ?? null),
  );
export const approveAgentApproval = (id: string) =>
  unwrapCommand(commands.agentApprovalApprove(id, "user"));
export const rejectAgentApproval = (id: string) =>
  unwrapCommand(commands.agentApprovalReject(id, "user"));
export const listAgentRuns = (conversationId?: string | null) =>
  unwrapCommand(commands.agentRunList(conversationId ?? null));
export const getAgentRun = (id: string) =>
  unwrapCommand(commands.agentRunGet(id));
export const createAgentRun = (input: {
  conversation_id: string;
  goal: string;
  steps: { action_key: string; title: string; input_json: string }[];
}) => unwrapCommand(commands.agentRunCreate(input));
export const nextAgentRunStep = (id: string) =>
  unwrapCommand(commands.agentRunNext(id, null));
export const cancelAgentRun = (id: string) =>
  unwrapCommand(commands.agentRunCancel(id, "user"));
export const resumeAgentRun = (id: string) =>
  unwrapCommand(commands.agentRunResume(id));
export const listAgentActivity = (limit = 50) =>
  unwrapCommand(commands.agentActivityList(limit));

export function useConversationMode(conversationId: string | null) {
  return useQuery({
    queryKey: wallyAgentKeys.mode(conversationId),
    queryFn: () => getConversationMode(conversationId as string),
    enabled: conversationId !== null,
    staleTime: 5_000,
  });
}

export function useSetConversationMode() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({
      conversationId,
      mode,
    }: {
      conversationId: string;
      mode: string;
    }) => setConversationMode(conversationId, mode),
    onSuccess: (_result, { conversationId }) => {
      void client.invalidateQueries({
        queryKey: wallyAgentKeys.mode(conversationId),
      });
      void client.invalidateQueries({ queryKey: wallyAgentKeys.policy() });
    },
  });
}

export function useAgentPolicy() {
  return useQuery({
    queryKey: wallyAgentKeys.policy(),
    queryFn: getAgentPolicy,
    staleTime: 10_000,
  });
}

export function useSetAgentPolicy() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: setAgentPolicy,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: wallyAgentKeys.policy() });
    },
  });
}

export function useAgentActions() {
  return useQuery({
    queryKey: wallyAgentKeys.actions(),
    queryFn: listAgentActions,
    staleTime: 60_000,
  });
}

export function useAgentPins() {
  return useQuery({
    queryKey: wallyAgentKeys.pins(),
    queryFn: listAgentPins,
    staleTime: 10_000,
  });
}

export function useSetAgentPin() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: setAgentPin,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: wallyAgentKeys.pins() });
      void client.invalidateQueries({ queryKey: wallyAgentKeys.policy() });
    },
  });
}

export function useAgentApprovals(
  conversationId?: string | null,
  state?: string | null,
) {
  return useQuery({
    queryKey: wallyAgentKeys.approvals(conversationId, state),
    queryFn: () => listAgentApprovals(state, conversationId),
    staleTime: 0,
  });
}

export function useApproveAgentApproval() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: approveAgentApproval,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ["wally", "approvals"] });
      void client.invalidateQueries({ queryKey: ["wally", "runs"] });
      void client.invalidateQueries({ queryKey: ["wally", "conversation"] });
      void client.invalidateQueries({ queryKey: ["wally", "activity"] });
    },
  });
}

export function useRejectAgentApproval() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: rejectAgentApproval,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ["wally", "approvals"] });
      void client.invalidateQueries({ queryKey: ["wally", "conversation"] });
    },
  });
}

export function useAgentRuns(conversationId?: string | null) {
  return useQuery({
    queryKey: wallyAgentKeys.runs(conversationId),
    queryFn: () => listAgentRuns(conversationId),
    staleTime: 5_000,
  });
}

export function useAgentActivity(limit = 50) {
  return useQuery({
    queryKey: wallyAgentKeys.activity(limit),
    queryFn: () => listAgentActivity(limit),
    staleTime: 10_000,
  });
}
