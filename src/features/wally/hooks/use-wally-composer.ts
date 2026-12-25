// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { createContext, useContext, useSyncExternalStore } from "react";
import type { ChatClient, ConnectConnectionAdapter } from "@tanstack/ai-react";
import type { ChatEffort, ChatFailure, Part } from "@/types/generated/bindings";
import {
  cancelWallyRun,
  closeWallyRun,
  pollWallyRun,
  sendWallyMessage,
} from "../api/wally-api";

const POLL_MS = 120;

export type ComposerState = {
  draft: {
    parts: Part[];
    status: "streaming" | "done" | "error";
    error: ChatFailure | null;
  } | null;
  pendingUserText: string | null;
  userMessageId: string | null;
  runId: string | null;
};

const IDLE: ComposerState = {
  draft: null,
  pendingUserText: null,
  userMessageId: null,
  runId: null,
};

/** Session-owned; neither a route change nor closing the quick view owns a run. */
export function createWallySession(
  onFinished: (conversationId: string) => void,
  onStarted?: (conversationId: string) => void,
) {
  const turns = new Map<string, ComposerState>();
  const runs = new Map<string, { client?: ChatClient; cancelled?: boolean }>();
  const listeners = new Set<() => void>();
  const publish = (id: string, state: ComposerState) => {
    turns.set(id, state);
    for (const listener of listeners) listener();
  };

  async function sendTo(id: string, input: string, effort: ChatEffort) {
    const text = input.trim();
    if (!text || runs.has(id)) return;
    const run: { client?: ChatClient; cancelled?: boolean } = {};
    runs.set(id, run);
    let state: ComposerState = {
      ...IDLE,
      pendingUserText: text,
      draft: { parts: [], status: "streaming", error: null },
    };
    const outcome: { failure: ChatFailure | null } = { failure: null };
    let answer: Part[] = [];
    let activity: Part[] = [];
    const update = (patch: Partial<ComposerState>) => {
      if (runs.get(id) !== run) return;
      state = { ...state, ...patch };
      publish(id, state);
    };
    const updateParts = () => {
      if (state.draft)
        update({ draft: { ...state.draft, parts: [...answer, ...activity] } });
    };
    let error: Error | undefined;
    publish(id, state);
    try {
      const { ChatClient, EventType } = await import("../lib/chat-sdk");
      if (runs.get(id) !== run || run.cancelled) return;
      const connection: ConnectConnectionAdapter = {
        async *connect(_messages, _data, signal, run) {
          const start = await sendWallyMessage(id, text, effort);
          const nativeId = start.run_id;
          update({ runId: nativeId, userMessageId: start.user_message.id });
          let finished = false;
          let cursor = 0;
          let textStarted = false;
          const messageId = `${nativeId}:assistant`;
          try {
            if (signal?.aborted) return;
            onStarted?.(id);
            yield {
              type: EventType.RUN_STARTED,
              threadId: run.threadId,
              runId: run.runId,
            };
            while (!signal?.aborted) {
              const poll = await pollWallyRun(nativeId, cursor);
              if (signal?.aborted) return;
              cursor = poll.next_cursor;
              let delta = "";
              const nextActivity: Part[] = [];
              for (const chunk of poll.chunks) {
                if (chunk.type === "text") delta += chunk.delta;
                if (
                  chunk.type === "activity" &&
                  chunk.part.type !== "reasoning"
                ) {
                  nextActivity.push(chunk.part);
                }
              }
              if (nextActivity.length) {
                activity = [...activity, ...nextActivity];
                updateParts();
              }
              if (delta) {
                if (!textStarted) {
                  textStarted = true;
                  yield {
                    type: EventType.TEXT_MESSAGE_START,
                    messageId,
                    role: "assistant",
                  };
                }
                yield {
                  type: EventType.TEXT_MESSAGE_CONTENT,
                  messageId,
                  delta,
                };
              }
              if (poll.finished || poll.failure) {
                finished = true;
                outcome.failure = poll.failure;
                if (textStarted)
                  yield { type: EventType.TEXT_MESSAGE_END, messageId };
                if (poll.failure && poll.failure.code !== "AI_CANCELLED") {
                  yield {
                    type: EventType.RUN_ERROR,
                    message: poll.failure.message,
                    runId: run.runId,
                  };
                } else {
                  yield {
                    type: EventType.RUN_FINISHED,
                    threadId: run.threadId,
                    runId: run.runId,
                  };
                }
                return;
              }
              await new Promise<void>((resolve) =>
                setTimeout(resolve, POLL_MS),
              );
            }
          } finally {
            if (!finished)
              await cancelWallyRun(nativeId).catch(() => undefined);
            await closeWallyRun(nativeId).catch(() => undefined);
          }
        },
      };
      const client = new ChatClient({
        threadId: id,
        connection,
        onMessagesChange(messages) {
          const last = messages[messages.length - 1];
          answer = (last?.role === "assistant" ? last.parts : []).flatMap(
            (part): Part[] =>
              part.type === "text"
                ? [{ type: "text", text: part.content }]
                : [],
          );
          updateParts();
        },
        onError(failure) {
          error = failure;
        },
      });
      run.client = client;
      await client.sendMessage(text);
    } catch (failure) {
      error =
        failure instanceof Error
          ? failure
          : new Error("Wally could not complete the reply.");
    } finally {
      if (runs.get(id) === run) {
        const failure =
          outcome.failure && outcome.failure.code !== "AI_CANCELLED"
            ? outcome.failure
            : error
              ? {
                  run_id: state.runId ?? "",
                  conversation_id: id,
                  code: "INTERNAL" as const,
                  message: error.message,
                  hint: null,
                }
              : null;
        const parts = state.draft?.parts ?? [];
        const draft =
          failure || parts.length
            ? {
                parts,
                status: failure ? ("error" as const) : ("done" as const),
                error: failure,
              }
            : null;
        runs.delete(id);
        publish(id, { ...state, draft, runId: null });
        onFinished(id);
      }
    }
  }

  return {
    snapshot: (id: string | null) => (id ? turns.get(id) : undefined) ?? IDLE,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    sendTo,
    stop(id: string | null) {
      if (!id) return;
      const run = runs.get(id);
      const runId = turns.get(id)?.runId;
      if (runId) void cancelWallyRun(runId).catch(() => undefined);
      else if (run?.client) run.client.stop();
      else if (run) run.cancelled = true;
    },
    dispose() {
      const active = [...runs.values()];
      runs.clear();
      turns.clear();
      for (const run of active) run.client?.stop();
    },
  };
}

export const WallySessionContext = createContext<ReturnType<
  typeof createWallySession
> | null>(null);

export function useWallyComposer({
  conversationId,
}: {
  conversationId: string | null;
}) {
  const session = useContext(WallySessionContext);
  if (!session) throw new Error("Wally requires a session provider");
  const state = useSyncExternalStore(session.subscribe, () =>
    session.snapshot(conversationId),
  );
  return {
    state,
    sendTo: session.sendTo,
    send: (text: string, effort: ChatEffort) =>
      conversationId ? session.sendTo(conversationId, text, effort) : undefined,
    stop: () => session.stop(conversationId),
  };
}
