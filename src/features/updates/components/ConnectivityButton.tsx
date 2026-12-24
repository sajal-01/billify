// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
} from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import {
  automationError,
  useAutomationChange,
  useAutomationSession,
  useAutomationStatus,
} from "./automation-controls";

export function ConnectivityButton() {
  const [open, setOpen] = useState(false);
  const descriptionId = useId();
  const { signedIn, isOwner } = useAutomationSession();
  const status = useAutomationStatus(signedIn);
  const change = useAutomationChange();

  if (!signedIn) return null;

  const connectivity = status.isError ? undefined : status.data?.connectivity;
  const connected =
    status.data?.online === true && connectivity === "connected";
  const label = connected ? "Online" : "Offline";
  const triggerLabel = `Gintee connectivity: ${label}`;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        aria-label={triggerLabel}
        title={triggerLabel}
        className="chrome-action gap-1.5"
      >
        <span
          aria-hidden="true"
          className={
            connected
              ? "size-2 rounded-full bg-success"
              : "size-2 rounded-full bg-muted-foreground"
          }
        />
        {label}
      </PopoverTrigger>
      <PopoverContent align="end" sideOffset={8} className="gap-3 p-4">
        <PopoverHeader>
          <PopoverTitle>Gintee connectivity</PopoverTitle>
          <PopoverDescription id={descriptionId}>
            This controls Gintee’s network access, not your device’s Wi-Fi.
            When enabled, Gintee checks internet reachability and can check for
            updates.
          </PopoverDescription>
        </PopoverHeader>
        <div className="flex items-center justify-between gap-3">
          <span id={`${descriptionId}-switch`}>Allow network access</span>
          <Switch
            aria-labelledby={`${descriptionId}-switch`}
            aria-describedby={descriptionId}
            checked={status.data?.online ?? false}
            disabled={!isOwner || !status.data || status.isError || change.busy}
            onCheckedChange={(online) =>
              change.mutate({ type: "online", online })
            }
          />
        </div>
        <div role="status" className="flex items-center gap-2">
          Status:{" "}
          <Badge variant="secondary">
            {change.isPending
              ? "Applying change…"
              : status.isPending
                ? "Loading…"
                : connectivity === "checking"
                  ? "Checking connection…"
                  : label}
          </Badge>
        </div>
        {!isOwner && (
          <p className="text-muted-foreground">
            Only the shop owner can change network access.
          </p>
        )}
        {status.isError && (
          <div className="flex flex-col items-start gap-2">
            <p role="alert" className="text-destructive">
              {automationError(
                status.error,
                "Couldn’t read Gintee’s network status.",
              )}
            </p>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void status.refetch()}
            >
              Retry status
            </Button>
          </div>
        )}
        {change.isError && (
          <p role="alert" className="text-destructive">
            {automationError(
              change.error,
              "Couldn’t change network access. Try again.",
            )}
          </p>
        )}
      </PopoverContent>
    </Popover>
  );
}
