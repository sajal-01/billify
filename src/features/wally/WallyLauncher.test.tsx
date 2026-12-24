// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { Link, MemoryRouter, Route, Routes, useLocation } from "react-router";
import { expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { WallyLauncher } from "./WallyLauncher";

vi.mock("@/features/wally/components/WallyPanel", () => ({
  WallyPanel: ({
    onConversationSelected,
  }: {
    onConversationSelected: (id: string) => void;
  }) => (
    <>
      <textarea aria-label="Chat message" />
      <button onClick={() => onConversationSelected("older-chat")}>
        Select older chat
      </button>
    </>
  ),
}));

function FullView() {
  const { search } = useLocation();
  return (
    <>
      <output>{search}</output>
      <Link to="/">Back to workspace</Link>
    </>
  );
}

function renderLauncher() {
  return render(
    <I18nextProvider i18n={i18n}>
      <MemoryRouter>
        <Routes>
          <Route
            path="/"
            element={
              <>
                <button>Workspace action</button>
                <Link to="/sales">Sales</Link>
              </>
            }
          />
          <Route path="/sales" element={<h1>Sales invoices</h1>} />
          <Route path="/wally" element={<FullView />} />
        </Routes>
        <WallyLauncher />
      </MemoryRouter>
    </I18nextProvider>,
  );
}

it("docks one chat panel and keeps the same draft across workspace routes", async () => {
  const user = userEvent.setup();
  const { container } = renderLauncher();
  await user.click(
    screen.getByRole("button", { name: "Ask Wally", expanded: false }),
  );

  const panel = screen.getByRole("complementary", { name: "Wally" });
  expect(container).toContainElement(panel);
  expect(
    screen.queryByRole("dialog", { name: "Wally" }),
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole("button", { name: "Ask Wally" }),
  ).not.toBeInTheDocument();
  const editor = await within(panel).findByRole("textbox", { name: "Chat message" });
  await user.type(editor, "A draft");
  await user.click(screen.getByRole("button", { name: "Workspace action" }));
  await user.click(screen.getByRole("link", { name: "Sales" }));
  expect(screen.getByRole("heading", { name: "Sales invoices" })).toBeVisible();
  expect(screen.getByRole("complementary", { name: "Wally" })).toBe(panel);
  expect(editor).toHaveValue("A draft");
});

it("closes only from its own close button and restores launcher focus", async () => {
  const user = userEvent.setup();
  renderLauncher();
  const trigger = screen.getByRole("button", { name: "Ask Wally" });
  trigger.focus();
  await user.keyboard("{Enter}");
  const panel = screen.getByRole("complementary", { name: "Wally" });
  const close = within(panel).getByRole("button", { name: "Close Wally" });
  expect(close).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(panel).toBeVisible();

  await user.click(close);
  expect(panel).not.toBeInTheDocument();
  expect(
    screen.getByRole("button", { name: "Ask Wally", expanded: false }),
  ).toHaveFocus();
});

it("opens the selected chat in full view and restores the dock on return", async () => {
  const user = userEvent.setup();
  renderLauncher();
  await user.click(screen.getByRole("button", { name: "Ask Wally" }));
  const panel = screen.getByRole("complementary", { name: "Wally" });
  await user.click(
    await within(panel).findByRole("button", { name: "Select older chat" }),
  );
  await user.click(
    within(panel).getByRole("button", { name: "Open full view" }),
  );
  expect(screen.getByText("?chat=older-chat")).toBeInTheDocument();
  expect(
    screen.queryByRole("complementary", { name: "Wally" }),
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole("button", { name: "Ask Wally" }),
  ).not.toBeInTheDocument();
  await user.click(screen.getByRole("link", { name: "Back to workspace" }));
  const restored = screen.getByRole("complementary", { name: "Wally" });
  await user.click(
    within(restored).getByRole("button", { name: "Open full view" }),
  );
  expect(screen.getByText("?chat=older-chat")).toBeInTheDocument();
});
