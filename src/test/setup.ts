// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach, vi } from "vitest";

// Vitest has no asset server. Fetch the original TTF bytes via data URLs in PDF tests.
vi.mock(
  "@/assets/fonts/NotoSans-Regular.ttf?url",
  () => import("@/assets/fonts/NotoSans-Regular.ttf?inline"),
);
vi.mock(
  "@/assets/fonts/NotoSans-Bold.ttf?url",
  () => import("@/assets/fonts/NotoSans-Bold.ttf?inline"),
);
vi.mock(
  "@/assets/fonts/NotoSans-Italic.ttf?url",
  () => import("@/assets/fonts/NotoSans-Italic.ttf?inline"),
);
vi.mock(
  "@/assets/fonts/NotoSansDevanagari-Regular.ttf?url",
  () => import("@/assets/fonts/NotoSansDevanagari-Regular.ttf?inline"),
);
vi.mock(
  "@/assets/fonts/NotoSansDevanagari-Bold.ttf?url",
  () => import("@/assets/fonts/NotoSansDevanagari-Bold.ttf?inline"),
);

// Tests can override this without losing the default when restoring globals.
Reflect.set(globalThis, "__BILLIFY_DEV__", false);

// Heavy editor/route trees can take longer than the 1 s Testing Library
// default when the suite runs in parallel. Five seconds stays well inside the
// vitest test timeout and removes load-only flakiness.
configure({ asyncUtilTimeout: 5_000 });

afterEach(cleanup);

if (!window.matchMedia) {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    value: (query: string): MediaQueryList => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    }),
  });
}
if (!globalThis.ResizeObserver) {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}
Element.prototype.scrollIntoView ??= () => {};
// jsdom cannot draw a 2D canvas. Exercise the UI fallback unless a test supplies a renderer.
const getCanvasContext = HTMLCanvasElement.prototype.getContext;
Object.defineProperty(HTMLCanvasElement.prototype, "getContext", {
  configurable: true,
  writable: true,
  value(this: HTMLCanvasElement, contextId: string, ...options: unknown[]) {
    if (contextId === "2d") return null;
    return Reflect.apply(getCanvasContext, this, [contextId, ...options]);
  },
});
