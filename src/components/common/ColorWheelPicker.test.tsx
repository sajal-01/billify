// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ColorWheelPicker, PRESET_ACCENT_COLORS } from "./ColorWheelPicker";

function ControlledPicker({ initialColor = "#FF0000" }) {
  const [value, setValue] = useState(initialColor);
  return <ColorWheelPicker compact value={value} onChange={setValue} />;
}

beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
});

afterEach(() => vi.restoreAllMocks());

describe("ColorWheelPicker", () => {
  it("keeps the native swatch, header preview and preset labels by default", () => {
    render(<ColorWheelPicker value="#1D4ED8" onChange={vi.fn()} />);

    expect(screen.getByLabelText("Color swatch")).toBeInTheDocument();
    expect(screen.getByText("Preview Header")).toBeVisible();
    expect(screen.getByText("Royal Blue")).toBeVisible();
    expect(
      screen.queryByRole("slider", { name: "Hue" }),
    ).not.toBeInTheDocument();
  });

  it("offers named, unlabeled swatches and syncs the selected preset with the wheel and controls", async () => {
    const user = userEvent.setup();
    render(<ControlledPicker />);

    const wheel = screen.getByRole("application", {
      name: "Invoice accent color wheel",
    });
    const marker = wheel.nextElementSibling as HTMLElement;
    const initialPosition = marker.style.left;
    const presets = within(
      screen.getByRole("group", { name: "Template preset colors" }),
    );
    expect(presets.getAllByRole("button")).toHaveLength(
      PRESET_ACCENT_COLORS.length,
    );
    const emerald = presets.getByRole("button", {
      name: "Select accent color Emerald",
    });
    expect(emerald).toHaveAttribute("title", "Emerald (#0F766E)");
    expect(emerald).toBeEmptyDOMElement();
    expect(emerald).toHaveAttribute("aria-pressed", "false");

    await user.click(emerald);

    expect(emerald).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("textbox", { name: "Hex color" })).toHaveValue(
      "#0F766E",
    );
    expect(
      screen.getByRole("img", { name: "Color preview: #0F766E" }),
    ).toBeVisible();
    expect(screen.getByRole("slider", { name: "Hue" })).toHaveValue("175");
    expect(
      screen.getByRole("slider", { name: "Wheel brightness" }),
    ).toHaveValue("46");
    expect(marker).toHaveStyle({ backgroundColor: "#0F766E" });
    expect(marker.style.left).not.toBe(initialPosition);
  });

  it("updates the color from labeled sliders and keeps invalid hex edits local", async () => {
    const user = userEvent.setup();
    render(<ControlledPicker />);
    const hex = screen.getByRole("textbox", { name: "Hex color" });

    fireEvent.change(screen.getByRole("slider", { name: "Hue" }), {
      target: { value: "120" },
    });
    expect(hex).toHaveValue("#00FF00");
    fireEvent.change(screen.getByRole("slider", { name: "Wheel brightness" }), {
      target: { value: "50" },
    });
    expect(hex).toHaveValue("#008000");

    await user.clear(hex);
    expect(hex).toHaveAttribute("aria-invalid", "true");
    expect(
      screen.getByRole("img", { name: "Color preview: #008000" }),
    ).toBeInTheDocument();
    await user.type(hex, "#aabbcc");
    expect(hex).not.toHaveAttribute("aria-invalid");
    expect(
      screen.getByRole("img", { name: "Color preview: #AABBCC" }),
    ).toBeInTheDocument();
  });

  it("retains hue slider steps even when the resulting hex is unchanged", () => {
    render(<ControlledPicker initialColor="#807F7F" />);
    const hue = screen.getByRole("slider", { name: "Hue" });

    fireEvent.change(hue, { target: { value: "1" } });

    expect(hue).toHaveValue("1");
    expect(screen.getByRole("textbox", { name: "Hex color" })).toHaveValue(
      "#807F7F",
    );
  });

  it("disables the wheel and compact controls together", () => {
    const onChange = vi.fn();
    render(
      <ColorWheelPicker compact disabled value="#1D4ED8" onChange={onChange} />,
    );

    for (const role of ["slider", "textbox", "button"]) {
      for (const control of screen.getAllByRole(role))
        expect(control).toBeDisabled();
    }
    fireEvent.pointerDown(screen.getByRole("application"), {
      clientX: 60,
      clientY: 40,
    });
    expect(onChange).not.toHaveBeenCalled();
  });
});
