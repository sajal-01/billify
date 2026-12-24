// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useVoiceInput } from "./use-voice-input";

const result = (transcript: string, isFinal = false) =>
  Object.assign([{ transcript }], { isFinal });

class LocalRecognition {
  static instance: LocalRecognition;
  static available = vi.fn<() => Promise<string>>();
  static install = vi.fn<() => Promise<boolean>>();
  private local = false;
  set processLocally(value: boolean) {
    this.local = value;
  }
  get processLocally() {
    return this.local;
  }
  lang = "";
  continuous = false;
  interimResults = false;
  onstart: (() => void) | null = null;
  onend: (() => void) | null = null;
  onerror: ((event: { error: string }) => void) | null = null;
  onresult:
    | ((event: {
        results: ReturnType<typeof result>[];
        resultIndex: number;
      }) => void)
    | null = null;
  start = vi.fn<(track: unknown) => void>(() => this.onstart?.());
  stop = vi.fn();
  abort = vi.fn();
  constructor() {
    LocalRecognition.instance = this;
  }
}

const track = { readyState: "live", onended: null, stop: vi.fn() };
const stream = { getTracks: () => [track], getAudioTracks: () => [track] };
const close = vi.fn(async () => {});
const meter = { fftSize: 2048 };
const connect = vi.fn();
const getUserMedia = vi.fn<() => Promise<typeof stream>>();
const originalMediaDevices = Object.getOwnPropertyDescriptor(
  navigator,
  "mediaDevices",
);

beforeEach(() => {
  LocalRecognition.available.mockResolvedValue("available");
  getUserMedia.mockReset().mockResolvedValue(stream);
  vi.stubGlobal("SpeechRecognition", LocalRecognition);
  vi.stubGlobal("webkitSpeechRecognition", undefined);
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: { getUserMedia },
  });
  vi.stubGlobal(
    "AudioContext",
    class {
      state = "running";
      createAnalyser = () => meter;
      createMediaStreamSource = () => ({ connect });
      close = close;
    },
  );
});

afterEach(() => {
  cleanup();
  if (originalMediaDevices)
    Object.defineProperty(navigator, "mediaDevices", originalMediaDevices);
  else Reflect.deleteProperty(navigator, "mediaDevices");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("useVoiceInput", () => {
  it("never starts a cloud-only recognizer or opens the mic for it", async () => {
    const construct = vi.fn();
    vi.stubGlobal(
      "SpeechRecognition",
      class {
        constructor() {
          construct();
        }
      },
    );
    const { result } = renderHook(() => useVoiceInput({ locale: "en" }));
    await act(() => result.current.start());
    expect(result.current.supported).toBe(false);
    expect(result.current.status).toBe("unsupported");
    expect(construct).not.toHaveBeenCalled();
    expect(getUserMedia).not.toHaveBeenCalled();
  });

  it("uses a local pack, the checked mic track and mutable session snapshots through stop", async () => {
    vi.useFakeTimers();
    const onTranscript = vi.fn();
    const { result: hook } = renderHook(() =>
      useVoiceInput({ locale: "hi-IN", onTranscript }),
    );
    await act(() => hook.current.start());
    const engine = LocalRecognition.instance;
    expect(engine.processLocally).toBe(true);
    expect(engine.lang).toBe("hi-IN");
    expect(engine.continuous && engine.interimResults).toBe(true);
    expect(LocalRecognition.available).toHaveBeenCalledWith({
      langs: ["hi-IN"],
      processLocally: true,
      quality: "dictation",
    });
    expect(getUserMedia).toHaveBeenCalledWith({ audio: true });
    expect(engine.start).toHaveBeenCalledWith(track);
    expect(connect).toHaveBeenCalledWith(meter);
    expect(hook.current.analyser).toBe(meter);
    expect(hook.current.status).toBe("listening");
    expect(hook.current.elapsedSeconds).toBe(0);
    act(() => vi.advanceTimersByTime(2200));
    expect(hook.current.elapsedSeconds).toBe(2);

    const first = result("create an invoice", true);
    act(() =>
      engine.onresult?.({
        results: [first, result("for Sam")],
        resultIndex: 0,
      }),
    );
    expect(hook.current.transcript).toBe("create an invoice for Sam");
    act(() =>
      engine.onresult?.({
        results: [first, result("for Sara")],
        resultIndex: 1,
      }),
    );
    expect(hook.current.transcript).toBe("create an invoice for Sara");
    act(() => engine.onresult?.({ results: [first], resultIndex: 1 }));
    expect(hook.current.transcript).toBe("create an invoice");
    expect(onTranscript.mock.calls).toEqual([["create an invoice"]]);

    act(() => hook.current.stop());
    expect(hook.current.status).toBe("stopping");
    expect(engine.stop).toHaveBeenCalledOnce();
    act(() => {
      engine.onresult?.({
        results: [first, result("for Sarah", true)],
        resultIndex: 1,
      });
      engine.onend?.();
    });
    expect(hook.current).toMatchObject({
      status: "idle",
      transcript: "create an invoice for Sarah",
      elapsedSeconds: 2,
      analyser: null,
    });
    expect(onTranscript.mock.calls).toEqual([
      ["create an invoice"],
      ["for Sarah"],
    ]);
    expect(track.stop).toHaveBeenCalledOnce();
    expect(close).toHaveBeenCalledOnce();
    act(() => hook.current.clear());
    expect(hook.current).toMatchObject({ transcript: "", elapsedSeconds: 0 });
  });

  it("explains permission denial without starting recognition", async () => {
    getUserMedia.mockRejectedValue(
      new DOMException("blocked", "NotAllowedError"),
    );
    const { result } = renderHook(() => useVoiceInput({ locale: "en" }));
    await act(() => result.current.start());
    expect(result.current.status).toBe("denied");
    expect(result.current.issue?.code).toBe("mic-denied");
    expect(result.current.issue?.message).toMatch(/device’s privacy settings/);
    expect(LocalRecognition.instance.start).not.toHaveBeenCalled();
  });

  it("offers an explicit pack download and never starts the mic during installation", async () => {
    LocalRecognition.available.mockResolvedValueOnce("downloadable");
    LocalRecognition.install.mockResolvedValueOnce(true);
    const { result } = renderHook(() => useVoiceInput({ locale: "en" }));
    await act(() => result.current.start());
    expect(result.current.issue?.code).toBe("pack-needed");
    expect(LocalRecognition.install).not.toHaveBeenCalled();
    await act(async () =>
      expect(await result.current.installLanguagePack()).toBe(true),
    );
    expect(LocalRecognition.install).toHaveBeenCalledWith({
      langs: ["en-IN"],
      processLocally: true,
      quality: "dictation",
    });
    expect(result.current.status).toBe("idle");
    expect(getUserMedia).not.toHaveBeenCalled();
  });

  it.each(["stop", "unmount"] as const)(
    "releases a stream that arrives after %s",
    async (action) => {
      let resolveStream!: (value: typeof stream) => void;
      getUserMedia.mockReturnValue(
        new Promise((resolve) => {
          resolveStream = resolve;
        }),
      );
      const { result, unmount } = renderHook(() =>
        useVoiceInput({ locale: "en" }),
      );
      let startup!: Promise<void>;
      await act(async () => {
        startup = result.current.start();
      });
      expect(getUserMedia).toHaveBeenCalledOnce();
      if (action === "stop") act(() => result.current.stop());
      else unmount();
      await act(async () => {
        resolveStream(stream);
        await startup;
      });
      expect(track.stop).toHaveBeenCalledOnce();
      expect(LocalRecognition.instance.start).not.toHaveBeenCalled();
    },
  );

  it("releases the microphone even if recognition never finishes stopping", async () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useVoiceInput({ locale: "en" }));
    await act(() => result.current.start());
    act(() => result.current.stop());
    act(() => vi.advanceTimersByTime(1500));
    expect(result.current.status).toBe("idle");
    expect(LocalRecognition.instance.abort).toHaveBeenCalledOnce();
    expect(track.stop).toHaveBeenCalledOnce();
  });
});
