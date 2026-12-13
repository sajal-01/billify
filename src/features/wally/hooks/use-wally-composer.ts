// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback, useEffect, useReducer, useRef } from "react";
import type {
  ChatChunk,
  ChatFailure,
  ChatStart,
  Part,
} from "@/types/generated/bindings";
import {
  closeWallyRun,
  pollWallyRun,
  sendWallyMessage,
} from "../api/wally-api";

/** Poll cadence while a reply is streaming. */
const POLL_MS = 120;

/** In-flight assistant turn, shaped like a persisted message. */
export type DraftTurn = {
  parts: Part[];
  status: "streaming" | "done" | "error";
  error: ChatFailure | null;
};

type Action =
  | { type: "start"; userText: string }
  | { type: "run"; runId: string }
  | { type: "chunk"; chunk: ChatChunk }
  | { type: "done" }
  | { type: "error"; failure: ChatFailure }
  | { type: "reset" };

export type ComposerState = {
  draft: DraftTurn | null;
  pendingUserText: string | null;
  /** Active run id, for a user-initiated stop. */
  runId: string | null;
};

const INITIAL: ComposerState = {
  draft: null,
  pendingUserText: null,
  runId: null,
};

function appendToParts(parts: Part[], chunk: ChatChunk): Part[] {
  switch (chunk.type) {
    case "text":
    case "reasoning": {
      const kind = chunk.type;
      const last = parts[parts.length - 1];
      // Coalesce consecutive deltas of the same kind so the DOM stays small.
      if (last && last.type === kind) {
        return [
          ...parts.slice(0, -1),
          { type: kind, text: last.text + chunk.delta },
        ];
      }
      return [...parts, { type: kind, text: chunk.delta }];
    }
    case "activity":
      return [...parts, chunk.part];
    case "tool_call":
      // Tool calls are surfaced through the activity trace produced server-side;
      // the raw proposal is not a transcript part.
      return parts;
    case "done":
      return parts;
  }
}

function reducer(state: ComposerState, action: Action): ComposerState {
  switch (action.type) {
    case "start":
      return {
        draft: { parts: [], status: "streaming", error: null },
        pendingUserText: action.userText,
        runId: null,
      };
    case "run":
      return { ...state, runId: action.runId };
    case "chunk": {
      if (!state.draft) return state;
      return {
        ...state,
        draft: {
          ...state.draft,
          parts: appendToParts(state.draft.parts, action.chunk),
        },
      };
    }
    case "done":
      if (!state.draft) return state;
      return {
        draft: { ...state.draft, status: "done" },
        pendingUserText: null,
        runId: null,
      };
    case "error":
      return {
        draft: { parts: state.draft?.parts ?? [], status: "error", error: action.failure },
        pendingUserText: null,
        runId: null,
      };
    case "reset":
      return INITIAL;
  }
}

/**
 * Owns one streaming turn.
 *
 * Delivery is poll-only. Tauri events used to run alongside the poller, which
 * appended every delta twice; one delivery path is both simpler and correct.
 * Polling also guarantees the reply arrives without the event capability.
 */
export function useWallyComposer(options: {
  conversationId: string | null;
  onFinished: () => void;
}) {
  const { conversationId, onFinished } = options;
  const [state, dispatch] = useReducer(reducer, INITIAL);
  const pollRef = useRef<number | null>(null);
  const cursorRef = useRef(0);
  const finishedRef = useRef(false);

  const stop = useCallback(() => {
    if (pollRef.current !== null) {
      window.clearTimeout(pollRef.current);
      pollRef.current = null;
    }
  }, []);

  useEffect(() => stop, [stop]);

  const finish = useCallback(
    (runId: string, failure?: ChatFailure) => {
      if (finishedRef.current) return;
      finishedRef.current = true;
      stop();
      if (failure) dispatch({ type: "error", failure });
      else dispatch({ type: "done" });
      void closeWallyRun(runId).catch(() => undefined);
      onFinished();
    },
    [onFinished, stop],
  );

  /** Read everything the run has produced so far. Returns true when done. */
  const drainOnce = useCallback(
    async (runId: string): Promise<boolean> => {
      const poll = await pollWallyRun(runId, cursorRef.current);
      for (const chunk of poll.chunks) {
        dispatch({ type: "chunk", chunk });
      }
      cursorRef.current = poll.next_cursor;
      if (poll.failure) {
        finish(runId, poll.failure);
        return true;
      }
      if (poll.finished) {
        finish(runId);
        return true;
      }
      return false;
    },
    [finish],
  );

  const startPolling = useCallback(
    (runId: string) => {
      cursorRef.current = 0;
      finishedRef.current = false;
      // Chain the next read only after the previous one settles. A fixed
      // interval can overlap a slow poll and dispatch the same cursor twice.
      const tick = () => {
        void drainOnce(runId)
          .then((done) => {
            if (done || finishedRef.current) return;
            pollRef.current = window.setTimeout(tick, POLL_MS);
          })
          .catch((error: unknown) => {
            finish(runId, {
              run_id: runId,
              conversation_id: conversationId ?? "",
              code: "INTERNAL",
              message:
                error instanceof Error
                  ? error.message
                  : "Wally stopped responding.",
              hint: null,
            });
          });
      };
      tick();
    },
    [conversationId, drainOnce, finish],
  );

  /**
   * Send into an explicit conversation.
   *
   * Used when the panel has just created a thread and cannot wait a render for
   * the derived id to propagate.
   */
  const sendTo = useCallback(
    async (conversation: string, text: string) => {
      const trimmed = text.trim();
      if (!trimmed) return;

      stop();
      dispatch({ type: "start", userText: trimmed });

      let start: ChatStart;
      try {
        start = await sendWallyMessage(conversation, trimmed);
      } catch (error) {
        dispatch({
          type: "error",
          failure: {
            run_id: "",
            conversation_id: conversation,
            code: "INTERNAL",
            message:
              error instanceof Error
                ? error.message
                : "Wally could not start the reply.",
            hint: null,
          },
        });
        return;
      }

      dispatch({ type: "run", runId: start.run_id });
      startPolling(start.run_id);
    },
    [startPolling, stop],
  );

  const send = useCallback(
    async (text: string) => {
      if (conversationId) await sendTo(conversationId, text);
    },
    [conversationId, sendTo],
  );

  const reset = useCallback(() => dispatch({ type: "reset" }), []);

  return { state, send, sendTo, reset };
}
