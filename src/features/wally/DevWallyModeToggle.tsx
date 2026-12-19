// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// Dev-channel-only Wally developer-mode toggle. Imported only behind the
// compile-time `__BILLIFY_DEV__` guard so production builds drop it.

import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { Button } from "@/components/ui/button";

export function WallyDevModeToggle({
  developerVisible,
  onChanged,
}: {
  developerVisible: boolean;
  onChanged: () => unknown;
}) {
  if (!__BILLIFY_DEV__) return null;
  return (
    <WallyDevModeToggleBody
      developerVisible={developerVisible}
      onChanged={onChanged}
    />
  );
}

function WallyDevModeToggleBody({
  developerVisible,
  onChanged,
}: {
  developerVisible: boolean;
  onChanged: () => unknown;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function toggle() {
    setBusy(true);
    setError(null);
    try {
      if (!__BILLIFY_DEV__) {
        throw new Error("Developer mode is not available in this build.");
      }
      await invoke<boolean>("wally_set_developer_mode", {
        enabled: !developerVisible,
      });
      await onChanged();
    } catch (err) {
      setError(
        err instanceof Error && err.message
          ? err.message
          : "Unable to change developer mode.",
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mt-2">
      <Button
        size="sm"
        variant="ghost"
        className={developerVisible ? undefined : "text-xs"}
        disabled={busy}
        onClick={() => void toggle()}
      >
        {developerVisible
          ? "Turn off developer mode"
          : "Developer mode (skip terms in this build)"}
      </Button>
      {error && (
        <p role="alert" className="m-0 mt-1 text-xs text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}
