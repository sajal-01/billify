// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ToastViewport } from "./ToastViewport";
import {
  toastPositions,
  useToast,
  useToastStore,
  type ToastSeverity,
} from "./toast-store";
import { useNotificationState } from "./notification-state";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const positionClass: Record<(typeof toastPositions)[number], string> = {
  "top-center": "top-4",
  "bottom-center": "bottom-4",
  "top-left": "left-4",
  "bottom-left": "left-4",
  "top-right": "right-4",
  "bottom-right": "right-4",
};

const pushed: unknown[] = [];

beforeEach(() => {
  pushed.length = 0;
  vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
    if (command === "notifications_push") {
      const input = (args as { input: Record<string, unknown> }).input;
      const dto = {
        id: "n-1",
        kind: String(input.kind),
        severity: input.severity,
        title: input.title,
        body: input.body,
        created: new Date().toISOString(),
        read: false,
        dismissed: false,
        dedupe_key: null,
        action: null,
      };
      pushed.unshift(dto);
      return dto;
    }
    if (command === "notifications_list") return pushed;
    return null;
  });
  useToastStore.getState().reset();
  useNotificationState.setState({ persisted: [] });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("toast positions", () => {
  it("renders at all six positions", () => {
    for (const position of toastPositions) {
      useToastStore.setState({
        settings: { toast_enabled: true, toast_position: position },
        toasts: [],
      });
      useToastStore.getState().addToast({
        severity: "info",
        title: `Position ${position}`,
      });
      const view = render(<ToastViewport />);
      const viewport = screen.getByTestId("toast-viewport");
      expect(viewport).toHaveAttribute("data-position", position);
      expect(viewport.className).toContain(positionClass[position]);
      expect(screen.getByText(`Position ${position}`)).toBeVisible();
      view.unmount();
    }
  });
});

describe("toast API", () => {
  it("persists to the notification center when toasts are disabled", async () => {
    useToastStore.getState().setSettings({ toast_enabled: false });
    const { result } = renderHook(() => useToast());
    act(() => {
      result.current.warning({ title: "Quiet alert", body: "Saved in center" });
    });
    expect(useToastStore.getState().toasts).toHaveLength(0);
    const view = render(<ToastViewport />);
    expect(view.container).toBeEmptyDOMElement();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "notifications_push",
        {
          input: {
            kind: "toast",
            severity: "warning",
            title: "Quiet alert",
            body: "Saved in center",
            dedupe_key: null,
            action: null,
          },
          caller: null,
        },
        undefined,
      ),
    );
    expect(useNotificationState.getState().persisted).toHaveLength(1);
  });

  it("keeps at most three visible toasts and drops the oldest", () => {
    for (let index = 1; index <= 4; index += 1) {
      useToastStore.getState().addToast({
        severity: "info",
        title: `Toast ${index}`,
      });
    }
    render(<ToastViewport />);
    expect(
      document.querySelectorAll("[data-toast-id]"),
    ).toHaveLength(3);
    expect(screen.queryByText("Toast 1")).not.toBeInTheDocument();
    expect(screen.getByText("Toast 4")).toBeVisible();
  });

  it("closes with the close button and runs an action button", () => {
    const onClick = vi.fn();
    useToastStore.getState().addToast({
      severity: "info",
      title: "With action",
      action: { label: "Open settings", onClick },
    });
    useToastStore.getState().addToast({ severity: "info", title: "Closable" });
    render(<ToastViewport />);
    fireEvent.click(screen.getByRole("button", { name: "Open settings" }));
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("With action")).not.toBeInTheDocument();

    const closeButtons = screen.getAllByRole("button", {
      name: "Dismiss notification",
    });
    fireEvent.click(closeButtons[0]!);
    expect(screen.queryByText("Closable")).not.toBeInTheDocument();
  });

  it("uses polite aria-live for normal toasts and alert/assertive for errors", () => {
    useToastStore.getState().addToast({ severity: "info", title: "Info toast" });
    useToastStore.getState().addToast({
      severity: "error",
      title: "Error toast",
      body: "Something failed",
    });
    render(<ToastViewport />);
    const viewport = screen.getByTestId("toast-viewport");
    expect(viewport).toHaveAttribute("aria-live", "polite");
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Error toast");
    expect(alert).toHaveAttribute("aria-live", "assertive");
    expect(screen.getByText("Info toast")).toBeVisible();
  });

  it("uses reduced-motion-safe animations and no autofocus", () => {
    useToastStore.getState().addToast({ severity: "info", title: "Animated" });
    render(
      <>
        <button type="button">Before</button>
        <ToastViewport />
      </>,
    );
    const card = document.querySelector("[data-toast-id]");
    expect(card?.className).toContain("motion-safe:animate-in");
    expect(
      screen.getByRole("button", { name: "Dismiss notification" }),
    ).not.toHaveFocus();
  });
});

describe("toast timing", () => {
  const timings: Array<[ToastSeverity, number | null]> = [
    ["info", 5_000],
    ["success", 4_000],
    ["warning", 8_000],
    ["error", null],
  ];

  it.each(timings)(
    "%s toasts auto-dismiss after %s ms",
    (severity, duration) => {
      vi.useFakeTimers();
      useToastStore.getState().addToast({ severity, title: "Timed" });
      render(<ToastViewport />);
      if (duration === null) {
        act(() => {
          vi.advanceTimersByTime(60_000);
        });
        expect(screen.getByText("Timed")).toBeVisible();
        return;
      }
      act(() => {
        vi.advanceTimersByTime(duration - 1);
      });
      expect(screen.getByText("Timed")).toBeVisible();
      act(() => {
        vi.advanceTimersByTime(1);
      });
      expect(screen.queryByText("Timed")).not.toBeInTheDocument();
    },
  );

  it("pauses auto-dismiss on hover and resumes on mouse leave", () => {
    vi.useFakeTimers();
    useToastStore.getState().addToast({ severity: "info", title: "Hover me" });
    render(<ToastViewport />);
    const card = document.querySelector("[data-toast-id]")!;
    act(() => {
      vi.advanceTimersByTime(2_000);
    });
    fireEvent.mouseEnter(card);
    act(() => {
      vi.advanceTimersByTime(20_000);
    });
    expect(screen.getByText("Hover me")).toBeVisible();
    fireEvent.mouseLeave(card);
    act(() => {
      vi.advanceTimersByTime(2_999);
    });
    expect(screen.getByText("Hover me")).toBeVisible();
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(screen.queryByText("Hover me")).not.toBeInTheDocument();
  });

  it("pauses auto-dismiss while focus is inside and resumes on focus out", () => {
    vi.useFakeTimers();
    useToastStore.getState().addToast({ severity: "success", title: "Focus me" });
    render(<ToastViewport />);
    const close = screen.getByRole("button", { name: "Dismiss notification" });
    act(() => {
      close.focus();
    });
    act(() => {
      vi.advanceTimersByTime(20_000);
    });
    expect(screen.getByText("Focus me")).toBeVisible();
    act(() => {
      close.blur();
    });
    act(() => {
      vi.advanceTimersByTime(4_000);
    });
    expect(screen.queryByText("Focus me")).not.toBeInTheDocument();
  });
});
