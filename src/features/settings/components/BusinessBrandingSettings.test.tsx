// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { useBusinessBrandingStore } from "@/stores/business-branding-store";
import { useUIStore } from "@/stores/ui-store";
import { businessInitials } from "./BusinessAvatar";
import { BusinessBrandingSettings } from "./BusinessBrandingSettings";

const props = {
  businessId: "business-1",
  name: "Maple Traders",
  logoBusy: false,
  signatureBusy: false,
  onLogoUpload: vi.fn(),
  onSignatureUpload: vi.fn(),
  onLogoRemove: vi.fn(),
  onSignatureRemove: vi.fn(),
};

beforeEach(() => {
  useBusinessBrandingStore.setState({ businesses: {} });
  useUIStore.setState({ colorPalette: "rose" });
});

it("shows initials and persists a new avatar color when refreshed", async () => {
  const user = userEvent.setup();
  render(<BusinessBrandingSettings {...props} />);
  expect(screen.getByText("MT")).toBeVisible();
  expect(businessInitials("maple")).toBe("MA");
  expect(screen.queryByRole("switch")).not.toBeInTheDocument();
  const before =
    useBusinessBrandingStore.getState().businesses[props.businessId]
      ?.avatarColor;
  await user.click(screen.getByRole("button", { name: "Change Color" }));
  const after =
    useBusinessBrandingStore.getState().businesses[props.businessId]
      ?.avatarColor;
  expect(after).not.toBe(before);
  expect(localStorage.getItem("billify-business-branding")).toContain(after!);
});

it("restarts the motion-safe, one-shot icon spin on rapid clicks", () => {
  render(<BusinessBrandingSettings {...props} />);
  const button = screen.getByRole("button", { name: "Change Color" });
  const idleIcon = button.querySelector("svg");
  expect(idleIcon).not.toHaveClass("motion-safe:animate-spin");

  fireEvent.click(button);
  const spinningIcon = button.querySelector("svg");
  expect(spinningIcon).not.toBe(idleIcon);
  expect(spinningIcon).toHaveClass(
    "motion-safe:animate-spin",
    "motion-safe:[animation-iteration-count:1]",
  );

  const firstColor =
    useBusinessBrandingStore.getState().businesses[props.businessId]
      ?.avatarColor;
  fireEvent.click(button);
  const restartedIcon = button.querySelector("svg");
  expect(restartedIcon).not.toBe(spinningIcon);
  expect(restartedIcon).toHaveClass("motion-safe:animate-spin");
  expect(
    useBusinessBrandingStore.getState().businesses[props.businessId]
      ?.avatarColor,
  ).not.toBe(firstColor);
});

it("validates typed signatures and shows a default toggle after a valid save", async () => {
  const user = userEvent.setup();
  render(<BusinessBrandingSettings {...props} />);
  const firstName = screen.getByRole("textbox", {
    name: "First name (required)",
  });
  const lastName = screen.getByRole("textbox", {
    name: "Last name (optional)",
  });
  const submit = screen.getByRole("button", { name: "Save text" });
  await user.type(firstName, "Alex1!");
  await user.click(submit);
  expect(screen.getByRole("alert")).toHaveTextContent(
    "letters and spaces only",
  );
  expect(screen.queryByRole("switch")).not.toBeInTheDocument();
  await user.clear(firstName);
  await user.type(firstName, "Alex");
  await user.type(lastName, "Smith");
  await user.click(submit);
  const toggle = screen.getByRole("switch", {
    name: "Add signature to invoices by default",
  });
  expect(toggle).toBeChecked();
  await user.click(toggle);
  expect(toggle).not.toBeChecked();
  expect(
    useBusinessBrandingStore.getState().businesses[props.businessId],
  ).toMatchObject({ signatureText: "Alex Smith", showSignature: false });
});

it("opens the signature image picker from the dropzone and supports dropped files", async () => {
  const file = new File(["signature"], "signature.png", { type: "image/png" });
  render(<BusinessBrandingSettings {...props} />);
  const dropzone = screen.getByRole("button", {
    name: /click to choose, or drag and drop an image/i,
  });
  const input = screen.getByLabelText("Upload signature image");
  const clickInput = vi.spyOn(input, "click");

  fireEvent.click(dropzone);
  expect(clickInput).toHaveBeenCalled();
  fireEvent.drop(dropzone, { dataTransfer: { files: [file] } });
  expect(props.onSignatureUpload).toHaveBeenCalledWith(file);
});

it("applies and persists the selected app theme palette", async () => {
  const user = userEvent.setup();
  render(<BusinessBrandingSettings {...props} />);

  for (const [name, value] of [
    ["Ocean", "ocean"],
    ["Forest", "forest"],
    ["Lavender", "lavender"],
    ["Sunset", "sunset"],
  ] as const) {
    const theme = screen.getByRole("button", { name: `${name} app theme` });
    await user.click(theme);

    expect(theme).toHaveAttribute("aria-pressed", "true");
    expect(useUIStore.getState().colorPalette).toBe(value);
    expect(localStorage.getItem("billing-ui-preferences")).toContain(value);
  }
});

it("shows the logo switch only for an uploaded image and preserves image signature mode", async () => {
  const user = userEvent.setup();
  const url = "data:image/png;base64,AA==";
  render(
    <BusinessBrandingSettings {...props} logoUrl={url} signatureUrl={url} />,
  );
  expect(screen.getByRole("radio", { name: "Signature Image" })).toBeChecked();
  const removeLogo = screen.getByRole("button", {
    name: "Remove business logo",
  });
  expect(removeLogo).not.toHaveTextContent("Remove Logo");
  await user.click(removeLogo);
  expect(props.onLogoRemove).toHaveBeenCalled();
  const toggle = screen.getByRole("switch", {
    name: "Show logo on invoices",
  });
  await user.click(toggle);
  expect(toggle).not.toBeChecked();
  expect(
    useBusinessBrandingStore.getState().businesses[props.businessId]?.showLogo,
  ).toBe(false);
});
