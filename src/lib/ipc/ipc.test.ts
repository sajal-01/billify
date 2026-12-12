// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it, vi } from "vitest";
import { renderHook, waitFor } from "@testing-library/react";
import { createElement, type PropsWithChildren } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { commands } from "@/types/generated/bindings";
import {
  appQueryKeys,
  IpcError,
  unwrapCommand,
  useAppInfo,
  useDbHealth,
} from "./index";

vi.mock("@/types/generated/bindings", () => ({
  commands: { appInfo: vi.fn(), dbHealth: vi.fn() },
}));

describe("typed IPC", () => {
  it("unwraps success without converting values", async () => {
    const data = { amount: "9007199254740993.01" };
    await expect(
      unwrapCommand(Promise.resolve({ status: "ok", data })),
    ).resolves.toBe(data);
  });

  it("throws typed command errors with field details", async () => {
    const error = {
      code: "VALIDATION",
      message: "Check input",
      fields: { amount: "Invalid decimal" },
    };
    await expect(
      unwrapCommand(Promise.resolve({ status: "error", error })),
    ).rejects.toMatchObject({ name: "IpcError", ...error });
  });

  it("does not expose transport failure internals", async () => {
    const result = unwrapCommand(Promise.reject(new Error("private path/SQL")));
    await expect(result).rejects.toBeInstanceOf(IpcError);
    await expect(result).rejects.toMatchObject({ code: "IPC_UNAVAILABLE" });
    await expect(result).rejects.not.toThrow("private path/SQL");
  });

  it("fetches device metadata and health under distinct application keys", async () => {
    const info = {
      name: "my-app",
      version: "0.1.0",
      schema_version: 1,
      device_id: "device-id",
      platform: "windows",
      architecture: "x86_64",
      sqlite_version: "3.46.0",
      database_size_bytes: "4096",
      app_binary_size_bytes: "1048576",
    };
    vi.mocked(commands.appInfo).mockResolvedValue({ status: "ok", data: info });
    vi.mocked(commands.dbHealth).mockResolvedValue({
      status: "ok",
      data: { healthy: true },
    });
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const wrapper = ({ children }: PropsWithChildren) =>
      createElement(QueryClientProvider, { client }, children);
    const { result, unmount } = renderHook(
      () => ({ info: useAppInfo(), health: useDbHealth() }),
      { wrapper },
    );
    await waitFor(() =>
      expect(
        result.current.info.isSuccess && result.current.health.isSuccess,
      ).toBe(true),
    );
    expect(client.getQueryData(appQueryKeys.info())).toEqual(info);
    expect(client.getQueryData(appQueryKeys.health())).toEqual({
      healthy: true,
    });
    unmount();
    client.clear();
  });
});
