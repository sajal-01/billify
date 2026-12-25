// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { expect, it, vi } from "vitest";
import {
  createWallySession,
  useWallyComposer,
  WallySessionContext,
} from "./use-wally-composer";
import {
  closeWallyRun,
  pollWallyRun,
  sendWallyMessage,
} from "../api/wally-api";
import type { RunPoll_Serialize as RunPoll } from "@/types/generated/bindings";

vi.mock("../api/wally-api", () => ({
  closeWallyRun: vi.fn(async () => undefined),
  cancelWallyRun: vi.fn(async () => true),
  pollWallyRun: vi.fn(),
  sendWallyMessage: vi.fn(async () => ({
    run_id: "native-run",
    conversation_id: "older-chat",
    user_message: {
      id: "saved-user",
      role: "user",
      parts: [],
      engine: "user",
      model: "",
      created_at: "",
    },
  })),
}));

function Transcript({ conversationId }: { conversationId: string }) {
  const { state, send } = useWallyComposer({ conversationId });
  const text = state.draft?.parts
    .map((part) => (part.type === "text" ? part.text : ""))
    .join("");
  return (
    <>
      <button onClick={() => void send("Show stock", "fast")}>Send</button>
      <output>
        {state.draft?.status ?? "idle"}: {text}
      </output>
    </>
  );
}

it("does not start a native run if stopped while the chat client loads", async () => {
  const session = createWallySession(vi.fn());
  const sending = session.sendTo("new-chat", "Show stock", "fast");
  expect(session.snapshot("new-chat").draft?.status).toBe("streaming");
  session.stop("new-chat");
  await sending;
  expect(sendWallyMessage).not.toHaveBeenCalled();
  expect(session.snapshot("new-chat").draft).toBeNull();
});

it("keeps streaming into the same chat when its transcript remounts", async () => {
  const onStarted = vi.fn();
  const onFinished = vi.fn();
  const session = createWallySession(onFinished, onStarted);
  let finish!: (poll: RunPoll) => void;
  const finalPoll = new Promise<RunPoll>((resolve) => {
    finish = resolve;
  });
  vi.mocked(pollWallyRun)
    .mockResolvedValueOnce({
      active: true,
      finished: false,
      next_cursor: 2,
      failure: null,
      chunks: [
        { type: "reasoning", delta: "not an answer" },
        { type: "text", delta: "Stock " },
      ],
    })
    .mockReturnValueOnce(finalPoll);
  const view = (key: string, conversationId: string) => (
    <WallySessionContext.Provider value={session}>
      <Transcript key={key} conversationId={conversationId} />
    </WallySessionContext.Provider>
  );
  const { rerender } = render(view("sidebar", "older-chat"));
  fireEvent.click(screen.getByRole("button", { name: "Send" }));
  await screen.findByText("streaming: Stock");
  expect(onStarted).toHaveBeenCalledExactlyOnceWith("older-chat");
  expect(onFinished).not.toHaveBeenCalled();
  expect(sendWallyMessage).toHaveBeenCalledWith(
    "older-chat",
    "Show stock",
    "fast",
  );
  rerender(view("different-chat", "newer-chat"));
  expect(screen.getByText("idle:")).toBeVisible();
  rerender(view("full-screen", "older-chat"));
  expect(screen.getByText("streaming: Stock")).toBeVisible();
  expect(session.snapshot("older-chat").userMessageId).toBe("saved-user");
  await waitFor(() =>
    expect(pollWallyRun).toHaveBeenCalledWith("native-run", 2),
  );
  await act(async () =>
    finish({
      active: false,
      finished: true,
      next_cursor: 3,
      failure: null,
      chunks: [{ type: "text", delta: "found." }],
    }),
  );
  expect(await screen.findByText("done: Stock found.")).toBeVisible();
  expect(closeWallyRun).toHaveBeenCalledExactlyOnceWith("native-run");
  expect(onFinished).toHaveBeenCalledExactlyOnceWith("older-chat");
  expect(sendWallyMessage).toHaveBeenCalledTimes(1);
});
