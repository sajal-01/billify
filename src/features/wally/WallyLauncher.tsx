// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { lazy, Suspense, useId, useLayoutEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { Maximize2, Sparkles, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

const WallyPanel = lazy(() =>
  import("@/features/wally/components/WallyPanel").then(({ WallyPanel }) => ({
    default: WallyPanel,
  })),
);

export function WallyLauncher() {
  const { pathname } = useLocation();
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [chat, setChat] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const launcher = useRef<HTMLButtonElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);

  useLayoutEffect(() => {
    if (open) closeButton.current?.focus();
    else if (restoreFocus.current) {
      restoreFocus.current = false;
      launcher.current?.focus();
    }
  }, [open]);

  // Keep the dock's state across navigation without mounting two live transcripts.
  if (pathname === "/wally" || pathname.startsWith("/wally/")) return null;

  if (!open) {
    return (
      <Button
        ref={launcher}
        size="icon"
        className="no-print fixed right-[max(1.25rem,env(safe-area-inset-right))] bottom-[calc(1.25rem+env(safe-area-inset-bottom))] z-40 size-12 rounded-full shadow-lg motion-safe:transition-transform motion-safe:hover:scale-105 motion-safe:active:scale-95"
        aria-label={t("wally.open")}
        aria-expanded={false}
        title={t("wally.open")}
        onClick={() => setOpen(true)}
      >
        <Sparkles aria-hidden="true" />
      </Button>
    );
  }

  return (
    <aside className="wally-sidebar no-print" aria-labelledby={panelId}>
      <header className="secondary-sidebar-header wally-sidebar-header">
        <h2 id={panelId} className="wally-sidebar-heading">
          {t("wally.title")}
        </h2>
        <div className="secondary-sidebar-actions">
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("wally.expand")}
            title={t("wally.expand")}
            onClick={() =>
              void navigate(
                chat ? `/wally?${new URLSearchParams({ chat })}` : "/wally",
              )
            }
          >
            <Maximize2 aria-hidden="true" />
          </Button>
          <Button
            ref={closeButton}
            variant="ghost"
            size="icon"
            aria-label={t("wally.close", { defaultValue: "Close Wally" })}
            onClick={() => {
              restoreFocus.current = true;
              setOpen(false);
            }}
          >
            <X aria-hidden="true" />
          </Button>
        </div>
      </header>
      <div className="min-h-0 flex-1">
        <Suspense
          fallback={
            <p className="p-3 text-sm text-muted-foreground" role="status">
              {t("wally.loading", { defaultValue: "Loading Wally…" })}
            </p>
          }
        >
          <WallyPanel
            initialConversationId={chat}
            onConversationSelected={setChat}
          />
        </Suspense>
      </div>
    </aside>
  );
}
