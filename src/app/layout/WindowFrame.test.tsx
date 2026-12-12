// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { isTauri } from "@tauri-apps/api/core";
import { afterEach, describe, expect, it, vi } from "vitest";
import { WindowFrame } from "./WindowFrame";

const appWindow = vi.hoisted(() => ({
  isMaximized: vi.fn<() => Promise<boolean>>(),
  minimize: vi.fn<() => Promise<void>>(),
  toggleMaximize: vi.fn<() => Promise<void>>(),
  close: vi.fn<() => Promise<void>>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => appWindow,
}));

afterEach(() => vi.restoreAllMocks());

describe("WindowFrame", () => {
  it("only shows custom Windows controls in the desktop app", () => {
    const userAgent = vi
      .spyOn(navigator, "userAgent", "get")
      .mockReturnValue("Windows NT 10.0");
    vi.mocked(isTauri).mockReturnValue(false);
    const { rerender } = render(<WindowFrame>Page content</WindowFrame>);
    expect(screen.getByText("Page content")).toBeVisible();
    expect(
      screen.queryByRole("group", { name: "Window controls" }),
    ).not.toBeInTheDocument();

    vi.mocked(isTauri).mockReturnValue(true);
    userAgent.mockReturnValue("Macintosh");
    rerender(<WindowFrame>Page content</WindowFrame>);
    expect(
      screen.queryByRole("group", { name: "Window controls" }),
    ).not.toBeInTheDocument();
  });

  it("wires minimize, maximize, restore and close to the Windows main window", async () => {
    const user = userEvent.setup();
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Windows NT 10.0");
    vi.mocked(isTauri).mockReturnValue(true);
    appWindow.isMaximized.mockResolvedValue(false);
    appWindow.minimize.mockResolvedValue(undefined);
    appWindow.close.mockResolvedValue(undefined);
    let maximized = false;
    appWindow.toggleMaximize.mockImplementation(async () => {
      maximized = !maximized;
      appWindow.isMaximized.mockResolvedValue(maximized);
      fireEvent(window, new Event("resize"));
    });

    const { container } = render(<WindowFrame>Page content</WindowFrame>);
    expect(
      container.querySelector("[data-tauri-drag-region]"),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Minimize window" }));
    expect(appWindow.minimize).toHaveBeenCalledOnce();
    await user.click(screen.getByRole("button", { name: "Maximize window" }));
    const restore = await screen.findByRole("button", {
      name: "Restore window",
    });
    await user.click(restore);
    expect(appWindow.toggleMaximize).toHaveBeenCalledTimes(2);
    expect(
      await screen.findByRole("button", { name: "Maximize window" }),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Close window" }));
    expect(appWindow.close).toHaveBeenCalledOnce();
  });
});
