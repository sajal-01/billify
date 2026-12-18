// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { DateRangePicker } from "./date-range-picker";

it("selects a cross-month range in one calendar without publishing a draft", async () => {
  const media = window.matchMedia;
  const mockMedia = vi
    .spyOn(window, "matchMedia")
    .mockImplementation((query) =>
      Object.assign(media(query), { matches: query === "(min-width: 42rem)" }),
    );
  try {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(
      <DateRangePicker from="2026-01-20" to="2026-02-09" onChange={onChange} />,
    );
    await user.click(screen.getByRole("button", { name: "Date range" }));
    const picker = within(screen.getByRole("dialog", { name: "Date range" }));
    expect(picker.getByText("January 2026")).toBeVisible();
    expect(picker.getByText("February 2026")).toBeVisible();
    await user.click(
      picker.getByRole("button", { name: /January 22nd, 2026/ }),
    );
    await user.click(
      picker.getByRole("button", { name: /February 12th, 2026/ }),
    );
    expect(onChange).not.toHaveBeenCalled();
    await user.click(picker.getByRole("button", { name: "Apply" }));
    expect(onChange).toHaveBeenCalledExactlyOnceWith(
      "2026-01-22",
      "2026-02-12",
    );
  } finally {
    mockMedia.mockRestore();
  }
});

it("allows a single day or an end-only date without adding another picker", async () => {
  const user = userEvent.setup();
  const onChange = vi.fn();
  render(
    <DateRangePicker from="2026-01-20" to="2026-02-09" onChange={onChange} />,
  );
  const trigger = screen.getByRole("button", { name: "Date range" });
  await user.click(trigger);
  const day = () => screen.getByRole("button", { name: /January 22nd, 2026/ });
  await user.click(day());
  await user.click(day());
  await user.click(screen.getByRole("button", { name: "Apply" }));
  expect(onChange).toHaveBeenLastCalledWith("2026-01-22", "2026-01-22");
  await user.click(trigger);
  await user.click(day());
  await user.click(screen.getByRole("button", { name: "Use as end date" }));
  expect(onChange).toHaveBeenLastCalledWith("", "2026-01-22");
});
