// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useDictationCache } from "./use-dictation-cache";

const ipc = vi.hoisted(() => ({
  wallyDictationSave: vi.fn(),
  wallyDictationDiscard: vi.fn(),
}));
vi.mock("@/types/generated/bindings", () => ({ commands: ipc }));

afterEach(() => {
  vi.clearAllMocks();
  vi.useRealTimers();
});

describe("disposable dictation cache", () => {
  it("saves only the current snapshot and deletes it after an in-flight save", async () => {
    vi.useFakeTimers();
    let complete: () => void = () => undefined;
    ipc.wallyDictationSave.mockImplementationOnce(() => new Promise<void>((resolve) => { complete = resolve; }));
    const { result, rerender } = renderHook(
      ({ text }) => useDictationCache(text, 2, "en-IN"),
      { initialProps: { text: "" } },
    );
    act(() => result.current.begin());
    rerender({ text: "show" });
    rerender({ text: "show stock" });
    await act(async () => vi.advanceTimersByTimeAsync(200));
    expect(ipc.wallyDictationSave).toHaveBeenCalledTimes(1);
    const [snapshot] = ipc.wallyDictationSave.mock.calls[0];
    expect(snapshot).toEqual({
      id: expect.any(String),
      transcript: "show stock",
      duration_seconds: 2,
      language: "en-IN",
    });
    act(() => result.current.discard());
    expect(ipc.wallyDictationDiscard).not.toHaveBeenCalled();
    await act(async () => complete());
    expect(ipc.wallyDictationDiscard).toHaveBeenCalledWith(snapshot.id);
  });
});
