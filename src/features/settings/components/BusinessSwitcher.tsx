// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { Popover } from "@base-ui/react/popover";
import { ChevronDown, Plus, Settings, X } from "lucide-react";
import { Link } from "react-router";
import { BusinessAvatar } from "./BusinessAvatar";
import { useBusinessSettings } from "@/features/setup/api/setup-api";
import { useUIStore } from "@/stores/ui-store";

export function BusinessSwitcher() {
  const businessId = useUIStore((state) => state.activeBusinessId);
  const financialYearId = useUIStore((state) => state.activeFinancialYearId);
  const { data } = useBusinessSettings(
    businessId && financialYearId ? { businessId, financialYearId } : null,
  );
  const profile = data?.profile;
  const name = profile?.trade_name?.trim() || profile?.legal_name?.trim() || "";
  const year = data?.active_financial_year?.label;
  const [open, setOpen] = useState(false);
  const avatar = { businessId, name, logo: profile?.logo_data_url };
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        className="business-switcher-trigger flex min-h-11 w-full min-w-0 items-center gap-2 rounded-xl border-0 bg-muted p-2.5 text-sm font-medium text-foreground hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
        title="Switch business"
        aria-label={name ? `${name} — switch business` : "Switch business"}
      >
        <BusinessAvatar {...avatar} className="text-lg" />
        <span className="min-w-0 truncate text-start">
          {name || "Business: Not configured"}
          <span className="block truncate text-[0.6875rem] leading-tight font-normal text-muted-foreground">
            {year || "Not selected"}
          </span>
        </span>
        <ChevronDown
          size={16}
          className="shrink-0 text-muted-foreground"
          aria-hidden="true"
        />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner align="start" sideOffset={8} className="z-50">
          <Popover.Popup className="w-72 max-w-[calc(100vw-1rem)] overflow-hidden rounded-2xl border bg-popover text-sm text-popover-foreground shadow-xl outline-none">
            <div className="flex items-center justify-between gap-2 px-3.5 py-2">
              <Popover.Title className="m-0 text-sm leading-tight font-medium text-muted-foreground">
                Your Business
              </Popover.Title>
              <Popover.Close
                type="button"
                aria-label="Close business menu"
                className="grid size-7 min-h-0 min-w-0 shrink-0 place-items-center rounded-full p-0 text-muted-foreground hover:bg-muted"
              >
                <X size={14} aria-hidden="true" />
              </Popover.Close>
            </div>
            {name && (
              <div className="border-b p-1.5">
                <div className="flex min-w-0 items-center gap-2 rounded-xl bg-primary/10 px-2 py-2 font-medium text-primary">
                  <BusinessAvatar {...avatar} className="size-5 text-xs" />
                  <span className="min-w-0 flex-1 truncate">{name}</span>
                  <span
                    title="Current business"
                    aria-label="Current business"
                    className="size-2 shrink-0 rounded-full bg-primary"
                  />
                </div>
              </div>
            )}
            <div className="p-1.5">
              <button
                type="button"
                disabled
                className="flex min-h-9 w-full items-center gap-2 rounded-lg border-0 px-2.5 py-1.5 text-start text-muted-foreground disabled:cursor-not-allowed"
              >
                <Plus size={16} /> New Business
              </button>
              <Link
                to="/settings?section=business-profile"
                onClick={() => setOpen(false)}
                className="flex min-h-9 items-center gap-2 rounded-lg px-2.5 py-1.5 hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring"
              >
                <Settings size={16} /> Business Settings
              </Link>
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
