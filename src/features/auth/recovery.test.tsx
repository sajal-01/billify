// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { beforeEach, expect, it, vi } from "vitest";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

function mount(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

it("verifies all codes, pre-fills the username, and returns to sign-in after reset", async () => {
  const user = userEvent.setup();
  const codes =
    "1RTD3, 5552R,EWR45,HHH8H,AFFR4,354EF,5FF63,GRY23,56GC4,VBXMN,452K3,1249J";
  let attempts = 0;
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "get_auth_session") return { user: null, can_signup: false };
    if (name === "local_workspaces")
      return { active: 1, slots: [1], can_create: true };
    if (name === "auth_verify_recovery") {
      if (++attempts === 1) {
        throw {
          code: "AUTH_INVALID_RECOVERY",
          message: "Recovery codes did not match.",
        };
      }
      return { token: "verified", username: "old-owner" };
    }
    if (name === "auth_reset_with_recovery") return null;
    throw new Error(`Unexpected command: ${name}`);
  });
  const router = mount("/login");
  expect(await screen.findByRole("link", { name: "Recovery" })).toBeVisible();
  expect(screen.queryByText("Workspace 1")).not.toBeInTheDocument();
  await user.click(screen.getByRole("link", { name: "Recovery" }));
  expect(
    screen.getByRole("button", { name: "Recover my account" }),
  ).toBeDisabled();
  await user.type(screen.getByLabelText("Recovery codes"), codes);
  await user.click(screen.getByRole("button", { name: "Verify codes" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Recovery codes did not match.",
  );
  expect(
    screen.getByRole("button", { name: "Recover my account" }),
  ).toBeDisabled();
  await user.click(screen.getByRole("button", { name: "Verify codes" }));
  expect(await screen.findByText("Recovery codes verified.")).toBeVisible();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "auth_verify_recovery",
    { codes },
    undefined,
  );
  await user.click(screen.getByRole("button", { name: "Recover my account" }));
  const username = screen.getByLabelText("Username");
  expect(username).toHaveValue("old-owner");
  await user.clear(username);
  await user.type(username, "new-owner");
  await user.type(screen.getByLabelText("New password"), "new-password");
  await user.type(
    screen.getByLabelText("Confirm new password"),
    "new-password",
  );
  await user.click(screen.getByRole("button", { name: "Continue to sign in" }));
  expect(
    await screen.findByText(
      "Credentials saved. Sign in with your new details.",
    ),
  ).toBeVisible();
  expect(router.state.location.pathname).toBe("/login");
  expect(invoke).toHaveBeenCalledWith(
    "auth_reset_with_recovery",
    {
      token: "verified",
      input: { username: "new-owner", password: "new-password" },
    },
    undefined,
  );
});

it("keeps signup visible without allowing another public owner account", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "local_workspaces")
      return { active: 1, slots: [1, 2], can_create: true };
    if (command === "open_local_workspace") return null;
    return { user: null, can_signup: false };
  });
  mount("/login");
  await user.click(
    await screen.findByRole("link", { name: "Create new account" }),
  );
  expect(screen.getByText(/This workspace already has an owner/)).toBeVisible();
  const header = screen.getByRole("banner");
  expect(within(header).getByRole("img", { name: "Gintee" })).toBeVisible();
  expect(
    within(screen.getByRole("main")).queryByRole("img", { name: "Gintee" }),
  ).not.toBeInTheDocument();
  expect(screen.queryByLabelText("Username")).not.toBeInTheDocument();
  await user.click(screen.getByRole("link", { name: "Back to sign in" }));
  expect(
    screen.getByRole("heading", { name: "Sign in to Gintee" }),
  ).toBeVisible();
  const workspace = await screen.findByRole("combobox", {
    name: "Local workspace",
  });
  await user.selectOptions(workspace, "2");
  await user.click(screen.getByRole("button", { name: "Switch" }));
  expect(invoke).toHaveBeenCalledWith(
    "open_local_workspace",
    { slot: 2 },
    undefined,
  );
});

it("offers a new isolated workspace from signup when slots are available", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "local_workspaces")
      return { active: 1, slots: [1], can_create: true };
    if (command === "open_local_workspace") return null;
    return { user: null, can_signup: false };
  });
  mount("/signup");
  await user.click(
    await screen.findByRole("button", { name: "Create a new workspace" }),
  );
  expect(invoke).toHaveBeenCalledWith(
    "open_local_workspace",
    { slot: null },
    undefined,
  );
});

it("blocks the workspace for an existing user until saving succeeds", async () => {
  const user = userEvent.setup();
  const session = {
    user: { id: "owner-id", role: "owner", username: "owner" },
    can_signup: false,
  };
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "get_auth_session")
      return { ...session, recovery_required: true };
    if (name === "auth_prepare_recovery")
      return {
        id: "kit",
        codes: Array.from(
          { length: 12 },
          (_, i) => `CODE${i.toString(36).toUpperCase()}`,
        ),
      };
    if (name === "auth_save_recovery") return session;
    if (name === "get_setup_status") return { is_complete: false };
    if (name === "list_states") return [];
    return null;
  });
  mount("/setup");
  const download = await screen.findByRole("button", {
    name: "Download recovery codes",
  });
  expect(invoke).not.toHaveBeenCalledWith(
    "get_setup_status",
    undefined,
    undefined,
  );
  await user.click(download);
  expect(
    await screen.findByRole("heading", { name: "Business setup" }),
  ).toBeVisible();
});
