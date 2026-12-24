// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { readFileSync } from "node:fs";
import { render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { StartupReady } from "./StartupReady";

const html = readFileSync("index.html", "utf8");
const runController = new Function(
  readFileSync("public/startup-splash.js", "utf8"),
);

function mountSplash(reducedMotion = false) {
  vi.useFakeTimers();
  const motion = Object.assign(new EventTarget(), { matches: reducedMotion });
  vi.spyOn(window, "matchMedia").mockReturnValue(motion as MediaQueryList);
  const host = document.createElement("div");
  host.append(
    ...new DOMParser().parseFromString(html, "text/html").body.children,
  );
  document.body.append(host);
  const splash = document.getElementById("startup-splash")!;
  const root = document.getElementById("root")!;
  const spinner = splash.querySelector<HTMLElement>(".startup-splash-spinner")!;
  const endAnimation = (target: Element, animationName: string) => {
    target.dispatchEvent(
      Object.assign(new Event("animationend", { bubbles: true }), {
        animationName,
      }),
    );
  };
  return { splash, root, spinner, motion, endAnimation };
}

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("waits for the logo when the first screen was ready before the controller loaded", async () => {
  const { splash, root, spinner, endAnimation } = mountSplash();
  render(<StartupReady />);
  runController();
  expect(spinner.hidden).toBe(true);
  expect(splash.hasAttribute("data-dismiss")).toBe(false);

  vi.advanceTimersByTime(5000);
  await Promise.resolve();
  expect(spinner.hidden).toBe(true);
  expect(splash.hasAttribute("data-dismiss")).toBe(true);
  endAnimation(splash, "gintee-splash-dismiss");
  expect(splash.isConnected).toBe(false);
  expect(root.hasAttribute("inert")).toBe(false);
});

it("shows the 12 ticks only while waiting for a slow startup", async () => {
  const { splash, spinner, endAnimation } = mountSplash();
  runController();
  expect(spinner.hidden).toBe(true);
  vi.advanceTimersByTime(5000);
  await Promise.resolve();
  expect(spinner.hidden).toBe(false);
  expect(spinner.querySelectorAll(".ld-ticks i")).toHaveLength(12);

  render(<StartupReady />);
  await Promise.resolve();
  expect(spinner.hidden).toBe(true);
  expect(splash.hasAttribute("data-dismiss")).toBe(true);
  endAnimation(splash, "gintee-splash-dismiss");
});

it("skips choreography and dismisses immediately on a fast reduced-motion startup", async () => {
  const { splash, root } = mountSplash(true);
  runController();
  expect(splash.hasAttribute("data-animate")).toBe(false);
  render(<StartupReady />);
  await Promise.resolve();
  expect(splash.isConnected).toBe(false);
  expect(root.hasAttribute("inert")).toBe(false);
});

it("waits five seconds before showing the reduced-motion loading indicator", async () => {
  const { splash, spinner } = mountSplash(true);
  runController();
  vi.advanceTimersByTime(4999);
  expect(spinner.hidden).toBe(true);
  vi.advanceTimersByTime(1);
  expect(spinner.hidden).toBe(false);
  render(<StartupReady />);
  await Promise.resolve();
  expect(splash.isConnected).toBe(false);
});

it("stops an in-progress handoff if reduced motion is enabled", async () => {
  const { splash, motion } = mountSplash();
  render(<StartupReady />);
  runController();
  vi.advanceTimersByTime(5000);
  await Promise.resolve();
  expect(splash.hasAttribute("data-dismiss")).toBe(true);
  motion.matches = true;
  motion.dispatchEvent(new Event("change"));
  expect(splash.isConnected).toBe(false);
});
