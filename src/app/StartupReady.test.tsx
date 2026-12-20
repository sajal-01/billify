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
  const shine = splash.querySelector(".startup-splash-shine")!;
  const spinner = splash.querySelector<HTMLElement>(".startup-splash-spinner")!;
  const endAnimation = (target: Element, animationName: string) => {
    target.dispatchEvent(
      Object.assign(new Event("animationend", { bubbles: true }), {
        animationName,
      }),
    );
  };
  return { splash, root, spinner, motion, shine, endAnimation };
}

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("waits for the shine when the first screen was ready before the controller loaded", () => {
  const { splash, root, spinner, shine, endAnimation } = mountSplash();
  render(<StartupReady />);
  runController();
  expect(spinner.hidden).toBe(true);
  expect(splash.hasAttribute("data-dismiss")).toBe(false);

  endAnimation(shine, "billify-splash-shine");
  expect(spinner.hidden).toBe(true);
  expect(splash.hasAttribute("data-dismiss")).toBe(true);
  endAnimation(splash, "billify-splash-dismiss");
  expect(splash.isConnected).toBe(false);
  expect(root.hasAttribute("inert")).toBe(false);
});

it("shows the 12 ticks only while waiting for a slow startup", async () => {
  const { splash, spinner, shine, endAnimation } = mountSplash();
  runController();
  expect(spinner.hidden).toBe(true);
  endAnimation(shine, "billify-splash-shine");
  expect(spinner.hidden).toBe(false);
  expect(spinner.querySelectorAll(".ld-ticks i")).toHaveLength(12);

  render(<StartupReady />);
  await Promise.resolve();
  expect(spinner.hidden).toBe(true);
  expect(splash.hasAttribute("data-dismiss")).toBe(true);
  endAnimation(splash, "billify-splash-dismiss");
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

it("stops an in-progress handoff if reduced motion is enabled", () => {
  const { splash, motion, shine, endAnimation } = mountSplash();
  render(<StartupReady />);
  runController();
  endAnimation(shine, "billify-splash-shine");
  expect(splash.hasAttribute("data-dismiss")).toBe(true);
  motion.matches = true;
  motion.dispatchEvent(new Event("change"));
  expect(splash.isConnected).toBe(false);
});
