// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo } from "react";
import { create } from "zustand";
import type { NotificationSettings } from "@/types/generated/bindings";
import { pushPersistedNotification } from "./notification-state";

export type ToastSeverity = "info" | "success" | "warning" | "error";

export const toastPositions = [
  "top-center",
  "bottom-center",
  "top-left",
  "bottom-left",
  "top-right",
  "bottom-right",
] as const;
export type ToastPosition = (typeof toastPositions)[number];

export const DEFAULT_NOTIFICATION_SETTINGS: NotificationSettings = {
  toast_enabled: true,
  toast_position: "top-right",
};

export const TOAST_DURATIONS_MS: Record<ToastSeverity, number | null> = {
  info: 5_000,
  success: 4_000,
  warning: 8_000,
  error: null,
};

export const MAX_VISIBLE_TOASTS = 3;

export type ToastAction = {
  label: string;
  onClick: () => void;
};

export type ToastOptions = {
  severity?: ToastSeverity;
  title: string;
  body?: string;
  action?: ToastAction;
  /** Also render as an in-page banner that cannot be missed when toasts are off. */
  banner?: boolean;
  /** Mark an error as data-risk so it is also shown as an in-page banner. */
  dataRisk?: boolean;
  /** Persist to the Rust notification center. Defaults to true. */
  persist?: boolean;
  kind?: string;
  /** Optional allow-listed notification-center action. */
  notificationAction?: string | null;
};

export type ToastItem = {
  id: string;
  severity: ToastSeverity;
  title: string;
  body: string;
  action?: ToastAction;
  durationMs: number | null;
  createdAt: number;
};

export type BannerItem = {
  id: string;
  severity: ToastSeverity;
  title: string;
  body: string;
  createdAt: number;
  action?: ToastAction;
};

type ToastState = {
  toasts: ToastItem[];
  banners: BannerItem[];
  settings: NotificationSettings;
  setSettings: (settings: Partial<NotificationSettings>) => void;
  addToast: (input: ToastOptions & { severity: ToastSeverity }) => ToastItem;
  dismissToast: (id: string) => void;
  addBanner: (input: ToastOptions & { severity: ToastSeverity }) => BannerItem;
  dismissBanner: (id: string) => void;
  reset: () => void;
};

let toastSeq = 0;
function nextToastId(prefix: string): string {
  toastSeq += 1;
  return `${prefix}-${Date.now()}-${toastSeq}`;
}

export function isToastPosition(value: unknown): value is ToastPosition {
  return (
    typeof value === "string" &&
    (toastPositions as readonly string[]).includes(value)
  );
}

export function normalizeNotificationSettings(
  value: unknown,
): NotificationSettings {
  if (typeof value !== "object" || value === null) {
    return { ...DEFAULT_NOTIFICATION_SETTINGS };
  }
  const candidate = value as Partial<NotificationSettings>;
  return {
    toast_enabled:
      typeof candidate.toast_enabled === "boolean"
        ? candidate.toast_enabled
        : DEFAULT_NOTIFICATION_SETTINGS.toast_enabled,
    toast_position: isToastPosition(candidate.toast_position)
      ? candidate.toast_position
      : DEFAULT_NOTIFICATION_SETTINGS.toast_position,
  };
}

export const useToastStore = create<ToastState>()((set) => ({
  toasts: [],
  banners: [],
  settings: { ...DEFAULT_NOTIFICATION_SETTINGS },
  setSettings: (settings) =>
    set((state) => ({
      settings: normalizeNotificationSettings({
        ...state.settings,
        ...settings,
      }),
    })),
  addToast: (input) => {
    const severity = input.severity;
    const item: ToastItem = {
      id: nextToastId("toast"),
      severity,
      title: input.title,
      body: input.body ?? "",
      action: input.action,
      durationMs: TOAST_DURATIONS_MS[severity],
      createdAt: Date.now(),
    };
    set((state) => ({
      // Keep at most three visible; adding a fourth drops the oldest.
      toasts: [...state.toasts, item].slice(-MAX_VISIBLE_TOASTS),
    }));
    return item;
  },
  dismissToast: (id) =>
    set((state) => ({
      toasts: state.toasts.filter((item) => item.id !== id),
    })),
  addBanner: (input) => {
    const item: BannerItem = {
      id: nextToastId("banner"),
      severity: input.severity,
      title: input.title,
      body: input.body ?? "",
      createdAt: Date.now(),
      action: input.action,
    };
    set((state) => ({ banners: [...state.banners, item].slice(-3) }));
    return item;
  },
  dismissBanner: (id) =>
    set((state) => ({
      banners: state.banners.filter((item) => item.id !== id),
    })),
  reset: () =>
    set({
      toasts: [],
      banners: [],
      settings: { ...DEFAULT_NOTIFICATION_SETTINGS },
    }),
}));

export type ToastApi = {
  toast: (options: ToastOptions) => void;
  info: (options: Omit<ToastOptions, "severity">) => void;
  success: (options: Omit<ToastOptions, "severity">) => void;
  warning: (options: Omit<ToastOptions, "severity">) => void;
  error: (options: Omit<ToastOptions, "severity">) => void;
  dismiss: (id: string) => void;
};

/**
 * Toast API for the app. When toasts are turned off nothing appears on screen,
 * but the alert is still persisted to the notification center. Essential
 * notices and data-risk errors also go to the in-page banner store.
 */
export function useToast(): ToastApi {
  return useMemo<ToastApi>(() => {
    const show = (options: ToastOptions & { severity: ToastSeverity }) => {
      const { settings, addToast, addBanner } = useToastStore.getState();
      const shouldBanner =
        options.banner === true ||
        (options.severity === "error" && options.dataRisk === true);
      if (shouldBanner) addBanner(options);
      if (settings.toast_enabled) addToast(options);
      if (options.persist !== false) {
        void pushPersistedNotification({
          kind: options.kind ?? "toast",
          severity: options.severity,
          title: options.title,
          body: options.body ?? "",
          dedupe_key: null,
          action: options.notificationAction ?? null,
        });
      }
    };
    const toast = (options: ToastOptions) =>
      show({ ...options, severity: options.severity ?? "info" });
    return {
      toast,
      info: (options) => show({ ...options, severity: "info" }),
      success: (options) => show({ ...options, severity: "success" }),
      warning: (options) => show({ ...options, severity: "warning" }),
      error: (options) => show({ ...options, severity: "error" }),
      dismiss: (id) => useToastStore.getState().dismissToast(id),
    };
  }, []);
}
