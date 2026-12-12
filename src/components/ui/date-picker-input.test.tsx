// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { DatePickerInput, FormDatePickerInput } from "./date-picker-input";
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from "./dialog";

const calendar = () => screen.findByRole("dialog", { name: "Choose date" });
const dateButton = (name: RegExp) => screen.getByRole("button", { name });

function DateField({ disabled = false }: { disabled?: boolean }) {
  const [value, setValue] = useState("2024-02-29");
  return (
    <>
      <label htmlFor="invoice-date">Invoice date</label>
      <DatePickerInput
        id="invoice-date"
        name="invoice_date"
        value={value}
        onValueChange={setValue}
        min="2024-02-28"
        max="2024-03-01"
        disabled={disabled}
      />
    </>
  );
}

function DateForm({
  onSubmit,
}: {
  onSubmit: (data: { date: string }) => void;
}) {
  const { control, handleSubmit, reset, setError, formState } = useForm({
    defaultValues: { date: "2026-04-15" },
  });
  return (
    <form
      aria-label="Invoice form"
      onSubmit={handleSubmit((data) => onSubmit(data))}
    >
      <label htmlFor="due-date">Due date</label>
      <FormDatePickerInput control={control} name="date" id="due-date" />
      <button type="submit">Save</button>
      <button type="button" onClick={() => reset()}>
        Reset
      </button>
      <button
        type="button"
        onClick={() =>
          setError("date", { type: "manual" }, { shouldFocus: true })
        }
      >
        Flag date
      </button>
      {formState.touchedFields.date && <output>Date touched</output>}
    </form>
  );
}

describe("DatePickerInput", () => {
  it("opens from the field label, honors both bounds, and clears the selected value", async () => {
    const user = userEvent.setup();
    render(<DateField />);
    const trigger = screen.getByRole("button", { name: "Invoice date" });
    expect(trigger).toHaveAccessibleDescription("29/02/2024");
    await user.click(screen.getByText("Invoice date"));
    expect(await calendar()).toBeVisible();
    expect(screen.getByRole("grid", { name: "February 2024" })).toBeVisible();
    expect(dateButton(/February 29th, 2024/).closest("td")).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(
      screen.getByRole("button", { name: "Previous month" }),
    ).toHaveAttribute("aria-disabled", "true");
    const tooEarly = dateButton(/February 27th, 2024/);
    expect(tooEarly).toHaveAttribute("aria-disabled", "true");
    await user.click(tooEarly);
    expect(trigger).toHaveTextContent("29/02/2024");

    await user.click(screen.getByRole("button", { name: "Next month" }));
    expect(dateButton(/March 2nd, 2024/)).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(screen.getByRole("button", { name: "Next month" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await user.click(dateButton(/March 1st, 2024/));
    expect(trigger).toHaveTextContent("01/03/2024");
    await waitFor(() => expect(trigger).toHaveFocus());

    await user.click(trigger);
    await user.click(
      within(await calendar()).getByRole("button", { name: "Clear date" }),
    );
    expect(trigger).toHaveTextContent("Pick a date");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("supports keyboard selection across months and returns focus on Escape", async () => {
    const user = userEvent.setup();
    render(<DateField />);
    const trigger = screen.getByRole("button", { name: "Invoice date" });
    await user.tab();
    expect(trigger).toHaveFocus();
    await user.keyboard("{Enter}");
    await calendar();
    await waitFor(() =>
      expect(dateButton(/February 29th, 2024/)).toHaveFocus(),
    );
    await user.keyboard("{ArrowRight}");
    expect(dateButton(/March 1st, 2024/)).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());
    expect(trigger).toHaveTextContent("29/02/2024");

    await user.keyboard(" ");
    await calendar();
    await waitFor(() =>
      expect(dateButton(/February 29th, 2024/)).toHaveFocus(),
    );
    await user.keyboard("{ArrowRight}{Enter}");
    expect(trigger).toHaveTextContent("01/03/2024");
  });

  it("preserves defaults, reset, submission, touch and error focus inside a modal", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(
      <Dialog>
        <DialogTrigger>Open invoice</DialogTrigger>
        <DialogContent>
          <DialogTitle>Invoice</DialogTitle>
          <DateForm onSubmit={onSubmit} />
        </DialogContent>
      </Dialog>,
    );
    await user.click(screen.getByRole("button", { name: "Open invoice" }));
    const trigger = await screen.findByRole("button", { name: "Due date" });
    expect(trigger).toHaveTextContent("15/04/2026");
    await user.click(trigger);
    expect(await calendar()).toBeVisible();
    expect(onSubmit).not.toHaveBeenCalled();
    await user.click(dateButton(/April 16th, 2026/));
    expect(screen.getByRole("dialog", { name: "Invoice" })).toBeVisible();
    expect(screen.getByText("Date touched")).toBeVisible();
    expect(
      new FormData(
        screen.getByRole<HTMLFormElement>("form", { name: "Invoice form" }),
      ).get("date"),
    ).toBe("2026-04-16");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit).toHaveBeenCalledWith({ date: "2026-04-16" });
    await user.click(screen.getByRole("button", { name: "Flag date" }));
    expect(trigger).toHaveFocus();
    expect(trigger).toHaveAttribute("aria-invalid", "true");
    await user.click(screen.getByRole("button", { name: "Reset" }));
    expect(trigger).toHaveTextContent("15/04/2026");
    expect(trigger).not.toHaveAttribute("aria-invalid");
  });

  it("does not open a disabled field", async () => {
    const user = userEvent.setup();
    render(<DateField disabled />);
    const trigger = screen.getByRole("button", { name: "Invoice date" });
    expect(trigger).toBeDisabled();
    await user.click(trigger);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
