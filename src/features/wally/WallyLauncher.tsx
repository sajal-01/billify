// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { Maximize2, Sparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetTitle } from "@/components/ui/sheet";
import { WallyPanel } from "@/features/wally/components/WallyPanel";
import { cn } from "@/lib/utils";

/**
 * Floating entry point for Wally.
 *
 * Mounted once by the application shell, so it is available from every
 * authenticated screen without each page opting in. Hidden while the full-page
 * workspace is open to avoid two live transcripts.
 */
export function WallyLauncher() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const location = useLocation();
  const navigate = useNavigate();

  if (location.pathname.startsWith("/wally")) return null;

  return (
    <>
      <Button
        type="button"
        size="icon"
        aria-label={t("wally.open")}
        title={t("wally.open")}
        className={cn(
          "no-print fixed right-5 bottom-5 z-40 size-12 rounded-full shadow-lg",
          "transition-transform hover:scale-105 active:scale-95",
        )}
        onClick={() => setOpen(true)}
      >
        <Sparkles aria-hidden="true" className="size-5" />
      </Button>

      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent
          side="right"
          className="w-full max-w-full p-0 sm:w-[460px] sm:max-w-[460px]"
        >
          <SheetTitle className="sr-only">{t("wally.title")}</SheetTitle>
          <div className="flex items-center justify-end border-b px-2 py-1">
            <Button
              variant="ghost"
              size="sm"
              className="gap-1 text-xs"
              onClick={() => {
                setOpen(false);
                void navigate("/wally");
              }}
            >
              <Maximize2 aria-hidden="true" data-icon="inline-start" />
              {t("wally.expand")}
            </Button>
          </div>
          <div className="min-h-0 flex-1">
            <WallyPanel />
          </div>
        </SheetContent>
      </Sheet>
    </>
  );
}
