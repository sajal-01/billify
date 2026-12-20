// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { I18nextProvider } from "react-i18next";
import { i18n } from "@/lib/i18n";
import { useUIStore } from "@/stores/ui-store";
import {
  sampleBusiness,
  sampleInvoice,
  stateNames,
} from "@/features/sales/components/preview.fixture";
import { PrintLayoutRenderer } from "@/features/sales/components/PrintLayoutRenderer";
import {
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
  resolveDefaultTitleForDoc,
} from "@/features/sales/pdf/template-model";
import { toTranscriptEntry } from "../lib/transcript";
import { WallyMessage } from "./WallyMessage";
import { DocumentPreviewPane, PreviewPanelLayout } from "./DocumentPreviewPane";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const invokeMock = vi.mocked(invoke);

function withQuery(ui: React.ReactNode) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <MemoryRouter>{ui}</MemoryRouter>
      </QueryClientProvider>
    </I18nextProvider>,
  );
}

beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: "biz-1",
    activeFinancialYearId: "fy-1",
  });
  invokeMock.mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "get_business_settings":
        return { profile: sampleBusiness };
      case "list_states":
        return Object.entries(stateNames).map(([code, name]) => ({
          code,
          name,
          is_ut: false,
        }));
      case "get_sales_invoice":
        return sampleInvoice;
      case "get_purchase_bill":
        return {
          id: "bill-1",
          doc_number: "PINV-1",
          vendor_name_snapshot: '<script>alert("x")</script>',
          bill_date: "2026-12-10",
          grand_total: "236.00",
          status: "draft",
          updated_at: "2026-12-10T10:00:00Z",
        };
      default:
        return null;
    }
  });
});

afterEach(() => {
  invokeMock.mockReset();
});

describe("DocumentPreviewPane", () => {
  it("renders untrusted record text as text and closes on Escape", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const { container } = withQuery(
      <DocumentPreviewPane
        document={{ docType: "purchase_bill", id: "bill-1", title: "PINV-1" }}
        onClose={onClose}
        onWidthChange={() => {}}
        width={420}
      />,
    );
    await waitFor(() =>
      expect(container.textContent).toContain('<script>alert("x")</script>'),
    );
    expect(container.querySelector("script")).toBeNull();
    const region = screen.getByRole("region");
    region.focus();
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("renders the same print layout output as the PDF layout renderer", async () => {
    const { container } = withQuery(
      <DocumentPreviewPane
        document={{ docType: "sales_invoice", id: "inv-pdf-1", title: "INV" }}
        onClose={() => {}}
        onWidthChange={() => {}}
        width={420}
      />,
    );
    const meta = emptyTemplateMeta();
    const doc = mapSalesDtoToPrintable(sampleInvoice, sampleBusiness, meta);
    const direct = render(
      <PrintLayoutRenderer
        layoutId="LAY-TGB"
        doc={doc}
        business={sampleBusiness}
        stateNames={stateNames}
        docTitle={resolveDefaultTitleForDoc(
          sampleInvoice.doc_type,
          sampleInvoice.document_kind,
          "tax_gst_bill",
        )}
        copyBadge=""
        accentColor="#1D4ED8"
        safeLogo={sampleBusiness.logo_data_url ?? null}
        safeSignature={null}
        logoMode="default"
        signatureMode="hidden"
        qrImgSrc={null}
        meta={meta}
        rawSalesInvoice={sampleInvoice}
      />,
    );
    await waitFor(() =>
      expect(container.textContent).toContain("Industrial Barcode Scanner"),
    );
    await waitFor(() =>
      expect(direct.container.textContent).toContain("Industrial Barcode Scanner"),
    );
    const paneRoot = container.querySelector(".origin-top")?.firstElementChild;
    const directRoot = direct.container.firstElementChild;
    expect(paneRoot?.innerHTML).toBe(directRoot?.innerHTML);
  });

  it("shows the changed indicator when the record updates", async () => {
    let updatedAt = "2026-12-10T10:00:00Z";
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_purchase_bill") {
        return {
          id: "bill-1",
          doc_number: "PINV-1",
          vendor_name_snapshot: "Vendor",
          bill_date: "2026-12-10",
          grand_total: "236.00",
          status: "draft",
          updated_at: updatedAt,
        };
      }
      return null;
    });
    withQuery(
      <DocumentPreviewPane
        document={{ docType: "purchase_bill", id: "bill-1", title: "PINV-1" }}
        onClose={() => {}}
        onWidthChange={() => {}}
        width={420}
      />,
    );
    await waitFor(() => expect(screen.getByText("Vendor")).toBeInTheDocument());
    updatedAt = "2026-12-10T10:05:00Z";
    await waitFor(
      () => expect(screen.getByText("Updated")).toBeInTheDocument(),
      { timeout: 6000 },
    );
  });
});

describe("PreviewPanelLayout", () => {
  it("uses an accessible overlay dialog on narrow windows", () => {
    const original = window.matchMedia;
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: query.includes("max-width"),
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    }));
    try {
      withQuery(
        <PreviewPanelLayout open panel={<button type="button">Close preview</button>}>
          <p>Chat</p>
        </PreviewPanelLayout>,
      );
      expect(screen.getByRole("dialog")).toBeInTheDocument();
      expect(
        screen.getByRole("button", { name: "Close preview" }),
      ).toBeInTheDocument();
    } finally {
      window.matchMedia = original;
    }
  });
});

describe("WallyMessage cards", () => {
  it("opens a document card while blocking approval of an outdated version", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    const onApprove = vi.fn();
    const entry = toTranscriptEntry(
      "m1",
      "assistant",
      [
        {
          type: "document_ref",
          doc_type: "sales_invoice",
          id: "inv-1",
          version: 2,
          title: "INV-0001",
        },
        {
          type: "approval_ref",
          approval_id: "ap-1",
          action_key: "sales.invoice.issue",
          summary: "Issues INV-0001",
          status: "pending",
          record_type: "sales_invoice",
          record_id: "inv-1",
          record_version: 2,
        },
      ],
      "",
    );
    render(
      <I18nextProvider i18n={i18n}>
        <MemoryRouter>
          <WallyMessage
          entry={entry}
          streaming={false}
          onOpenDocument={onOpen}
          approvals={{
            "ap-1": {
              id: "ap-1",
              action_key: "sales.invoice.issue",
              state: "pending",
              effect_text: "Issues INV-0001",
              stale: true,
              record_type: "sales_invoice",
              record_id: "inv-1",
              record_version: 2,
            },
          }}
            onApprove={onApprove}
          />
        </MemoryRouter>
      </I18nextProvider>,
    );
    await user.click(screen.getByRole("button", { name: /INV-0001/ }));
    expect(onOpen).toHaveBeenCalledWith({
      docType: "sales_invoice",
      id: "inv-1",
      version: 2,
      title: "INV-0001",
    });
    expect(
      screen.getByText(/Changed since proposed/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Approve/ })).toBeDisabled();
    expect(onApprove).not.toHaveBeenCalled();
  });
});
