// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  AlertTriangle,
  CheckCircle2,
  Info,
  X,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { i18n as appI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import {
  isToastPosition,
  useToastStore,
  type ToastItem,
  type ToastPosition,
  type ToastSeverity,
} from "./toast-store";

const i18nProps = { i18n: appI18n };

const positionClasses: Record<ToastPosition, string> = {
  "top-center": "top-4 left-1/2 -translate-x-1/2 items-center",
  "bottom-center": "bottom-4 left-1/2 -translate-x-1/2 items-center",
  "top-left": "top-4 left-4 items-start",
  "bottom-left": "bottom-4 left-4 items-start",
  "top-right": "top-4 right-4 items-end",
  "bottom-right": "bottom-4 right-4 items-end",
};

const severityClasses: Record<ToastSeverity, string> = {
  info: "border-blue-600/40 bg-background text-foreground",
  success: "border-emerald-600/40 bg-background text-foreground",
  warning: "border-amber-600/50 bg-background text-foreground",
  error: "border-red-600/50 bg-background text-foreground",
};

const iconClasses: Record<ToastSeverity, string> = {
  info: "text-blue-700 dark:text-blue-300",
  success: "text-emerald-700 dark:text-emerald-300",
  warning: "text-amber-700 dark:text-amber-300",
  error: "text-red-700 dark:text-red-300",
};

const icons = {
  info: Info,
  success: CheckCircle2,
  warning: AlertTriangle,
  error: XCircle,
} satisfies Record<ToastSeverity, typeof Info>;

function ToastCard({ item }: { item: ToastItem }) {
  const { t } = useTranslation(undefined, i18nProps);
  const dismiss = useToastStore((state) => state.dismissToast);
  const timerRef = useRef<number | null>(null);
  const remainingRef = useRef<number | null>(item.durationMs);
  const startedAtRef = useRef(0);
  const pausedRef = useRef(false);
  const hoveredRef = useRef(false);
  const focusedRef = useRef(false);

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const schedule = useCallback(() => {
    if (item.durationMs === null) return;
    const remaining = remainingRef.current;
    if (remaining === null || remaining <= 0) {
      dismiss(item.id);
      return;
    }
    startedAtRef.current = Date.now();
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      dismiss(item.id);
    }, remaining);
  }, [dismiss, item.durationMs, item.id]);

  const pause = useCallback(() => {
    if (pausedRef.current) return;
    pausedRef.current = true;
    clearTimer();
    if (item.durationMs !== null && remainingRef.current !== null) {
      const elapsed = Date.now() - startedAtRef.current;
      remainingRef.current = Math.max(0, remainingRef.current - elapsed);
    }
  }, [clearTimer, item.durationMs]);

  const resume = useCallback(() => {
    if (!pausedRef.current) return;
    pausedRef.current = false;
    schedule();
  }, [schedule]);

  useEffect(() => {
    if (item.durationMs === null) return;
    schedule();
    return clearTimer;
  }, [clearTimer, item.durationMs, item.id, schedule]);

  const updatePause = useCallback(() => {
    if (hoveredRef.current || focusedRef.current) pause();
    else resume();
  }, [pause, resume]);

  const Icon = icons[item.severity];
  const isError = item.severity === "error";

  return (
    <div
      data-toast-id={item.id}
      data-severity={item.severity}
      role={isError ? "alert" : undefined}
      aria-live={isError ? "assertive" : undefined}
      aria-atomic={isError ? true : undefined}
      onMouseEnter={() => {
        hoveredRef.current = true;
        updatePause();
      }}
      onMouseLeave={() => {
        hoveredRef.current = false;
        updatePause();
      }}
      onFocusCapture={() => {
        focusedRef.current = true;
        updatePause();
      }}
      onBlurCapture={(event) => {
        if (
          event.relatedTarget instanceof Node &&
          event.currentTarget.contains(event.relatedTarget)
        ) {
          return;
        }
        focusedRef.current = false;
        updatePause();
      }}
      className={cn(
        "pointer-events-auto flex w-full items-start gap-2.5 rounded-xl border p-3 shadow-lg",
        "motion-safe:animate-in motion-safe:fade-in-0 motion-safe:zoom-in-95 motion-safe:duration-200",
        severityClasses[item.severity],
      )}
    >
      <Icon
        aria-hidden="true"
        className={cn("mt-0.5 size-4 shrink-0", iconClasses[item.severity])}
      />
      <div className="min-w-0 flex-1">
        <p className="m-0 text-sm font-semibold">{item.title}</p>
        {item.body && (
          <p className="m-0 mt-0.5 text-xs/relaxed text-muted-foreground">
            {item.body}
          </p>
        )}
        {item.action && (
          <button
            type="button"
            className="mt-2 inline-flex min-h-7 items-center rounded-md border border-border px-2 py-1 text-xs font-medium text-foreground hover:bg-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
            onClick={() => {
              item.action?.onClick();
              dismiss(item.id);
            }}
          >
            {item.action.label}
          </button>
        )}
      </div>
      <button
        type="button"
        aria-label={t("toasts.dismiss")}
        title={t("toasts.close")}
        className="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
        onClick={() => dismiss(item.id)}
      >
        <X aria-hidden="true" className="size-4" />
      </button>
    </div>
  );
}

/** Global toast layer, rendered once in the shell. */
export function ToastViewport() {
  const { t } = useTranslation(undefined, i18nProps);
  const toasts = useToastStore((state) => state.toasts);
  const position = useToastStore((state) => state.settings.toast_position);
  const resolvedPosition: ToastPosition = isToastPosition(position)
    ? position
    : "top-right";
  if (toasts.length === 0) return null;
  return (
    <div
      data-testid="toast-viewport"
      data-position={resolvedPosition}
      aria-label={t("toasts.region")}
      aria-live="polite"
      aria-atomic="false"
      className={cn(
        "pointer-events-none fixed z-[100] flex w-[min(24rem,calc(100vw-2rem))] flex-col gap-2",
        positionClasses[resolvedPosition],
      )}
    >
      {toasts.map((item) => (
        <ToastCard key={item.id} item={item} />
      ))}
    </div>
  );
}
