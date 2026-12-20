// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter } from "react-router";
import { expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { toTranscriptEntry } from "../lib/transcript";
import { WallyMessage, type ApprovalState } from "./WallyMessage";

it("asks for an explicit decision and prevents approval of a stale request", async () => {
  const user = userEvent.setup();
  const onApprove = vi.fn();
  const onReject = vi.fn();
  const entry = toTranscriptEntry(
    "assistant",
    "assistant",
    [
      {
        type: "approval_ref",
        approval_id: "approval-1",
        action_key: "sales.invoice.issue",
        status: "pending",
        summary: "Issue invoice INV-1",
      },
    ],
    "",
  );
  const approval: ApprovalState = {
    id: "approval-1",
    action_key: "sales.invoice.issue",
    state: "pending",
    effect_text: "Issue invoice INV-1",
    stale: false,
    record_type: null,
    record_id: null,
    record_version: null,
  };
  const view = (stale: boolean) => (
    <I18nextProvider i18n={i18n}>
      <MemoryRouter>
        <WallyMessage
          entry={entry}
          streaming={false}
          approvals={{ "approval-1": { ...approval, stale } }}
          onApprove={onApprove}
          onReject={onReject}
        />
      </MemoryRouter>
    </I18nextProvider>
  );
  const { rerender } = render(view(false));
  expect(screen.getByRole("group", { name: "Approval needed" })).toBeVisible();
  expect(screen.getByText("Issue invoice INV-1")).toBeVisible();
  expect(onApprove).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Approve" }));
  expect(onApprove).toHaveBeenCalledExactlyOnceWith("approval-1");
  rerender(view(true));
  expect(screen.getByRole("button", { name: "Approve" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: /deny|reject/i }));
  expect(onReject).toHaveBeenCalledExactlyOnceWith("approval-1");
});
