// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

// Developer-only UI and commands (R01 build channel). This module is imported
// only from branches guarded by the compile-time `__BILLIFY_DEV__` constant so
// production builds drop the whole file, including its strings and commands.

import { invoke } from "@tauri-apps/api/core";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import {
  editionKeys,
  isEditionInfo,
  useEdition,
} from "@/features/edition/api/edition-api";
import { useWallyStatus } from "@/features/wally/api/wally-api";
import { updateKeys } from "@/features/updates/api/updates-api";
import { IpcError } from "@/lib/ipc";
import type { EditionInfo } from "@/types/generated/bindings";

async function devInvoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!__BILLIFY_DEV__) {
    throw new Error("Developer tools are not available in this build.");
  }
  return invoke<T>(command, args);
}

function messageOf(error: unknown, fallback: string): string {
  if (error instanceof IpcError) return error.message;
  if (error instanceof Error && error.message) return error.message;
  return fallback;
}

/** Small DEV marker shown in the header on development-channel builds. */
export function DevBadge() {
  if (!__BILLIFY_DEV__) return null;
  return (
    <span
      className="rounded bg-amber-500/20 px-1 text-[9px] leading-4 font-bold tracking-wide text-amber-800 uppercase dark:text-amber-300"
      title="Development build"
    >
      DEV
    </span>
  );
}

/**
 * Settings → Developer. Shown only in dev-channel builds. The developer mode
 * toggle reuses the existing Wally developer setting; the edition switch is
 * visible only while developer mode is on.
 */
export function DeveloperSection() {
  if (!__BILLIFY_DEV__) return null;
  return <DeveloperSectionBody />;
}

function DeveloperSectionBody() {
  const client = useQueryClient();
  const wallyStatus = useWallyStatus();
  const editionQuery = useEdition();
  const developerMode = (wallyStatus.data?.models ?? []).some(
    (model) => model.developer_visible,
  );
  const [busy, setBusy] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  async function toggleDeveloperMode(enabled: boolean) {
    setBusy(true);
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      await devInvoke<boolean>("wally_set_developer_mode", { enabled });
      await wallyStatus.refetch();
      setStatusMessage(
        enabled ? "Developer mode turned on." : "Developer mode turned off.",
      );
    } catch (error) {
      setErrorMessage(
        messageOf(error, "Unable to change developer mode."),
      );
    } finally {
      setBusy(false);
    }
  }

  async function switchEdition(next: "free" | "cloud") {
    if (editionQuery.data?.edition === next) return;
    setBusy(true);
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const result = await devInvoke<EditionInfo>("edition_set", {
        edition: next,
        caller: null,
      });
      if (isEditionInfo(result)) {
        client.setQueryData(editionKeys.info(), result);
      }
      await client.invalidateQueries({ queryKey: editionKeys.info() });
      await client.invalidateQueries({ queryKey: updateKeys.status() });
      setStatusMessage(
        next === "cloud"
          ? "Edition switched to Cloud."
          : "Edition switched to Free.",
      );
    } catch (error) {
      setErrorMessage(messageOf(error, "Unable to switch edition."));
    } finally {
      setBusy(false);
    }
  }

  const currentEdition = editionQuery.data?.edition ?? "free";

  return (
    <section
      id="developer"
      aria-labelledby="developer-heading"
      className="diagnostic space-y-4"
    >
      <div>
        <h2 id="developer-heading">Developer</h2>
        <p className="m-0 text-sm text-muted-foreground">
          Developer-only controls. This section exists only in development
          builds.
        </p>
      </div>

      {statusMessage && (
        <p role="status" className="text-sm text-success">
          {statusMessage}
        </p>
      )}
      {errorMessage && (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage}
        </p>
      )}

      <div className="flex max-w-prose items-center justify-between gap-4">
        <Label htmlFor="developer-mode-switch">Developer mode</Label>
        <Switch
          id="developer-mode-switch"
          aria-label="Developer mode"
          checked={developerMode}
          disabled={busy || wallyStatus.isPending}
          onCheckedChange={(checked) => void toggleDeveloperMode(checked)}
        />
      </div>

      {developerMode && (
        <fieldset className="max-w-prose space-y-2">
          <legend className="text-sm font-medium">
            Edition: Free / Cloud
          </legend>
          <div
            role="group"
            aria-label="Edition: Free / Cloud"
            className="inline-flex rounded-lg border border-border p-0.5"
          >
            <Button
              type="button"
              size="sm"
              variant={currentEdition === "free" ? "default" : "ghost"}
              aria-pressed={currentEdition === "free"}
              disabled={busy}
              onClick={() => void switchEdition("free")}
            >
              Free
            </Button>
            <Button
              type="button"
              size="sm"
              variant={currentEdition === "cloud" ? "default" : "ghost"}
              aria-pressed={currentEdition === "cloud"}
              disabled={busy}
              onClick={() => void switchEdition("cloud")}
            >
              Cloud
            </Button>
          </div>
          <p className="m-0 text-xs text-muted-foreground">
            Switching to Cloud enables Cloud-only behaviour only. It creates no
            account and syncs nothing.
          </p>
        </fieldset>
      )}
    </section>
  );
}

/**
 * Settings → Updates → dev-only manifest endpoint override. Dropped from
 * production builds together with this module.
 */
export function DevUpdateEndpointOverride() {
  if (!__BILLIFY_DEV__) return null;
  return <DevUpdateEndpointOverrideBody />;
}

function DevUpdateEndpointOverrideBody() {
  const [url, setUrl] = useState("");
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void devInvoke<string | null>("update_get_endpoint_override")
      .then((value) => {
        if (!active) return;
        setUrl(typeof value === "string" ? value : "");
        setLoaded(true);
      })
      .catch(() => {
        if (active) setLoaded(true);
      });
    return () => {
      active = false;
    };
  }, []);

  async function save(next: string | null) {
    setBusy(true);
    setMessage(null);
    setError(null);
    try {
      const saved = await devInvoke<string | null>(
        "update_set_endpoint_override",
        { url: next, caller: null },
      );
      setUrl(typeof saved === "string" ? saved : "");
      setMessage(
        saved ? "Update endpoint override saved." : "Update endpoint cleared.",
      );
    } catch (err) {
      setError(messageOf(err, "Unable to save the update endpoint."));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-2 rounded-lg border border-dashed border-border p-3">
      <div>
        <h3 className="m-0 text-sm font-semibold">
          Update manifest endpoint (dev only)
        </h3>
        <p className="m-0 text-xs text-muted-foreground">
          Point update checks at a local or staging manifest. Non-HTTPS URLs are
          allowed only in development builds.
        </p>
      </div>
      <div>
        <Label htmlFor="dev-update-endpoint">Manifest URL</Label>
        <Input
          id="dev-update-endpoint"
          type="url"
          value={url}
          disabled={!loaded || busy}
          placeholder="http://127.0.0.1:8080/latest.json"
          onChange={(event) => setUrl(event.target.value)}
        />
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          size="sm"
          disabled={!loaded || busy}
          onClick={() => void save(url.trim() || null)}
        >
          Save
        </Button>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={!loaded || busy}
          onClick={() => void save(null)}
        >
          Clear
        </Button>
      </div>
      {message && (
        <p role="status" className="m-0 text-xs text-success">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="m-0 text-xs text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}
