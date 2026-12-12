// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { InvoiceDesignTemplate } from "@/features/sales/pdf/template-model";
import { InvoiceTemplateGallery } from "./InvoiceTemplateGallery";

function Gallery() {
  const [selected, setSelected] = useState<InvoiceDesignTemplate>("classic");
  return (
    <InvoiceTemplateGallery
      selectedTemplate={selected}
      accentColor="#1D4ED8"
      selectionDisabled={false}
      onSelectDefault={async (template) => {
        setSelected(template.id);
        return true;
      }}
    />
  );
}

const classicName = "Classic Clean GST (Default)";
const modernName = "Modern Blue Banner";

describe("invoice template gallery", () => {
  it("lists all templates and moves the checked default first without opening a preview", async () => {
    const user = userEvent.setup();
    render(<Gallery />);
    const radios = () => screen.getAllByRole("radio");
    expect(radios()).toHaveLength(9);
    expect(radios()[0]).toHaveAccessibleName(
      `Use ${classicName} as the default`,
    );
    expect(radios()[0]).toBeChecked();

    const modernRadio = screen.getByRole("radio", {
      name: `Use ${modernName} as the default`,
    });
    await user.click(modernRadio);
    expect(radios()[0]).toBe(modernRadio);
    expect(modernRadio).toBeChecked();
    await user.click(modernRadio);
    expect(screen.getAllByRole("radio", { checked: true })).toEqual([
      modernRadio,
    ]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("opens details on click and does not open a preview or change the default", async () => {
    const user = userEvent.setup();
    render(<Gallery />);
    await user.click(
      screen.getByRole("button", { name: `About ${modernName}` }),
    );
    expect(screen.getByText("Full-Width Banner Invoice")).toBeVisible();
    expect(
      screen.queryByRole("dialog", { name: /preview/i }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("radio", {
        name: `Use ${classicName} as the default`,
      }),
    ).toBeChecked();
  });

  it("shows details after hovering, not immediately", async () => {
    const user = userEvent.setup();
    render(<Gallery />);
    const startedAt = performance.now();
    await user.hover(
      screen.getByRole("button", { name: `About ${modernName}` }),
    );
    expect(
      screen.queryByText("Full-Width Banner Invoice"),
    ).not.toBeInTheDocument();
    expect(
      await screen.findByText(
        "Full-Width Banner Invoice",
        {},
        { timeout: 3500 },
      ),
    ).toBeVisible();
    expect(performance.now() - startedAt).toBeGreaterThanOrEqual(2000);
  });

  it("pans the overflowed preview while the pointer is held down", async () => {
    const user = userEvent.setup();
    render(<Gallery />);
    await user.click(
      screen.getByRole("button", { name: `View ${modernName}` }),
    );
    const viewport = screen.getByRole("region", {
      name: "Scrollable template preview",
    });
    const canvas = viewport.firstElementChild as HTMLElement;
    const scrollTo = vi.fn();
    viewport.scrollTo = scrollTo;
    canvas.setPointerCapture = vi.fn();
    Object.defineProperties(viewport, {
      clientWidth: { value: 600 },
      scrollWidth: { value: 900 },
      clientHeight: { value: 500 },
      scrollHeight: { value: 900 },
    });
    const pointer = { pointerId: 1, pointerType: "mouse", isPrimary: true };
    fireEvent.pointerDown(canvas, {
      ...pointer,
      button: 0,
      clientX: 120,
      clientY: 100,
    });
    fireEvent.pointerMove(canvas, { ...pointer, clientX: 80, clientY: 70 });
    expect(scrollTo).toHaveBeenCalledWith({ left: 40, top: 30 });
    fireEvent.pointerUp(canvas, pointer);
    fireEvent.pointerMove(canvas, { ...pointer, clientX: 50, clientY: 50 });
    expect(scrollTo).toHaveBeenCalledTimes(1);
  });

  it("zooms from the icon or Ctrl+wheel and resets on a double click or tap", async () => {
    const user = userEvent.setup();
    render(<Gallery />);
    const trigger = screen.getByRole("button", { name: `View ${modernName}` });
    await user.click(trigger);
    const sheet = within(
      screen.getByRole("dialog", { name: `${modernName} preview` }),
    );
    expect(sheet.getByText("USB Barcode Scanner")).toBeVisible();
    const viewport = sheet.getByRole("region", {
      name: "Scrollable template preview",
    });
    const scrollTo = vi.fn();
    viewport.scrollTo = scrollTo;
    const page = viewport.querySelector<HTMLElement>("[style*='zoom']");
    const initialZoom = page?.style.zoom;
    expect(initialZoom).toBeTruthy();
    await user.click(sheet.getByRole("button", { name: "Zoom in" }));
    expect(Number(page?.style.zoom)).toBeGreaterThan(Number(initialZoom));
    const canvas = viewport.firstElementChild as HTMLElement;
    await user.dblClick(canvas);
    expect(page?.style.zoom).toBe(initialZoom);
    expect(scrollTo).toHaveBeenCalledWith({ left: 0, top: 0 });

    const touch = {
      pointerType: "touch",
      pointerId: 2,
      isPrimary: true,
      button: 0,
    };
    const doubleTap = () => {
      for (let i = 0; i < 2; i++) {
        fireEvent.pointerDown(canvas, touch);
        fireEvent.pointerUp(canvas, touch);
      }
    };
    doubleTap();
    expect(Number(page?.style.zoom)).toBeGreaterThan(Number(initialZoom));
    doubleTap();
    expect(page?.style.zoom).toBe(initialZoom);

    expect(fireEvent.wheel(viewport, { ctrlKey: true, deltaY: -50 })).toBe(
      false,
    );
    expect(Number(page?.style.zoom)).toBeGreaterThan(Number(initialZoom));
    fireEvent.wheel(viewport, { ctrlKey: true, deltaY: 60 });
    expect(page?.style.zoom).toBe(initialZoom);

    await user.keyboard("{Escape}");
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: `${modernName} preview` }),
      ).not.toBeInTheDocument(),
    );
    expect(trigger).toHaveFocus();
  });

  it("closes without changing the default or selects the previewed template and closes", async () => {
    const user = userEvent.setup();
    render(<Gallery />);
    const trigger = screen.getByRole("button", { name: `View ${modernName}` });
    const dialogName = `${modernName} preview`;
    await user.click(trigger);
    await user.click(screen.getByRole("button", { name: "Close preview" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: dialogName }),
      ).not.toBeInTheDocument(),
    );
    expect(
      screen.getByRole("radio", { name: `Use ${classicName} as the default` }),
    ).toBeChecked();

    await user.click(trigger);
    await user.click(screen.getByRole("button", { name: "Select" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: dialogName }),
      ).not.toBeInTheDocument(),
    );
    const first = screen.getAllByRole("radio")[0];
    expect(first).toHaveAccessibleName(`Use ${modernName} as the default`);
    expect(first).toBeChecked();
  });
});
