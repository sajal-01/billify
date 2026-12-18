// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands, type GstinProviderSettingsDto } from "@/types/generated/bindings";

/**
 * G01: optional GSTIN lookup provider settings. Off by default; Billify ships
 * no provider and no credentials. The API key is written to the OS keychain
 * and never shown again.
 */
export function GstinProviderSection() {
  const { t } = useTranslation();
  const settings = useQuery({
    queryKey: ["gstin-provider-settings"],
    queryFn: () => unwrapCommand(commands.getGstinProviderSettings()),
  });
  if (settings.isPending) {
    return (
      <section className="diagnostic space-y-3" aria-label="GSTIN lookup provider">
        <h2>{t("settings.gstinProvider.title", { defaultValue: "GSTIN lookup provider (optional)" })}</h2>
        <p role="status" className="text-sm">Loading…</p>
      </section>
    );
  }
  if (settings.isError || !settings.data) {
    return (
      <section className="diagnostic space-y-3" aria-label="GSTIN lookup provider">
        <h2>{t("settings.gstinProvider.title", { defaultValue: "GSTIN lookup provider (optional)" })}</h2>
        <p role="alert" className="text-sm text-destructive">
          {t("settings.gstinProvider.loadError", { defaultValue: "Unable to load provider settings." })}
        </p>
      </section>
    );
  }
  return <GstinProviderForm key={settings.data.updated_at} initial={settings.data} />;
}

function GstinProviderForm({ initial }: { initial: GstinProviderSettingsDto }) {
  const { t } = useTranslation();
  const ids = useId();
  const queryClient = useQueryClient();
  const [enabled, setEnabled] = useState(initial.enabled);
  const [providerName, setProviderName] = useState(initial.provider_name);
  const [endpointUrl, setEndpointUrl] = useState(initial.endpoint_url ?? "");
  const [apiKey, setApiKey] = useState("");
  const [cacheDays, setCacheDays] = useState(String(initial.cache_days));
  const [clearKey, setClearKey] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function onSave() {
    setError(null);
    setStatus(null);
    try {
      const days = Number(cacheDays);
      await unwrapCommand(
        commands.setGstinProviderSettings(
          {
            enabled,
            provider_name: providerName.trim(),
            endpoint_url: endpointUrl.trim() || null,
            api_key: apiKey.trim() || null,
            clear_api_key: clearKey,
            auth_header: null,
            auth_scheme: null,
            cache_days: Number.isFinite(days) ? days : 30,
          },
          "user",
        ),
      );
      setApiKey("");
      setClearKey(false);
      await queryClient.invalidateQueries({ queryKey: ["gstin-provider-settings"] });
      setStatus(t("settings.gstinProvider.saved", { defaultValue: "GSTIN provider settings saved." }));
    } catch (err: unknown) {
      setError(
        err instanceof IpcError
          ? err.message
          : t("settings.gstinProvider.saveError", { defaultValue: "Unable to save provider settings." }),
      );
    }
  }

  return (
    <section className="diagnostic space-y-3" aria-label="GSTIN lookup provider">
      <h2>{t("settings.gstinProvider.title", { defaultValue: "GSTIN lookup provider (optional)" })}</h2>
      <p className="m-0 max-w-prose text-sm text-muted-foreground">{initial.notice}</p>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      {status && (
        <p role="status" className="text-sm">
          {status}
        </p>
      )}
      <div className="grid gap-3 sm:grid-cols-2">
        <label htmlFor={`${ids}-enabled`} className="flex min-h-11 items-center gap-2 text-sm font-medium">
          <input
            id={`${ids}-enabled`}
            type="checkbox"
            checked={enabled}
            onChange={(e) => setEnabled(e.target.checked)}
          />
          {t("settings.gstinProvider.enable", { defaultValue: "Enable my licensed provider" })}
        </label>
        <div>
          <label htmlFor={`${ids}-name`} className="block text-sm font-medium">
            {t("settings.gstinProvider.providerName", { defaultValue: "Provider name" })}
          </label>
          <input
            id={`${ids}-name`}
            type="text"
            value={providerName}
            onChange={(e) => setProviderName(e.target.value)}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
          />
        </div>
        <div>
          <label htmlFor={`${ids}-endpoint`} className="block text-sm font-medium">
            {t("settings.gstinProvider.endpoint", { defaultValue: "HTTPS lookup endpoint" })}
          </label>
          <input
            id={`${ids}-endpoint`}
            type="url"
            value={endpointUrl}
            placeholder="https://api.your-provider.example/gstin"
            onChange={(e) => setEndpointUrl(e.target.value)}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
          />
        </div>
        <div>
          <label htmlFor={`${ids}-key`} className="block text-sm font-medium">
            {t("settings.gstinProvider.apiKey", { defaultValue: "API key (stored in the OS keychain)" })}
          </label>
          <input
            id={`${ids}-key`}
            type="password"
            autoComplete="off"
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            placeholder={
              initial.has_api_key
                ? t("settings.gstinProvider.keyStored", { defaultValue: "A key is stored" })
                : ""
            }
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
          />
        </div>
        <div>
          <label htmlFor={`${ids}-cache`} className="block text-sm font-medium">
            {t("settings.gstinProvider.cacheDays", { defaultValue: "Cache results (days)" })}
          </label>
          <input
            id={`${ids}-cache`}
            type="number"
            min={0}
            max={365}
            value={cacheDays}
            onChange={(e) => setCacheDays(e.target.value)}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
          />
        </div>
        <label htmlFor={`${ids}-clear`} className="flex min-h-11 items-center gap-2 text-sm font-medium">
          <input
            id={`${ids}-clear`}
            type="checkbox"
            checked={clearKey}
            onChange={(e) => setClearKey(e.target.checked)}
          />
          {t("settings.gstinProvider.clearKey", { defaultValue: "Remove stored API key" })}
        </label>
      </div>
      <p className="m-0 text-xs text-muted-foreground">
        {t("settings.gstinProvider.keyState", {
          defaultValue:
            "Key state: {{state}}. Only the GSTIN is sent to your provider; no scraping or captcha bypass is used.",
          state: initial.has_api_key ? "stored in OS keychain" : "not stored",
        })}
      </p>
      <Button type="button" onClick={() => void onSave()}>
        {t("settings.gstinProvider.save", { defaultValue: "Save provider settings" })}
      </Button>
    </section>
  );
}
