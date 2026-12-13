// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import {
  Activity,
  BadgeCheck,
  Bot,
  Cpu,
  Gauge,
  MemoryStick,
  RefreshCw,
  Sparkles,
  Wallet,
  Wrench,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Trace,
  TraceDescription,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace";
import { formatBytes } from "@/lib/format";
import { useSystemStats } from "@/lib/ipc";
import {
  useWallyRecentActivity,
  useWallyStatus,
} from "@/features/wally/api/wally-api";
import type { ModelState, WallyStatus } from "@/types/generated/bindings";

const MODEL_STATE_LABEL: Record<ModelState, string> = {
  not_installed: "Not installed",
  downloading: "Downloading",
  ready: "Ready",
  corrupt: "Needs repair",
};

const PROVIDERS = [
  {
    id: "gemini",
    name: "Google Gemini",
    short: "Gemini",
    credits: 7_200,
    total: 10_000,
    note: "Gemma fallback via Google AI",
  },
  {
    id: "openai",
    name: "OpenAI",
    short: "OpenAI",
    credits: 3_850,
    total: 10_000,
    note: "GPT-compatible provider",
  },
  {
    id: "claude",
    name: "Anthropic Claude",
    short: "Claude",
    credits: 9_100,
    total: 10_000,
    note: "Claude cloud provider",
  },
] as const;

type ProviderId = (typeof PROVIDERS)[number]["id"];

const activityFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

function StateBadge({ state }: { state: ModelState }) {
  return (
    <Badge
      variant={state === "ready" ? "secondary" : "outline"}
      className="capitalize"
    >
      {MODEL_STATE_LABEL[state]}
    </Badge>
  );
}

function UsageBar({
  value,
  label,
  color,
}: {
  value: number;
  label: string;
  color: string;
}) {
  const percent = Math.max(0, Math.min(100, Math.round(value)));
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      className="h-2 w-full overflow-hidden rounded-full bg-muted"
    >
      <div
        className={`h-full rounded-full ${color}`}
        style={{ inlineSize: `${percent}%` }}
      />
    </div>
  );
}function ModelDetail({ status }: { status: WallyStatus }) {
  const model = status.models.find(
    (item) => item.tier === status.settings.model_tier,
  );
  if (!model) return null;
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-sm font-medium">
          {model.tier.toUpperCase()}
        </span>
        <StateBadge state={model.state} />
        {model.progress_percent !== null && (
          <Badge variant="outline">{model.progress_percent}%</Badge>
        )}
      </div>
      <dl className="m-0 grid grid-cols-2 gap-x-4 gap-y-2 text-sm">
        <div>
          <dt>Download size</dt>
          <dd className="m-0 mt-0.5">{formatBytes(model.size_bytes)}</dd>
        </div>
        <div>
          <dt>Peak memory</dt>
          <dd className="m-0 mt-0.5">{formatBytes(model.peak_ram_bytes)}</dd>
        </div>
        <div>
          <dt>Backends</dt>
          <dd className="m-0 mt-0.5 capitalize">
            {model.backends.join(", ") || "CPU"}
          </dd>
        </div>
        <div>
          <dt>Terms</dt>
          <dd className="m-0 mt-0.5">
            {model.terms_accepted ? "Accepted" : "Not accepted"}
          </dd>
        </div>
        {status.total_ram_bytes && (
          <div>
            <dt>System memory</dt>
            <dd className="m-0 mt-0.5">
              {formatBytes(status.total_ram_bytes)}
            </dd>
          </div>
        )}
        {status.free_disk_bytes && (
          <div>
            <dt>Free disk</dt>
            <dd className="m-0 mt-0.5">{formatBytes(status.free_disk_bytes)}</dd>
          </div>
        )}
      </dl>
    </div>
  );
}

function CloudProviderCard() {
  const [providerId, setProviderId] = useState<ProviderId>("gemini");
  const provider =
    PROVIDERS.find((item) => item.id === providerId) ?? PROVIDERS[0];
  const percent = Math.round((provider.credits / provider.total) * 100);

  return (
    <section
      aria-label="Cloud AI provider"
      className="flex min-w-0 flex-col gap-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="m-0 flex items-center gap-1.5 text-sm font-semibold">
          <Wallet aria-hidden="true" className="size-4" />
          Cloud provider
        </h3>
        <Badge variant="outline">Preview</Badge>
      </div>
      <div
        role="group"
        aria-label="Provider"
        className="flex flex-wrap gap-1.5"
      >
        {PROVIDERS.map((item) => (
          <Button
            key={item.id}
            type="button"
            size="sm"
            variant={item.id === providerId ? "secondary" : "ghost"}
            aria-pressed={item.id === providerId}
            onClick={() => setProviderId(item.id)}
          >
            {item.short}
          </Button>
        ))}
      </div>
      <p className="m-0 text-xs text-muted-foreground">{provider.note}</p>
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2 text-sm">
          <span>{provider.name} credits</span>
          <span className="tabular-nums">{percent}%</span>
        </div>
        <div
          role="progressbar"
          aria-label={`${provider.name} credits available`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent}
          className="h-2 w-full overflow-hidden rounded-full bg-muted"
        >
          <div
            className="h-full rounded-full bg-primary"
            style={{ inlineSize: `${percent}%` }}
          />
        </div>
        <p className="m-0 text-xs text-muted-foreground tabular-nums">
          {provider.credits.toLocaleString()} of{" "}
          {provider.total.toLocaleString()} credits remaining
        </p>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-xs text-muted-foreground">
          Renews monthly · auto top-up off
        </span>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled
          title="Cloud billing is a preview in this build"
        >
          <RefreshCw aria-hidden="true" data-icon="inline-start" />
          Recharge
        </Button>
      </div>
    </section>
  );
}

function ActivityTimeline() {
  const activity = useWallyRecentActivity(5);
  const rows = Array.isArray(activity.data) ? activity.data : [];

  return (
    <section aria-label="Recent AI activity" className="flex flex-col gap-2">
      <h3 className="m-0 flex items-center gap-1.5 text-sm font-semibold">
        <Activity aria-hidden="true" className="size-4" />
        Recent AI activity
      </h3>
      {activity.isPending ? (
        <p role="status" className="m-0 text-sm text-muted-foreground">
          Loading activity…
        </p>
      ) : activity.isError ? (
        <p className="m-0 text-sm text-muted-foreground">
          Unable to load AI activity.
        </p>
      ) : rows.length === 0 ? (
        <p className="m-0 text-sm text-muted-foreground">
          No agent activity recorded yet.
        </p>
      ) : (
        <Trace role="list">
          {rows.map((entry) => (
            <div role="listitem" key={entry.id}>
              <TraceLine className="flex-wrap">
                <TraceIcon>
                  {entry.kind === "inspect_record" ? <Wrench /> : <Bot />}
                </TraceIcon>
                <TraceTitle>{entry.summary}</TraceTitle>
                <TraceDescription>
                  {entry.conversation_title} ·{" "}
                  {Number.isFinite(Date.parse(entry.created_at))
                    ? activityFormat.format(Date.parse(entry.created_at))
                    : entry.created_at}
                </TraceDescription>
              </TraceLine>
            </div>
          ))}
        </Trace>
      )}
    </section>
  );
}

/**
 * AI health and statistics.
 *
 * Rendered only while Wally is enabled. Metrics are real (CPU/memory from the
 * OS, model state from the local store); the cloud-provider panel is a
 * deliberately labelled preview with no billing behind it.
 */
export function AiHealth() {
  const status = useWallyStatus();
  // Only show the card once an engine is actually ready to serve a turn.
  const active =
    status.data?.settings?.enabled === true &&
    status.data?.probe?.kind === "ready";
  const stats = useSystemStats(active);

  if (!active) return null;

  const data = status.data;
  const used = Number(stats.data?.memory_used_bytes ?? "0");
  const total = Number(stats.data?.memory_total_bytes ?? "0");
  const memoryPercent =
    total > 0 ? Math.round((used / total) * 100) : 0;
  const capability = data?.capability;

  return (
    <section
      className="diagnostic my-0 flex min-w-0 flex-col gap-4"
      aria-label="AI health and statistics"
      role="region"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span className="flex size-8 items-center justify-center rounded-full bg-primary text-primary-foreground">
            <Sparkles aria-hidden="true" className="size-4" />
          </span>
          <div>
            <h2 className="m-0 text-base font-semibold">
              AI health &amp; stats
            </h2>
            <p className="m-0 text-xs text-muted-foreground">
              {data
                ? `${data.settings.engine.toUpperCase()} · ${data.settings.model_tier.toUpperCase()} · ${data.settings.locale.toUpperCase()}`
                : "Reading AI configuration…"}
            </p>
          </div>
        </div>
        <Badge
          variant={data?.probe.kind === "ready" ? "secondary" : "outline"}
          role="status"
        >
          {data
            ? data.probe.kind === "ready"
              ? `Active · ${data.probe.backend}`
              : data.probe.kind === "needs_model"
                ? "Model needed"
                : "Unavailable"
            : "Checking…"}
        </Badge>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        <section aria-label="AI configuration" className="flex flex-col gap-2">
          <h3 className="m-0 flex items-center gap-1.5 text-sm font-semibold">
            <BadgeCheck aria-hidden="true" className="size-4" />
            Configuration
          </h3>
          <dl className="m-0 grid grid-cols-2 gap-x-4 gap-y-2 text-sm">
            <div>
              <dt>Engine</dt>
              <dd className="m-0 mt-0.5 capitalize">
                {data?.active_engine ?? "—"}
              </dd>
            </div>
            <div>
              <dt>Model tier</dt>
              <dd className="m-0 mt-0.5 uppercase">
                {data?.settings.model_tier ?? "—"}
              </dd>
            </div>
            <div>
              <dt>Locale</dt>
              <dd className="m-0 mt-0.5 uppercase">
                {data?.settings.locale ?? "—"}
              </dd>
            </div>
            <div>
              <dt>Streaming</dt>
              <dd className="m-0 mt-0.5">
                {capability?.streaming ? "On" : "Off"}
              </dd>
            </div>
            <div>
              <dt>Tool calling</dt>
              <dd className="m-0 mt-0.5">
                {capability?.tools ? "On" : "Off"}
              </dd>
            </div>
            <div>
              <dt>Context window</dt>
              <dd className="m-0 mt-0.5 tabular-nums">
                {capability?.max_context_tokens
                  ? `${capability.max_context_tokens.toLocaleString()} tokens`
                  : "—"}
              </dd>
            </div>
          </dl>
          {data && <ModelDetail status={data} />}
        </section>

        <section aria-label="Resource usage" className="flex flex-col gap-3">
          <h3 className="m-0 flex items-center gap-1.5 text-sm font-semibold">
            <Gauge aria-hidden="true" className="size-4" />
            Resource usage
          </h3>
          <div className="flex flex-col gap-1">
            <div className="flex items-center justify-between text-sm">
              <span className="flex items-center gap-1.5">
                <Cpu aria-hidden="true" className="size-4" />
                CPU
              </span>
              <span className="tabular-nums">
                {stats.data ? `${stats.data.cpu_percent}%` : "—"}
              </span>
            </div>
            <UsageBar
              value={stats.data?.cpu_percent ?? 0}
              label="CPU usage"
              color="bg-[var(--palette-orchid)]"
            />
          </div>
          <div className="flex flex-col gap-1">
            <div className="flex items-center justify-between text-sm">
              <span className="flex items-center gap-1.5">
                <MemoryStick aria-hidden="true" className="size-4" />
                Memory
              </span>
              <span className="tabular-nums">
                {stats.data
                  ? `${formatBytes(stats.data.memory_used_bytes)} / ${formatBytes(stats.data.memory_total_bytes)}`
                  : "—"}
              </span>
            </div>
            <div
              role="progressbar"
              aria-label="Memory used"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={memoryPercent}
              className="h-2 w-full overflow-hidden rounded-full bg-muted"
            >
              <div
                className="h-full rounded-full bg-[var(--palette-rose)]"
                style={{ inlineSize: `${memoryPercent}%` }}
              />
            </div>
            <p className="m-0 text-xs text-muted-foreground">
              Samples refresh every 5 seconds while this card is open.
            </p>
          </div>
        </section>

        <CloudProviderCard />
        <ActivityTimeline />
      </div>
    </section>
  );
}
