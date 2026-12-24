import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, useLocation, Route, Routes } from "react-router";
import { expect, it, vi } from "vitest";
import { AppChromeHeader } from "./AppChromeHeader";
import { AppChromeHeaderContext } from "./AppChromeHeaderContext";

function Path() {
  return <output>{useLocation().pathname}</output>;
}

it("renders inline or in the frame slot without losing router actions", () => {
  const toggle = vi.fn();
  const slot = document.createElement("div");
  document.body.append(slot);
  const tree = (target?: HTMLDivElement, sidebarOpen = true) => (
    <MemoryRouter initialEntries={["/first", "/second"]}>
      <AppChromeHeaderContext.Provider value={target}>
        <AppChromeHeader sidebarOpen={sidebarOpen} onToggle={toggle}>
          Actions
        </AppChromeHeader>
      </AppChromeHeaderContext.Provider>
      <Path />
    </MemoryRouter>
  );
  const view = render(tree());
  try {
    expect(view.container).toContainElement(screen.getByText("Actions"));
    expect(
      screen.getByRole("button", {
        name: "Collapse sidebar",
        expanded: true,
      }),
    ).toHaveAttribute("aria-controls", "workspace-secondary-sidebar");
    view.rerender(tree(slot, false));
    expect(
      screen.getByRole("button", {
        name: "Expand sidebar",
        expanded: false,
      }),
    ).toHaveAttribute("aria-controls", "workspace-secondary-sidebar");
    expect(slot.querySelector("[data-tauri-drag-region]")).not.toBeNull();
    expect(slot).toContainElement(screen.getByText("Actions"));
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("status")).toHaveTextContent("/first");
    fireEvent.keyDown(document, { altKey: true, key: "ArrowRight" });
    expect(screen.getByRole("status")).toHaveTextContent("/second");
    fireEvent.keyDown(document, { ctrlKey: true, key: "b" });
    expect(toggle).toHaveBeenCalledOnce();
  } finally {
    view.unmount();
    slot.remove();
  }
});

it("keeps the sidebar toggle keyboard-accessible in both states", async () => {
  const user = userEvent.setup();
  const onToggle = vi.fn();
  const tree = (sidebarOpen: boolean) => (
    <MemoryRouter>
      <AppChromeHeader sidebarOpen={sidebarOpen} onToggle={onToggle} />
    </MemoryRouter>
  );
  const view = render(tree(false));
  const toggle = screen.getByRole("button", {
    name: "Expand sidebar",
    expanded: false,
  });
  toggle.focus();
  await user.keyboard("{Enter}");
  expect(onToggle).toHaveBeenCalledOnce();
  view.rerender(tree(true));
  expect(toggle).toHaveFocus();
  expect(toggle).toHaveAccessibleName("Collapse sidebar");
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(toggle.querySelector("svg")).toHaveAttribute("stroke-width", "2.5");
});

it.each([
  ["File", ["New window", "Open…"]],
  ["Edit", ["Undo", "Redo", "Cut", "Copy", "Paste"]],
  ["View", ["Zoom in", "Zoom out", "Actual size"]],
  ["Help", ["Help topics", "About Gintee"]],
] as const)(
  "shows hinted %s menu with disabled commands",
  async (label, items) => {
    const user = userEvent.setup();
    render(
      <MemoryRouter>
        <AppChromeHeader sidebarOpen onToggle={vi.fn()} />
      </MemoryRouter>,
    );
    const trigger = screen.getByRole("button", { name: label });
    expect(trigger).toHaveAttribute("data-tip", `${label} menu`);
    trigger.focus();
    await user.keyboard("{ArrowDown}");
    await screen.findByRole("menu");
    for (const name of items)
      expect(screen.getByRole("menuitem", { name })).toHaveAttribute(
        "aria-disabled",
        "true",
      );
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  },
);

it("opens Support from the signed-in Help menu", async () => {
  const user = userEvent.setup();
  render(
    <MemoryRouter>
      <AppChromeHeader sidebarOpen onToggle={vi.fn()} />
      <Routes>
        <Route path="/" element={null} />
        <Route path="/support" element={<h1>Feedback and Support</h1>} />
      </Routes>
    </MemoryRouter>,
  );
  await user.click(screen.getByRole("button", { name: "Help" }));
  await user.click(await screen.findByRole("menuitem", { name: "Support" }));
  expect(
    await screen.findByRole("heading", { name: "Feedback and Support" }),
  ).toBeVisible();
});
