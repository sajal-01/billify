// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useRef } from "react";
import { act, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { gsap } from "gsap";
import { presets, usePrefersReducedMotion, useReveal } from ".";

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("keeps all presets within 300ms and only reveals static text", () => {
  for (const preset of Object.values(presets)) {
    expect(preset.duration).toBeLessThanOrEqual(0.3);
    expect(
      Object.keys(preset).every((key) =>
        ["opacity", "x", "y", "duration", "stagger"].includes(key),
      ),
    ).toBe(true);
  }
  expect(
    presets.listStagger.duration + presets.listStagger.stagger.amount,
  ).toBeLessThanOrEqual(0.3);
});

it("tracks reduced-motion preference changes and unsubscribes", () => {
  let matches = false;
  const listeners = new Set<() => void>();
  const remove = vi.fn((callback: () => void) => listeners.delete(callback));
  vi.stubGlobal("matchMedia", () => ({
    matches,
    addEventListener: (_event: string, callback: () => void) =>
      listeners.add(callback),
    removeEventListener: (_event: string, callback: () => void) =>
      remove(callback),
  }));
  function Probe() {
    return <span>{String(usePrefersReducedMotion())}</span>;
  }
  const view = render(<Probe />);
  expect(screen.getByText("false")).toBeInTheDocument();
  act(() => {
    matches = true;
    listeners.forEach((callback) => callback());
  });
  expect(screen.getByText("true")).toBeInTheDocument();
  view.unmount();
  expect(remove).toHaveBeenCalled();
  expect(listeners.size).toBe(0);
});

it("scopes reveals, skips reduced motion, and reverts media on unmount", () => {
  const revert = vi.fn();
  const add = vi.fn();
  const matchMedia = vi.spyOn(gsap, "matchMedia").mockReturnValue({
    add,
    revert,
  } as unknown as ReturnType<typeof gsap.matchMedia>);
  const from = vi.spyOn(gsap, "from");
  function Probe({ ready }: { ready: boolean }) {
    const scope = useRef<HTMLDivElement>(null);
    useReveal(scope, "countUp", ".count", ready);
    return ready ? (
      <>
        <span className="count">Outside</span>
        <div ref={scope}>
          <span className="count">₹12,34,567.50</span>
        </div>
      </>
    ) : null;
  }
  const view = render(<Probe ready={false} />);
  expect(matchMedia).not.toHaveBeenCalled();
  view.rerender(<Probe ready />);
  const amount = screen.getByText("₹12,34,567.50");
  expect(matchMedia).toHaveBeenCalledWith(amount.parentElement);
  expect(add).toHaveBeenCalledOnce();
  const [conditions, callback] = add.mock.calls[0] as [
    Record<string, string>,
    (context: { conditions: { reduce: boolean } }) => void,
  ];
  expect(conditions.reduce).toBe("(prefers-reduced-motion: reduce)");
  callback({ conditions: { reduce: true } });
  expect(from).not.toHaveBeenCalled();
  callback({ conditions: { reduce: false } });
  expect(Array.from(from.mock.calls[0][0] as NodeListOf<Element>)).toEqual([
    amount,
  ]);
  view.unmount();
  expect(revert).toHaveBeenCalled();
});
