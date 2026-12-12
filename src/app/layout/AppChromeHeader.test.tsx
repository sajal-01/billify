import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, useLocation } from "react-router";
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
        name: "Collapse submenu sidebar",
        expanded: true,
      }),
    ).toHaveAttribute("aria-controls", "workspace-secondary-sidebar");
    view.rerender(tree(slot, false));
    expect(
      screen.getByRole("button", {
        name: "Expand submenu sidebar",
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

it.each([
  ["File", ["New window", "Open…"]],
  ["Edit", ["Undo", "Redo", "Cut", "Copy", "Paste"]],
  ["View", ["Zoom in", "Zoom out", "Actual size"]],
  ["Help", ["Help topics", "About Billify"]],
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
