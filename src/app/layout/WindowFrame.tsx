// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState, type PropsWithChildren } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { CopyIcon, MinusIcon, SquareIcon, XIcon } from "lucide-react";

import { AppChromeHeaderContext } from "./AppChromeHeaderContext";

function WindowsTitleBar({
  setSlot,
}: {
  setSlot: (slot: HTMLDivElement | null) => void;
}) {
  const [appWindow] = useState(getCurrentWindow);
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let active = true;
    let frame = 0;
    function refresh() {
      frame = 0;
      void appWindow
        .isMaximized()
        .then((value) => {
          if (active) setMaximized(value);
        })
        .catch((error: unknown) => {
          if (active) console.error("Unable to read the window state", error);
        });
    }
    function onResize() {
      if (!frame) frame = requestAnimationFrame(refresh);
    }
    refresh();
    window.addEventListener("resize", onResize);
    return () => {
      active = false;
      cancelAnimationFrame(frame);
      window.removeEventListener("resize", onResize);
    };
  }, [appWindow]);

  function run(action: Promise<void>) {
    void action.catch((error: unknown) =>
      console.error("Window action failed", error),
    );
  }

  const resizeLabel = maximized ? "Restore window" : "Maximize window";
  const ResizeIcon = maximized ? CopyIcon : SquareIcon;

  return (
    <div className="window-titlebar no-print">
      <div ref={setSlot} className="app-chrome-slot" />
      <div
        className="window-drag-area"
        data-tauri-drag-region
        aria-hidden="true"
      />
      <div
        className="window-controls"
        role="group"
        aria-label="Window controls"
      >
        <button
          type="button"
          aria-label="Minimize window"
          title="Minimize window"
          onClick={() => run(appWindow.minimize())}
        >
          <MinusIcon aria-hidden="true" size={14} />
        </button>
        <button
          type="button"
          aria-label={resizeLabel}
          title={resizeLabel}
          onClick={() => run(appWindow.toggleMaximize())}
        >
          <ResizeIcon aria-hidden="true" size={12} />
        </button>
        <button
          type="button"
          className="window-close"
          aria-label="Close window"
          title="Close window"
          onClick={() => run(appWindow.close())}
        >
          <XIcon aria-hidden="true" size={16} />
        </button>
      </div>
    </div>
  );
}

export function WindowFrame({ children }: PropsWithChildren) {
  const [slot, setSlot] = useState<HTMLDivElement | null>(null);
  const customTitleBar = isTauri() && /\bWindows\b/.test(navigator.userAgent);
  return (
    <div className="app-frame">
      {customTitleBar && <WindowsTitleBar setSlot={setSlot} />}
      <AppChromeHeaderContext.Provider
        value={customTitleBar ? slot : undefined}
      >
        <div className="app-frame-content">{children}</div>
      </AppChromeHeaderContext.Provider>
    </div>
  );
}
