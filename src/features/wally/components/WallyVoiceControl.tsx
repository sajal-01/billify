// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useRef } from "react";
import { CircleAlert, Square, X } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { InputGroupButton } from "@/components/ui/input-group";
import type { VoiceIssue, VoiceStatus } from "../hooks/use-voice-input";

const BAR_COUNT = 28;
const MIDDLE = BAR_COUNT / 2;
const CENTER_Y = 10;

function VoiceWave({ analyser }: { analyser: AnalyserNode | null }) {
  const group = useRef<SVGGElement>(null);

  useEffect(() => {
    if (!analyser || !group.current) return;
    const bars = Array.from(group.current.children);
    const samples = new Uint8Array(analyser.fftSize);
    const heights = new Float32Array(BAR_COUNT).fill(1);
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

    function draw() {
      bars.forEach((bar, i) => {
        bar.setAttribute("y1", String(CENTER_Y - heights[i]));
        bar.setAttribute("y2", String(CENTER_Y + heights[i]));
      });
    }

    let phase = 0;
    const timer = window.setInterval(() => {
      if (reducedMotion.matches) {
        if (heights.some((height) => height !== 1)) {
          heights.fill(1);
          draw();
        }
        return;
      }
      analyser.getByteTimeDomainData(samples);
      let sum = 0;
      for (const sample of samples) sum += ((sample - 128) / 128) ** 2;
      const rms = Math.sqrt(sum / samples.length);
      const previous = heights[BAR_COUNT - 1];
      heights.copyWithin(0, 1);
      phase = (phase + Math.PI / 5) % (2 * Math.PI);
      const height = 1 + Math.min(7, rms * 40) * (0.65 + 0.35 * Math.sin(phase));
      heights[BAR_COUNT - 1] = previous * 0.35 + height * 0.65;
      draw();
    }, 50);
    return () => {
      window.clearInterval(timer);
      heights.fill(1);
      draw();
    };
  }, [analyser]);

  const middleX = MIDDLE * 4 + 2;
  return (
    <svg
      aria-hidden="true"
      viewBox={`0 0 ${BAR_COUNT * 4 + 4} 20`}
      className="h-5 w-28 min-w-0 shrink text-foreground"
      stroke="currentColor"
      strokeWidth="1.2"
      strokeLinecap="round"
    >
      <g ref={group}>
        {Array.from({ length: BAR_COUNT }, (_, i) => {
          const x = i * 4 + (i < MIDDLE ? 2 : 6);
          return (
            <line
              key={i}
              x1={x}
              x2={x}
              y1={9}
              y2={11}
              opacity={i < MIDDLE ? 0.72 : 0.35}
            />
          );
        })}
      </g>
      <line x1={middleX} x2={middleX} y1={3} y2={17} opacity={0.5} />
    </svg>
  );
}

export type WallyVoiceControlProps = {
  status: VoiceStatus;
  elapsedSeconds: number;
  analyser: AnalyserNode | null;
  onStop: () => void;
};

/** The active dictation pill. The parent owns the idle mic button. */
export function WallyVoiceControl({
  status,
  elapsedSeconds,
  analyser,
  onStop,
}: WallyVoiceControlProps) {
  if (
    status !== "starting" &&
    status !== "listening" &&
    status !== "stopping" &&
    status !== "installing"
  )
    return null;

  const minutes = Math.floor(elapsedSeconds / 60)
    .toString()
    .padStart(2, "0");
  const seconds = (elapsedSeconds % 60).toString().padStart(2, "0");
  const label =
    status === "starting"
      ? "Starting local dictation…"
      : status === "stopping"
        ? "Finishing dictation…"
        : status === "installing"
          ? "Downloading speech pack…"
          : "Listening on this device";
  const stopLabel =
    status === "starting" ? "Cancel dictation" : "Stop dictation";

  return (
    <div
      className="inline-flex min-w-0 items-center gap-2 rounded-full border bg-background py-0.5 pr-0.5 pl-2.5"
      dir="ltr"
    >
      <span
        role="status"
        className={
          status === "installing"
            ? "py-1 pr-2 text-xs text-muted-foreground"
            : "sr-only"
        }
      >
        {label}
      </span>
      {status !== "installing" && (
        <>
          <span
            role="timer"
            aria-label="Dictation elapsed time"
            className="shrink-0 text-xs text-muted-foreground tabular-nums"
          >
            {minutes}:{seconds}
          </span>
          <VoiceWave analyser={analyser} />
          <InputGroupButton
            type="button"
            size="icon-sm"
            variant="default"
            className="shrink-0 rounded-full"
            aria-label={stopLabel}
            title={stopLabel}
            onClick={onStop}
            disabled={status === "stopping"}
          >
            <Square aria-hidden="true" fill="currentColor" />
          </InputGroupButton>
        </>
      )}
    </div>
  );
}

export function WallyVoiceAlert({
  issue,
  onInstall,
  onOpenSettings,
  onDismiss,
  settingsError = false,
}: {
  issue: VoiceIssue | null;
  onInstall?: () => void;
  onOpenSettings?: () => void;
  onDismiss?: () => void;
  settingsError?: boolean;
}) {
  if (!issue) return null;
  const needsSettings = ["mic-denied", "mic-unavailable", "mic-missing"].includes(issue.code);
  return (
    <Alert
      variant={issue.code === "pack-needed" ? "default" : "destructive"}
      className={needsSettings ? "border-destructive/60 bg-destructive/10 pr-10" : "pr-10"}
    >
      <CircleAlert aria-hidden="true" />
      <AlertDescription>
        <span>{issue.code === "mic-denied" ? "Enable mic access to dictate" : issue.message}</span>
        {needsSettings && onOpenSettings && (
          <>
            {" — "}
            <button type="button" className="text-start font-medium text-destructive underline underline-offset-2 focus-visible:outline-2" onClick={onOpenSettings}>
              Open microphone settings
            </button>
          </>
        )}
        {settingsError && <p className="mt-1">Open your device’s privacy settings and allow microphone access manually.</p>}
      </AlertDescription>
      {onDismiss && (
        <Button type="button" size="icon-xs" variant="ghost" aria-label="Dismiss dictation message" onClick={onDismiss} className="absolute top-2 end-2">
          <X aria-hidden="true" />
        </Button>
      )}
      {issue.code === "pack-needed" && onInstall && (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="mt-1 justify-self-start"
          onClick={onInstall}
        >
          Download speech pack
        </Button>
      )}
    </Alert>
  );
}
