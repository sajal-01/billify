// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import type { ScheduledJob } from "@/types/generated/bindings";
import {
  automationError,
  useAutomationActivity,
  useAutomationChange,
  useAutomationSession,
  useAutomationStatus,
} from "./automation-controls";

const jobKinds = [
  { value: "check_updates", label: "Check for updates" },
  { value: "prune_activity", label: "Clean up old activity" },
] as const;
const defaultJobId = "updates";
const activityActions = new Map([
  ["set_online", "Change network access"],
  ["save_job", "Save schedule"],
  ["delete_job", "Remove schedule"],
  ["check_updates", "Check for updates"],
  ["prune_activity", "Clean up old activity"],
]);
const minInterval = 15;
const maxInterval = 10_080;
const sevenDaysMs = 7 * 24 * 60 * 60 * 1_000;
const dateTime = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

function Timestamp({
  value,
  fallback,
}: {
  value: string | null | undefined;
  fallback: string;
}) {
  const date = value ? new Date(value) : null;
  if (!date || Number.isNaN(date.getTime())) return <>{fallback}</>;
  return <time dateTime={date.toISOString()}>{dateTime.format(date)}</time>;
}

function IntervalField({
  value,
  setValue,
  disabled,
}: {
  value: string;
  setValue: (value: string) => void;
  disabled: boolean;
}) {
  const id = useId();
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>Interval (minutes)</Label>
      <Input
        id={id}
        className="w-32"
        type="number"
        min={minInterval}
        max={maxInterval}
        step={1}
        required
        disabled={disabled}
        value={value}
        aria-describedby={`${id}-hint`}
        onChange={(event) => setValue(event.target.value)}
      />
      <span id={`${id}-hint`} className="text-xs text-muted-foreground">
        15–10,080 minutes
      </span>
    </div>
  );
}

function validInterval(value: number) {
  return (
    Number.isInteger(value) && value >= minInterval && value <= maxInterval
  );
}

function ScheduleRow({
  job,
  isOwner,
  unavailable,
}: {
  job: ScheduledJob;
  isOwner: boolean;
  unavailable: boolean;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const change = useAutomationChange();
  const kind = jobKinds.find(({ value }) => value === job.kind);
  const isDefault = job.id === defaultJobId;
  const label = kind?.label ?? "Unsupported schedule";
  const disabled = unavailable || change.busy;
  const minutes = Number(draft ?? job.interval_minutes);
  const toggleId = useId();

  function saveInterval(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (
      disabled ||
      !isOwner ||
      !kind ||
      !validInterval(minutes) ||
      minutes === job.interval_minutes
    )
      return;
    change.mutate(
      {
        type: "save",
        input: {
          id: job.id,
          kind: kind.value,
          interval_minutes: minutes,
          enabled: job.enabled,
        },
      },
      { onSuccess: () => setDraft(null) },
    );
  }

  return (
    <li className="flex flex-col gap-3 rounded-lg border border-border p-3">
      <div className="flex flex-wrap items-center gap-2">
        <h4 className="m-0 text-sm font-medium">{label}</h4>
        <Badge variant="secondary">{job.enabled ? "Enabled" : "Paused"}</Badge>
        {isDefault && <Badge variant="outline">System default</Badge>}
      </div>
      <dl className="m-0 grid gap-2 text-sm sm:grid-cols-3">
        <div>
          <dt className="text-muted-foreground">Runs every</dt>
          <dd className="m-0">{job.interval_minutes.toLocaleString()} min</dd>
        </div>
        <div>
          <dt className="text-muted-foreground">Last run</dt>
          <dd className="m-0">
            <Timestamp value={job.last_run_at} fallback="Never" />
          </dd>
        </div>
        <div>
          <dt className="text-muted-foreground">Next run</dt>
          <dd className="m-0">
            <Timestamp value={job.next_run_at} fallback="Not scheduled" />
          </dd>
        </div>
      </dl>
      {isOwner && kind && (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <Switch
              checked={job.enabled}
              disabled={disabled}
              aria-labelledby={toggleId}
              onCheckedChange={(enabled) =>
                change.mutate({
                  type: "save",
                  input: {
                    id: job.id,
                    kind: kind.value,
                    interval_minutes: job.interval_minutes,
                    enabled,
                  },
                })
              }
            />
            <span id={toggleId} className="text-sm">
              Enable schedule: {label}
            </span>
          </div>
          <form
            className="flex flex-wrap items-start gap-2"
            aria-label={`Edit ${label} interval`}
            onSubmit={saveInterval}
          >
            <IntervalField
              value={draft ?? String(job.interval_minutes)}
              setValue={setDraft}
              disabled={disabled}
            />
            <Button
              className="mt-5"
              type="submit"
              variant="outline"
              size="sm"
              disabled={disabled || minutes === job.interval_minutes}
            >
              Save interval
            </Button>
            {!isDefault && (
              <Button
                className="mt-5"
                type="button"
                variant="ghost"
                size="sm"
                disabled={disabled}
                onClick={() => change.mutate({ type: "delete", id: job.id })}
              >
                Remove schedule
              </Button>
            )}
          </form>
        </>
      )}
      {change.isPending && (
        <p role="status" className="m-0 text-sm text-muted-foreground">
          Updating schedule…
        </p>
      )}
      {change.isError && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {automationError(
            change.error,
            "Couldn’t change this schedule. Try again.",
          )}
        </p>
      )}
    </li>
  );
}

function AddSchedule({ unavailable }: { unavailable: boolean }) {
  const [kind, setKind] =
    useState<(typeof jobKinds)[number]["value"]>("check_updates");
  const [interval, setInterval] = useState("1440");
  const kindId = useId();
  const change = useAutomationChange();
  const disabled = unavailable || change.busy;

  function addSchedule(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const minutes = Number(interval);
    if (disabled || !validInterval(minutes)) return;
    change.mutate({
      type: "save",
      input: { id: null, kind, interval_minutes: minutes, enabled: false },
    });
  }

  return (
    <form
      className="flex flex-col gap-2"
      aria-label="Add a schedule"
      onSubmit={addSchedule}
    >
      <div className="flex flex-wrap items-start gap-3">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={kindId}>Job type</Label>
          <select
            id={kindId}
            className="h-8 rounded-lg border border-input bg-background px-2 text-sm focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
            disabled={disabled}
            value={kind}
            onChange={(event) => {
              const option = jobKinds.find(
                ({ value }) => value === event.target.value,
              );
              if (option) setKind(option.value);
            }}
          >
            {jobKinds.map(({ value, label }) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </div>
        <IntervalField
          value={interval}
          setValue={setInterval}
          disabled={disabled}
        />
        <Button
          className="mt-5"
          type="submit"
          variant="outline"
          size="sm"
          disabled={disabled}
        >
          {change.isPending ? "Adding…" : "Add schedule"}
        </Button>
      </div>
      <p className="m-0 text-sm text-muted-foreground">
        New schedules start paused.
      </p>
      {change.isError && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {automationError(
            change.error,
            "Couldn’t add the schedule. Try again.",
          )}
        </p>
      )}
    </form>
  );
}

function Activity() {
  const activity = useAutomationActivity(true);
  const cutoff = activity.dataUpdatedAt - sevenDaysMs;
  const entries = (activity.data ?? [])
    .map((entry) => ({ entry, timestamp: Date.parse(entry.at) }))
    .filter(({ timestamp }) => timestamp >= cutoff)
    .sort((left, right) => right.timestamp - left.timestamp);

  return (
    <section
      className="flex flex-col gap-3"
      aria-labelledby="automation-activity-heading"
    >
      <div>
        <h3 id="automation-activity-heading" className="m-0">
          Operational activity
        </h3>
        <p className="m-0 text-sm text-muted-foreground">
          The last 7 days of Billify automation activity.
        </p>
      </div>
      {activity.isPending && (
        <p role="status" className="m-0 text-sm text-muted-foreground">
          Loading activity…
        </p>
      )}
      {activity.isError && (
        <div className="flex flex-col items-start gap-2">
          <p role="alert" className="m-0 text-sm text-destructive">
            {automationError(
              activity.error,
              "Couldn’t load operational activity.",
            )}
          </p>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void activity.refetch()}
          >
            Retry activity
          </Button>
        </div>
      )}
      {activity.isSuccess && entries.length === 0 && (
        <p className="m-0 text-sm text-muted-foreground">
          No operational activity in the last 7 days.
        </p>
      )}
      {entries.length > 0 && (
        <ul className="m-0 list-none divide-y divide-border border-y border-border p-0 text-sm">
          {entries.map(({ entry }) => (
            <li
              key={entry.id}
              className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2 wrap-anywhere"
            >
              <div>
                <p className="m-0 font-medium">
                  {activityActions.get(entry.action) ?? entry.action}
                </p>
                <p className="m-0 text-muted-foreground">
                  {entry.actor}: {entry.outcome.replace(/_/g, " ")}
                </p>
              </div>
              <span className="text-muted-foreground">
                <Timestamp value={entry.at} fallback="Time unavailable" />
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function AutomationSettings() {
  const { signedIn, isOwner } = useAutomationSession();
  const status = useAutomationStatus(signedIn);

  if (!signedIn) return null;

  return (
    <div className="flex flex-col gap-4">
      <Separator />
      <section
        className="flex flex-col gap-3"
        aria-labelledby="automation-schedules-heading"
      >
        <div>
          <h3 id="automation-schedules-heading" className="m-0">
            Schedules
          </h3>
          <p className="m-0 text-sm text-muted-foreground">
            Scheduled jobs run only while Billify is open. Automatic update
            checks are opt-in and need Billify network access, which you can
            manage from the Wi-Fi button in the header.
          </p>
        </div>
        {!isOwner && (
          <p className="m-0 text-sm text-muted-foreground">
            Only the shop owner can change schedules.
          </p>
        )}
        {status.isPending && (
          <p role="status" className="m-0 text-sm text-muted-foreground">
            Loading schedules…
          </p>
        )}
        {status.isError && (
          <div className="flex flex-col items-start gap-2">
            <p role="alert" className="m-0 text-sm text-destructive">
              {automationError(status.error, "Couldn’t load schedules.")}
            </p>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void status.refetch()}
            >
              Retry schedules
            </Button>
          </div>
        )}
        {status.data && (
          <>
            <p className="m-0 text-sm text-muted-foreground">
              App started:{" "}
              <Timestamp
                value={status.data.launched_at}
                fallback="Unavailable"
              />
            </p>
            {status.data.jobs.length === 0 ? (
              <p className="m-0 text-sm text-muted-foreground">
                No schedules yet.
              </p>
            ) : (
              <ul className="m-0 flex list-none flex-col gap-2 p-0">
                {status.data.jobs.map((job) => (
                  <ScheduleRow
                    key={job.id}
                    job={job}
                    isOwner={isOwner}
                    unavailable={status.isError}
                  />
                ))}
              </ul>
            )}
            {isOwner && <AddSchedule unavailable={status.isError} />}
          </>
        )}
      </section>
      <Separator />
      <Activity />
    </div>
  );
}
