// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { AuthError, authErrorMessage } from "./AuthCard";

export function LocalWorkspacePicker({ create = false }: { create?: boolean }) {
  const selectId = useId();
  const { data: catalog } = useQuery({
    queryKey: ["auth", "workspaces"],
    queryFn: () => unwrapCommand(commands.localWorkspaces()),
    staleTime: Infinity,
    retry: false,
  });
  const [selection, setSelection] = useState<number | null>(null);
  const [switching, setSwitching] = useState(false);
  const [error, setError] = useState("");

  if (!catalog?.slots?.length) return null;
  const canSwitch = catalog.slots.length > 1;
  if (!canSwitch && !(create && catalog.can_create)) return null;
  const selected = selection ?? catalog.active;

  async function open(slot: number | null) {
    if (switching) return;
    setSwitching(true);
    setError("");
    try {
      await unwrapCommand(commands.openLocalWorkspace(slot));
    } catch (failure) {
      setError(authErrorMessage(failure));
      setSwitching(false);
    }
  }

  return (
    <div className="mt-4 flex flex-col gap-2">
      {canSwitch && (
        <>
          <label htmlFor={selectId} className="text-sm font-medium">
            Local workspace
          </label>
          <div className="flex flex-wrap items-center gap-2">
            <select
              id={selectId}
              value={selected}
              onChange={(event) => setSelection(Number(event.target.value))}
              disabled={switching}
              className="min-h-11 flex-1 rounded-md border border-input bg-background px-3 text-sm"
            >
              {catalog.slots.map((slot) => (
                <option key={slot} value={slot}>
                  Workspace {slot}
                  {slot === catalog.active ? " (open)" : ""}
                </option>
              ))}
            </select>
            <Button
              type="button"
              variant="outline"
              disabled={switching || selected === catalog.active}
              onClick={() => void open(selected)}
            >
              Switch
            </Button>
          </div>
        </>
      )}
      {create && catalog.can_create && (
        <>
          <Button
            type="button"
            disabled={switching}
            onClick={() => void open(null)}
          >
            Create a new workspace
          </Button>
          <p className="text-sm text-muted-foreground">
            Billify will restart into a separate workspace where you can create
            a new owner account. Free includes up to three local workspaces.
          </p>
        </>
      )}
      {create && !catalog.can_create && catalog.slots.length === 3 && (
        <p className="text-sm text-muted-foreground">
          All three local workspace slots are in use.
        </p>
      )}
      {switching && (
        <p className="text-sm text-muted-foreground" role="status">
          Switching workspaces. Reopen Billify if it closes.
        </p>
      )}
      <AuthError message={error} />
    </div>
  );
}
