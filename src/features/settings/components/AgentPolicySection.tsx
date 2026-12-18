// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  useAgentActions,
  useAgentPins,
  useAgentPolicy,
  useSetAgentPin,
  useSetAgentPolicy,
} from "@/features/wally/api/wally-api";
import type { AgentPolicySettings } from "@/types/generated/bindings";

const MODES = ["ask", "approve", "full"] as const;

/** Owner settings for agent modes, pins, limits and the pause switch. */
export function AgentPolicySection() {
  const { t } = useTranslation();
  const policy = useAgentPolicy();
  if (policy.isPending) {
    return (
      <section id="agent-policy" className="mt-8 rounded-lg border bg-card p-4 text-sm">
        {t("wally.policy.title")}
      </section>
    );
  }
  const raw = policy.data;
  const initial: AgentPolicySettings = {
    default_mode:
      raw && typeof raw.default_mode === "string" ? raw.default_mode : "ask",
    full_access_persists: Boolean(raw?.full_access_persists),
    paused: Boolean(raw?.paused),
    daily_volume_limit:
      raw && typeof raw.daily_volume_limit === "number"
        ? raw.daily_volume_limit
        : 100,
    policy_version:
      raw && typeof raw.policy_version === "number" ? raw.policy_version : 1,
    updated_by: raw?.updated_by ?? null,
    updated_at: raw && typeof raw.updated_at === "string" ? raw.updated_at : "",
  };
  return (
    <PolicyForm
      key={`${initial.updated_at}:${initial.policy_version}`}
      initial={initial}
    />
  );
}

function PolicyForm({ initial }: { initial: AgentPolicySettings }) {
  const { t } = useTranslation();
  const savePolicy = useSetAgentPolicy();
  const actions = useAgentActions();
  const pins = useAgentPins();
  const savePin = useSetAgentPin();

  const [defaultMode, setDefaultMode] = useState<string>(initial.default_mode);
  const [persistFull, setPersistFull] = useState(initial.full_access_persists);
  const [paused, setPaused] = useState(initial.paused);
  const [dailyLimit, setDailyLimit] = useState(String(initial.daily_volume_limit));
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const [actionKey, setActionKey] = useState("");
  const [alwaysAsk, setAlwaysAsk] = useState(false);
  const [disabled, setDisabled] = useState(false);
  const [amountLimit, setAmountLimit] = useState("");
  const [pinDaily, setPinDaily] = useState("");

  const actionList = useMemo(
    () => (Array.isArray(actions.data) ? actions.data : []),
    [actions.data],
  );
  const pinList = Array.isArray(pins.data) ? pins.data : [];
  const writableActions = useMemo(
    () => actionList.filter((action) => action.kind !== "read"),
    [actionList],
  );

  const submitPolicy = async () => {
    setMessage(null);
    setError(null);
    try {
      const parsed = Number.parseInt(dailyLimit, 10);
      await savePolicy.mutateAsync({
        default_mode: defaultMode,
        full_access_persists: persistFull,
        paused,
        daily_volume_limit: Number.isFinite(parsed) && parsed >= 0 ? parsed : 100,
      });
      setMessage(t("wally.policy.saved"));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : t("wally.policy.failed"));
    }
  };

  const submitPin = async () => {
    if (!actionKey) return;
    setMessage(null);
    setError(null);
    try {
      await savePin.mutateAsync({
        action_key: actionKey,
        always_ask: alwaysAsk,
        disabled,
        amount_limit: amountLimit.trim() || null,
        daily_limit: pinDaily.trim() ? Number.parseInt(pinDaily, 10) : null,
      });
      setMessage(t("wally.policy.saved"));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : t("wally.policy.failed"));
    }
  };

  return (
    <section
      id="agent-policy"
      aria-labelledby="agent-policy-heading"
      className="mt-8 flex flex-col gap-4 rounded-lg border bg-card p-4"
    >
      <div>
        <h2 id="agent-policy-heading" className="m-0 text-base font-semibold">
          {t("wally.policy.title")}
        </h2>
        <p className="m-0 mt-1 text-xs text-muted-foreground">
          {t("wally.policy.subtitle")}
        </p>
      </div>

      {message && (
        <p role="status" className="m-0 text-xs text-emerald-700">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="m-0 text-xs text-destructive">
          {error}
        </p>
      )}

      <div className="grid gap-3 sm:grid-cols-2">
        <label className="flex flex-col gap-1 text-xs font-medium">
          {t("wally.policy.defaultMode")}
          <select
            value={defaultMode}
            onChange={(event) => setDefaultMode(event.target.value)}
            className="rounded-md border border-input bg-background px-2 py-1.5 text-sm"
          >
            {MODES.map((mode) => (
              <option key={mode} value={mode}>
                {t(`wally.agentMode.${mode}.label`)}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs font-medium">
          {t("wally.policy.dailyLimit")}
          <input
            type="number"
            min={0}
            value={dailyLimit}
            onChange={(event) => setDailyLimit(event.target.value)}
            className="rounded-md border border-input bg-background px-2 py-1.5 text-sm"
          />
        </label>
        <label className="flex items-center gap-2 text-xs font-medium">
          <input
            type="checkbox"
            checked={persistFull}
            onChange={(event) => setPersistFull(event.target.checked)}
          />
          {t("wally.policy.persistFull")}
        </label>
        <label className="flex items-center gap-2 text-xs font-medium">
          <input
            type="checkbox"
            checked={paused}
            onChange={(event) => setPaused(event.target.checked)}
          />
          {t("wally.policy.paused")}
        </label>
      </div>
      <div>
        <Button size="sm" onClick={() => void submitPolicy()} disabled={savePolicy.isPending}>
          {t("wally.policy.save")}
        </Button>
      </div>

      <div className="flex flex-col gap-2 border-t pt-3">
        <h3 className="m-0 text-sm font-semibold">{t("wally.policy.pinsTitle")}</h3>
        <div className="flex flex-wrap items-end gap-2">
          <label className="flex min-w-[14rem] flex-col gap-1 text-xs font-medium">
            Action
            <select
              value={actionKey}
              onChange={(event) => setActionKey(event.target.value)}
              className="rounded-md border border-input bg-background px-2 py-1.5 text-sm"
            >
              <option value="">—</option>
              {writableActions.map((action) => (
                <option key={action.action_key} value={action.action_key}>
                  {action.action_key}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-1 text-xs">
            <input
              type="checkbox"
              checked={alwaysAsk}
              onChange={(event) => setAlwaysAsk(event.target.checked)}
            />
            {t("wally.policy.pinAlwaysAsk")}
          </label>
          <label className="flex items-center gap-1 text-xs">
            <input
              type="checkbox"
              checked={disabled}
              onChange={(event) => setDisabled(event.target.checked)}
            />
            {t("wally.policy.pinDisabled")}
          </label>
          <label className="flex flex-col gap-1 text-xs font-medium">
            {t("wally.policy.pinAmount")}
            <input
              value={amountLimit}
              onChange={(event) => setAmountLimit(event.target.value)}
              placeholder="5000.00"
              className="w-28 rounded-md border border-input bg-background px-2 py-1.5 text-sm"
            />
          </label>
          <label className="flex flex-col gap-1 text-xs font-medium">
            {t("wally.policy.pinDaily")}
            <input
              type="number"
              min={0}
              value={pinDaily}
              onChange={(event) => setPinDaily(event.target.value)}
              className="w-24 rounded-md border border-input bg-background px-2 py-1.5 text-sm"
            />
          </label>
          <Button
            size="sm"
            variant="outline"
            disabled={!actionKey || savePin.isPending}
            onClick={() => void submitPin()}
          >
            {t("wally.policy.applyPin")}
          </Button>
        </div>
        {pinList.length > 0 && (
          <ul className="m-0 flex list-none flex-col gap-1 p-0 text-xs">
            {pinList.map((pin) => (
              <li
                key={pin.action_key}
                className="flex flex-wrap items-center gap-2 rounded border px-2 py-1"
              >
                <span className="font-medium">{pin.action_key}</span>
                {pin.always_ask && (
                  <span className="rounded bg-amber-100 px-1.5 text-amber-900">
                    {t("wally.policy.pinAlwaysAsk")}
                  </span>
                )}
                {pin.disabled && (
                  <span className="rounded bg-muted px-1.5">
                    {t("wally.policy.pinDisabled")}
                  </span>
                )}
                {pin.amount_limit && (
                  <span>
                    {t("wally.policy.pinAmount")}: {pin.amount_limit}
                  </span>
                )}
                {pin.daily_limit != null && (
                  <span>
                    {t("wally.policy.pinDaily")}: {pin.daily_limit}
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
