// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { WallyVoiceAlert, WallyVoiceControl } from "./WallyVoiceControl";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("shows elapsed time and stops without submitting the form", () => {
  const onStop = vi.fn();
  const onSubmit = vi.fn((event) => event.preventDefault());
  const { rerender } = render(
    <form onSubmit={onSubmit}>
      <WallyVoiceControl
        status="listening"
        elapsedSeconds={0}
        analyser={null}
        onStop={onStop}
      />
    </form>,
  );
  expect(screen.getByRole("timer")).toHaveTextContent("00:00");
  fireEvent.click(screen.getByRole("button", { name: "Stop dictation" }));
  expect(onStop).toHaveBeenCalledOnce();
  expect(onSubmit).not.toHaveBeenCalled();
  rerender(
    <WallyVoiceControl
      status="stopping"
      elapsedSeconds={65}
      analyser={null}
      onStop={onStop}
    />,
  );
  expect(screen.getByRole("timer")).toHaveTextContent("01:05");
  expect(screen.getByRole("button", { name: "Stop dictation" })).toBeDisabled();
});

it("inserts live mic levels on the right and shifts them left", () => {
  vi.useFakeTimers();
  vi.stubGlobal("matchMedia", () => ({ matches: false }));
  const readMic = vi.fn((samples: Uint8Array) => samples.fill(192));
  const analyser = {
    fftSize: 512,
    getByteTimeDomainData: readMic,
  } as unknown as AnalyserNode;
  const { container, unmount } = render(
    <WallyVoiceControl
      status="listening"
      elapsedSeconds={0}
      analyser={analyser}
      onStop={() => {}}
    />,
  );
  const bars = container.querySelectorAll("svg > g > line");
  const adjacent = bars[bars.length - 2];
  const newest = bars[bars.length - 1];
  act(() => vi.advanceTimersByTime(50));
  expect(adjacent.getAttribute("y1")).toBe("9");
  const peak = newest.getAttribute("y1");
  expect(Number(peak)).toBeLessThan(9);
  act(() => vi.advanceTimersByTime(50));
  expect(adjacent.getAttribute("y1")).toBe(peak);
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

it("offers a download only on a language-pack alert", () => {
  const onInstall = vi.fn();
  render(
    <WallyVoiceAlert
      issue={{ code: "pack-needed", message: "A local speech pack is needed." }}
      onInstall={onInstall}
    />,
  );
  expect(screen.getByRole("alert")).toHaveTextContent(
    "A local speech pack is needed.",
  );
  fireEvent.click(screen.getByRole("button", { name: "Download speech pack" }));
  expect(onInstall).toHaveBeenCalledOnce();
});
