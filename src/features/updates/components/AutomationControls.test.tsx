// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AutomationSettings } from "./AutomationSettings";
import { ConnectivityButton } from "./ConnectivityButton";

const mocks = vi.hoisted(() => ({
  session: vi.fn(),
  status: vi.fn(),
  setOnline: vi.fn(),
  saveJob: vi.fn(),
  deleteJob: vi.fn(),
  activity: vi.fn(),
}));

vi.mock("@/features/auth/auth-api", () => ({ useAuthSession: mocks.session }));
vi.mock("@/types/generated/bindings", () => ({
  commands: {
    automationStatus: mocks.status,
    automationSetOnline: mocks.setOnline,
    automationSaveJob: mocks.saveJob,
    automationDeleteJob: mocks.deleteJob,
    automationActivity: mocks.activity,
  },
}));

const defaultJob = {
  id: "updates",
  kind: "check_updates",
  interval_minutes: 1440,
  enabled: false,
  last_run_at: null,
  next_run_at: null,
};
const status = {
  online: false,
  connectivity: "disabled",
  launched_at: "2026-12-19T09:00:00Z",
  jobs: [defaultJob],
};
const ok = <T,>(data: T) => ({ status: "ok", data });

function renderControls() {
  const client = new QueryClient();
  render(
    <QueryClientProvider client={client}>
      <ConnectivityButton />
      <AutomationSettings />
    </QueryClientProvider>,
  );
  return userEvent.setup();
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.session.mockReturnValue({ data: { user: { role: "owner" } } });
  mocks.status.mockResolvedValue(ok(status));
  mocks.activity.mockResolvedValue(ok([]));
});

describe("automation controls", () => {
  it("shares status and changes network access only when the owner opts in", async () => {
    mocks.setOnline.mockResolvedValue(
      ok({ ...status, online: true, connectivity: "connected" }),
    );
    const user = renderControls();
    await user.click(
      await screen.findByRole("button", {
        name: "Billify connectivity: Offline",
      }),
    );
    const toggle = screen.getByRole("switch", { name: "Allow network access" });
    expect(toggle).not.toBeChecked();
    expect(mocks.status).toHaveBeenCalledTimes(1);
    expect(mocks.setOnline).not.toHaveBeenCalled();
    await user.click(toggle);
    await screen.findByRole("button", {
      name: "Billify connectivity: Online",
    });
    expect(toggle).toBeChecked();
    expect(mocks.setOnline).toHaveBeenCalledWith(true);
  });

  it("gives non-owners read-only access", async () => {
    mocks.session.mockReturnValue({ data: { user: { role: "cashier" } } });
    const user = renderControls();
    await user.click(
      await screen.findByRole("button", {
        name: "Billify connectivity: Offline",
      }),
    );
    const toggle = screen.getByRole("switch", { name: "Allow network access" });
    expect(toggle).toHaveAttribute("aria-disabled", "true");
    await user.click(toggle);
    expect(mocks.setOnline).not.toHaveBeenCalled();
    expect(await screen.findByText("System default")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Add schedule" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("switch", { name: /^Enable schedule/ }),
    ).not.toBeInTheDocument();
  });

  it("adds a paused schedule, protects the default, and shows backend errors", async () => {
    const pruneJob = {
      ...defaultJob,
      id: "prune",
      kind: "prune_activity",
      interval_minutes: 15,
    };
    mocks.saveJob.mockResolvedValue(
      ok({ ...status, jobs: [defaultJob, pruneJob] }),
    );
    mocks.deleteJob.mockResolvedValue({
      status: "error",
      error: { code: "SCHEDULE_IN_USE", message: "This schedule is in use." },
    });
    const user = renderControls();
    const form = within(
      await screen.findByRole("form", { name: "Add a schedule" }),
    );
    const interval = form.getByRole("spinbutton", {
      name: "Interval (minutes)",
    });
    await user.selectOptions(
      form.getByRole("combobox", { name: "Job type" }),
      "prune_activity",
    );
    await user.clear(interval);
    await user.type(interval, "14");
    await user.click(form.getByRole("button", { name: "Add schedule" }));
    expect(interval).toBeInvalid();
    expect(mocks.saveJob).not.toHaveBeenCalled();
    await user.clear(interval);
    await user.type(interval, "15");
    await user.click(form.getByRole("button", { name: "Add schedule" }));
    await waitFor(() =>
      expect(mocks.saveJob).toHaveBeenCalledWith({
        id: null,
        kind: "prune_activity",
        interval_minutes: 15,
        enabled: false,
      }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Remove schedule" }),
    );
    expect(mocks.deleteJob).toHaveBeenCalledWith("prune");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This schedule is in use.",
    );
  });

  it("edits the interval without opting in, then explicitly enables the default job", async () => {
    const edited = { ...defaultJob, interval_minutes: 10080 };
    mocks.saveJob
      .mockResolvedValueOnce(ok({ ...status, jobs: [edited] }))
      .mockResolvedValueOnce(
        ok({ ...status, jobs: [{ ...edited, enabled: true }] }),
      );
    const user = renderControls();
    const form = within(
      await screen.findByRole("form", {
        name: "Edit Check for updates interval",
      }),
    );
    const interval = form.getByRole("spinbutton", {
      name: "Interval (minutes)",
    });
    await user.clear(interval);
    await user.type(interval, "10080");
    await user.click(form.getByRole("button", { name: "Save interval" }));
    await waitFor(() =>
      expect(
        form.getByRole("button", { name: "Save interval" }),
      ).toBeDisabled(),
    );
    expect(mocks.saveJob).toHaveBeenNthCalledWith(1, {
      id: "updates",
      kind: "check_updates",
      interval_minutes: 10080,
      enabled: false,
    });
    const toggle = screen.getByRole("switch", {
      name: "Enable schedule: Check for updates",
    });
    await waitFor(() =>
      expect(toggle).not.toHaveAttribute("aria-disabled", "true"),
    );
    await user.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    expect(mocks.saveJob).toHaveBeenNthCalledWith(2, {
      id: "updates",
      kind: "check_updates",
      interval_minutes: 10080,
      enabled: true,
    });
  });

  it("lists only activity from the last seven days, newest first", async () => {
    const day = 86_400_000;
    const entry = (daysAgo: number, action: string) => ({
      id: action,
      at: new Date(Date.now() - daysAgo * day).toISOString(),
      actor: "scheduler",
      action,
      outcome: "ok",
    });
    mocks.activity.mockResolvedValue(
      ok([entry(2, "First run"), entry(8, "Old run"), entry(1, "Latest run")]),
    );
    renderControls();
    const region = within(
      screen.getByRole("region", { name: "Operational activity" }),
    );
    const entries = await region.findAllByRole("listitem");
    expect(entries[0]).toHaveTextContent("Latest run");
    expect(entries[1]).toHaveTextContent("First run");
    expect(region.queryByText("Old run")).not.toBeInTheDocument();
  });
});
