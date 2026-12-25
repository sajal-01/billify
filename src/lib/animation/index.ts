// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useSyncExternalStore, type RefObject } from "react";
import { gsap } from "gsap";
import { useGSAP } from "@gsap/react";

gsap.registerPlugin(useGSAP);
const reducedQuery = "(prefers-reduced-motion: reduce)";
function subscribe(callback: () => void) {
  const media = window.matchMedia(reducedQuery);
  media.addEventListener("change", callback);
  return () => media.removeEventListener("change", callback);
}
export function usePrefersReducedMotion() {
  return useSyncExternalStore(
    subscribe,
    () => window.matchMedia(reducedQuery).matches,
    () => true,
  );
}

export const presets = {
  pageEnter: { opacity: 0, y: 8, duration: 0.2 },
  listStagger: {
    opacity: 0,
    y: 4,
    duration: 0.18,
    stagger: { each: 0.025, amount: 0.1 },
  },
  drawerSlide: { opacity: 0, x: 16, duration: 0.25 },
  // Reveal static text; never tween a money value or replace textContent.
  countUp: { opacity: 0, y: 4, duration: 0.2 },
} as const;

/** Opt-in display surfaces only. Selector resolution and teardown stay in scope. */
export function useReveal(
  scope: RefObject<HTMLElement | null>,
  preset: keyof typeof presets,
  selector: string,
  enabled = true,
) {
  useGSAP(
    () => {
      const element = scope.current;
      if (!enabled || !element) return;
      const media = gsap.matchMedia(element);
      media.add(
        {
          reduce: reducedQuery,
          motion: "(prefers-reduced-motion: no-preference)",
        },
        (context) => {
          if (context.conditions?.reduce) return;
          const targets = element.querySelectorAll(selector);
          if (targets.length) {
            gsap.from(targets, { ...presets[preset], ease: "power1.out" });
          }
        },
      );
      return () => media.revert();
    },
    { dependencies: [scope, preset, selector, enabled], revertOnUpdate: true },
  );
}
