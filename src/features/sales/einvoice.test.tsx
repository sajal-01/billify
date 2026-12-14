// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClientProvider } from "@tanstack/react-query";
import { createQueryClient } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";
import { EinvoiceRegistrationPanel } from "@/features/sales/components/EinvoiceRegistrationPanel";
import { PendingIrnPage } from "@/features/sales/pages/PendingIrnPage";

const commands = vi.hoisted(() => ({
  getEinvoiceRegistration: vi.fn(),
  importEinvoiceResponse: vi.fn(),
  listPendingIrnInvoices: vi.fn(),
  recordPortalEinvoiceCancellation: vi.fn(),
}));

vi.mock("@/types/generated/bindings", () => ({ commands }));

const irn = "a".repeat(64);

function registration(overrides: Record<string, unknown> = {}) {
  return {
    id: "reg-1",
    invoice_id: "inv-1",
    business_id: "biz-1",
    irn,
    ack_no: "123456789",
    ack_date: "2026-12-14 10:00:00",
    signed_qr: "signed-qr-payload",
    doc_type: "INV",
    irp_doc_type: "INV",
    doc_number: "INV/1",
    doc_date: "2026-12-14",
    financial_year_id: "fy-1",
    supplier_gstin: "27AAPFU0939F1ZV",
    buyer_gstin: "27AAPFU0939F1ZV",
    portal_status: "ACT",
    jwt_kid: null,
    verification_status: "unverified_no_key",
    response_sha256: null,
    imported_at: null,
    created_at: "2026-12-14T10:01:00Z",
    cancellation: null,
    ...overrides,
  };
}

function renderPanel() {
  const client = createQueryClient();
  return render(
    <QueryClientProvider client={client}>
      <EinvoiceRegistrationPanel
        invoiceId="inv-1"
        businessId="biz-1"
        financialYearId="fy-1"
        grandTotal="1180.00"
      />
    </QueryClientProvider>,
  );
}

describe("EinvoiceRegistrationPanel", () => {
  beforeEach(() => {
    commands.getEinvoiceRegistration.mockResolvedValue({
      status: "ok",
      data: null,
    });
    commands.importEinvoiceResponse.mockResolvedValue({
      status: "ok",
      data: registration(),
    });
    commands.recordPortalEinvoiceCancellation.mockResolvedValue({
      status: "ok",
      data: {
        id: "cancel-1",
        invoice_id: "inv-1",
        irn,
        cancelled_at: "2026-12-14T10:30:00",
        reason_code: "1",
        remarks: null,
        reference: null,
        created_at: "2026-12-14T10:31:00Z",
      },
    });
  });

  it("imports a chosen response JSON file as the user", async () => {
    const user = userEvent.setup();
    renderPanel();

    const input = await screen.findByLabelText(/Choose response JSON/i);
    const file = new File(
      [JSON.stringify({ Irn: irn, AckNo: "1", AckDt: "2026-12-14" })],
      "response.json",
      { type: "application/json" },
    );
    await user.upload(input, file);

    await waitFor(() => {
      expect(commands.importEinvoiceResponse).toHaveBeenCalledWith(
        {
          invoice_id: "inv-1",
          business_id: "biz-1",
          financial_year_id: "fy-1",
          response_json: JSON.stringify({
            Irn: irn,
            AckNo: "1",
            AckDt: "2026-12-14",
          }),
        },
        "user",
      );
    });
    expect(
      await screen.findByText(/IRP response imported/i),
    ).toBeInTheDocument();
  });

  it("rejects a file larger than 2 MB before calling the backend", async () => {
    const user = userEvent.setup();
    renderPanel();

    const input = await screen.findByLabelText(/Choose response JSON/i);
    const file = new File(["x".repeat(2 * 1024 * 1024 + 1)], "huge.json", {
      type: "application/json",
    });
    await user.upload(input, file);

    expect(await screen.findByRole("alert")).toHaveTextContent(/2 MB limit/i);
    expect(commands.importEinvoiceResponse).not.toHaveBeenCalled();
  });

  it("shows the IRN and the unverified-signature label for an imported registration", async () => {
    commands.getEinvoiceRegistration.mockResolvedValue({
      status: "ok",
      data: registration(),
    });
    renderPanel();

    expect(await screen.findByText(irn)).toBeInTheDocument();
    expect(
      screen.getByText(/Signature unverified — public key not available offline/i),
    ).toBeInTheDocument();
    expect(screen.getByText("123456789")).toBeInTheDocument();
  });

  it("surfaces the backend 24-hour cancellation error and normalises the timestamp", async () => {
    commands.getEinvoiceRegistration.mockResolvedValue({
      status: "ok",
      data: registration(),
    });
    commands.recordPortalEinvoiceCancellation.mockResolvedValue({
      status: "error",
      error: {
        code: "VALIDATION_ERROR",
        message:
          "An IRN can only be cancelled within 24 hours of acknowledgement.",
        fields: { cancelled_at: "Outside the 24-hour window." },
      },
    });
    const user = userEvent.setup();
    renderPanel();

    await screen.findByText(/Record portal cancellation/i);
    await user.click(
      screen.getByRole("button", { name: /Record portal cancellation/i }),
    );

    expect(
      await screen.findByText(
        /An IRN can only be cancelled within 24 hours of acknowledgement/i,
      ),
    ).toBeInTheDocument();

    const call = commands.recordPortalEinvoiceCancellation.mock.calls[0];
    expect(call?.[0]).toMatchObject({
      invoice_id: "inv-1",
      reason_code: "1",
    });
    expect((call?.[0] as { cancelled_at: string }).cancelled_at).toMatch(
      /T\d{2}:\d{2}:00$/,
    );
    expect(call?.[1]).toBe("user");
  });
});

describe("PendingIrnPage", () => {
  beforeEach(() => {
    useUIStore.getState().setActiveContext("biz-1", "fy-1");
    commands.listPendingIrnInvoices.mockResolvedValue({
      status: "ok",
      data: [
        {
          id: "inv-last",
          doc_number: "INV/LAST",
          doc_date: "2026-11-14",
          party_name: "Acme Traders",
          grand_total: "1180.00",
          deadline_applies: true,
          reportable_until: "2026-12-14",
          days_left: 0,
        },
        {
          id: "inv-late",
          doc_number: "INV/LATE",
          doc_date: "2026-11-12",
          party_name: "Beta Stores",
          grand_total: "2360.00",
          deadline_applies: true,
          reportable_until: "2026-12-12",
          days_left: -2,
        },
        {
          id: "inv-open",
          doc_number: "INV/OPEN",
          doc_date: "2026-12-01",
          party_name: "Gamma LLP",
          grand_total: "590.00",
          deadline_applies: false,
          reportable_until: null,
          days_left: null,
        },
      ],
    });
  });

  it("labels day 0, a late row, and a row with no 30-day limit", async () => {
    render(
      <QueryClientProvider client={createQueryClient()}>
        <MemoryRouter initialEntries={["/sales/irn-pending"]}>
          <PendingIrnPage />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    expect(await screen.findByText("Last day")).toBeInTheDocument();
    expect(screen.getByText("Late by 2 days")).toBeInTheDocument();
    expect(screen.getByText("No 30-day limit")).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "INV/LATE" }),
    ).toHaveAttribute("href", "/sales/inv-late");
  });
});
