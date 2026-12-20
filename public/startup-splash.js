// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial
/* global document, window, MutationObserver, performance */

// Kept out of the React bundle so a slow entry chunk cannot delay the spinner.
(() => {
  const splash = document.getElementById("startup-splash");
  const root = document.getElementById("root");
  const spinner = splash.querySelector(".startup-splash-spinner");
  const shine = splash.querySelector(".startup-splash-shine");
  const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  const startedAt = performance.now();
  const duration = 5000;
  let still = motion.matches;
  let timelineDone = false;
  let slowTimer;

  function unmount() {
    observer.disconnect();
    window.clearTimeout(slowTimer);
    motion.removeEventListener("change", onMotionChange);
    splash.remove();
    root.removeAttribute("inert");
  }

  function update() {
    if (splash.hasAttribute("data-ready")) {
      if (still || motion.matches) {
        unmount();
      } else if (timelineDone) {
        spinner.hidden = true;
        splash.setAttribute("data-dismiss", "");
      }
    } else if (timelineDone) {
      spinner.hidden = false;
    }
  }

  function finishTimeline() {
    timelineDone = true;
    splash.setAttribute("data-settled", "");
    update();
  }

  function onMotionChange() {
    if (!motion.matches || still) return;
    still = true;
    splash.setAttribute("data-settled", "");
    if (!timelineDone) {
      // Skip the motion without starting the slow-load spinner early.
      slowTimer = window.setTimeout(
        finishTimeline,
        Math.max(0, duration - (performance.now() - startedAt)),
      );
    }
    update();
  }

  const observer = new MutationObserver(update);
  observer.observe(splash, {
    attributes: true,
    attributeFilter: ["data-ready"],
  });
  motion.addEventListener("change", onMotionChange);
  splash.addEventListener("animationend", (event) => {
    if (
      event.target === shine &&
      event.animationName === "billify-splash-shine"
    ) {
      finishTimeline();
    } else if (
      event.target === splash &&
      event.animationName === "billify-splash-dismiss"
    ) {
      unmount();
    }
  });

  if (still) {
    splash.setAttribute("data-settled", "");
    slowTimer = window.setTimeout(finishTimeline, duration);
  } else {
    splash.setAttribute("data-animate", "");
  }
  update();
})();
