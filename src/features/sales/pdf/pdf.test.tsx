// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { describe, expect, it, vi, beforeEach } from "vitest";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { useUIStore } from "@/stores/ui-store";
import {
  buildInvoicePdfCopiesDefinition,
  buildInvoicePdfDefinition,
  buildPrintablePdfDefinition,
  defaultInvoiceCopies,
  resolveCopyBadge,
} from "@/features/sales/pdf/invoice-doc-def";
import {
  computeEarlyPayExact,
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
  type InvoiceDesignTemplate,
} from "@/features/sales/pdf/template-model";
import { formatBpsRate, richPdfText } from "@/features/sales/pdf/indic-text";
import {
  buildUpiPaymentUri,
  generateUpiQrSvg,
} from "@/features/sales/pdf/upi-qr";
import {
  einvoiceQrDataUrl,
  generateEinvoiceQrSvg,
} from "@/features/sales/pdf/einvoice-qr";
import { EinvoicePrintBlock } from "@/features/sales/components/EinvoicePrintBlock";
import {
  generatePrintableDocumentPdfBytes,
  generateSalesInvoicePdfBytes,
} from "@/features/sales/pdf/pdf-generator";
import type {
  BusinessProfileDto,
  EinvoiceRegistrationDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleBusiness: BusinessProfileDto = {
  id: "biz-1",
  legal_name: "Tectune Enterprises Pvt Ltd",
  trade_name: "Tectune Enterprises",
  gstin: "27AAPFU0939F1ZV",
  pan: "AAPFU0939F",
  registration_type: "regular",
  einvoice_applicable: false,
  turnover_10cr_or_more: false,
  address_line1: "Plot 42, MIDC Bhosari",
  address_line2: "Sector 7",
  city: "Pune",
  state_code: "27",
  pincode: "411026",
  phone: "020-55501234",
  email: "billing@tectune.in",
  logo_data_url: null,
  bank_name: "HDFC Bank",
  bank_account_no: "50200012345678",
  bank_ifsc: "HDFC0001234",
  bank_branch: "Pimpri",
  bank_upi_id: "tectune@hdfcbank",
  invoice_terms:
    "1. Goods once sold will not be taken back. 2. Subject to Pune jurisdiction.",
  invoice_footer: "This is a computer-generated invoice.",

  hsn_min_digits: 4,
  };

const sampleInvoice: SalesInvoiceDto = {
  id: "inv-pdf-1",
  doc_type: "sales_invoice",
  linked_invoice_id: null,
  linked_invoice_number: null,
  linked_invoice_date: null,
  note_reason: null,
  series_id: "ser-1",
  doc_number: "INV/26-27/0001",
  doc_date: "2026-06-15",
  due_date: "2026-07-15",
  financial_year_id: "fy-1",
  business_id: "biz-1",
  party_id: "party-1",
  buyer_type: "registered",
  supply_type: "b2b",
  supplier_gstin: "27AAPFU0939F1ZV",
  supplier_state_code: "27",
  supplier_registration_type: "regular",
  party_name_snapshot: "अपेक्स ट्रेडर्स (Apex Traders)",
  party_gstin_snapshot: "29BGLPS1234A1Z5",
  party_pan_snapshot: "BGLPS1234A",
  party_billing_address_snapshot: "100 MG Road, Bengaluru - 560001",
  party_billing_state_code_snapshot: "29",
  party_shipping_address_snapshot: "Warehouse 3, Whitefield, Bengaluru",
  party_shipping_state_code_snapshot: "29",
  place_of_supply_state_code: "29",
  document_kind: "tax_invoice",
  tax_regime: "inter_state_igst",
  is_reverse_charge: false,
  round_off_enabled: true,
  received_now: "0.00",
  settled_amount: "0.00",
  balance_due: "1180.00",
  total_gross: "1010.00",
  total_discount: "10.00",
  total_taxable: "1000.00",
  total_cgst: "0.00",
  total_sgst: "0.00",
  total_igst: "179.60",
  total_cess: "0.00",
  total_tax: "179.60",
  round_off: "0.40",
  grand_total: "1180.00",
  amount_in_words: "Rupees One Thousand One Hundred Eighty Only",
  hsn_summary: [
    {
      hsn_sac: "8471",
      gst_rate_bps: 1800,
      cess_bps: 0,
      total_quantity: "2",
      taxable_value: "1000.00",
      cgst: "0.00",
      sgst: "0.00",
      igst: "179.60",
      cess: "0.00",
      total_tax: "179.60",
    },
  ],
  notes: "Deliver before 5 PM",
  status: "issued",
  issued_at: "2026-06-15T10:00:00Z",
  cancelled_at: null,
  cancel_reason: null,
  created_at: "2026-06-15T09:50:00Z",
  updated_at: "2026-06-15T10:00:00Z",
  workflow_status: "issued",
  workflow_expired: false,
  allowed_workflow_transitions: [],
  has_successor: false,
  commercial: null,
  created_by_agent: false,
  lines: [
    {
      id: "line-1",
      line_no: 1,
      item_id: "item-1",
      item_name_snapshot: "Industrial Barcode Scanner",
      item_sku_snapshot: "SCN-8471",
      hsn_sac_snapshot: "8471",
      unit_code_snapshot: "NOS",
      is_service_snapshot: false,
      quantity: "2",
      unit_price: "505.00",
      discount_kind: "amount",
      discount_value: 1000,
      discount_amount: "10.00",
      gross: "1010.00",
      taxable_value: "1000.00",
      gst_rate_bps: 1800,
      cess_bps: 0,
      tax_inclusive: false,
      treatment: "taxable",
      cgst: "0.00",
      sgst: "0.00",
      igst: "179.60",
      cess: "0.00",
      total_tax: "179.60",
      line_total: "1179.60",
      is_optional: false,
      packages: null,
      gross_weight: null,
      net_weight: null,
      batch_no: null,
      serial_no: null,
      expiry_date: null,
      condition_note: null,
    
      unit_conversion_ratio_thousandths: 1000,
      base_quantity_thousandths: 0,
      price_source: null,
      price_list_id: null,
      scheme_id: null,
      scheme_label: null,
      discount_detail: [],
      },
  ],
};

const stateNames = {
  "27": "Maharashtra",
  "29": "Karnataka",
};

const sampleEinvoiceRegistration: EinvoiceRegistrationDto = {
  id: "einv-1",
  invoice_id: sampleInvoice.id,
  business_id: "biz-1",
  irn: "a1b2c3d4".repeat(8),
  ack_no: "112010000000001",
  ack_date: "2026-06-15",
  signed_qr: "signed-qr-payload",
  doc_type: "sales_invoice",
  irp_doc_type: "INV",
  doc_number: sampleInvoice.doc_number,
  doc_date: sampleInvoice.doc_date,
  financial_year_id: "fy-1",
  supplier_gstin: "27AAPFU0939F1ZV",
  buyer_gstin: "29BGLPS1234A1Z5",
  portal_status: "ACT",
  jwt_kid: "kid-1",
  verification_status: "unverified_no_key",
  response_sha256: "abc123",
  imported_at: "2026-06-15T10:05:00Z",
  created_at: "2026-06-15T10:05:00Z",
  cancellation: null,
};

describe("Invoice PDF document definitions, UPI QR, and Indic fonts", () => {
  it("formats GST rates, mixed Devanagari text runs, and UPI payment URIs without floats", async () => {
    expect(formatBpsRate(1800)).toBe("18%");
    expect(formatBpsRate(250)).toBe("2.5%");

    const mixed = richPdfText("अपेक्स ट्रेडर्स (Apex)");
    expect(Array.isArray(mixed)).toBe(true);
    expect(mixed).toEqual([
      { text: "अपेक्स ट्रेडर्स ", font: "NotoSansDevanagari" },
      { text: "(Apex)" },
    ]);

    const upi = buildUpiPaymentUri({
      upiId: sampleBusiness.bank_upi_id,
      payeeName: "Tectune Enterprises",
      amount: sampleInvoice.grand_total,
      docNumber: sampleInvoice.doc_number,
    });
    expect(upi).toContain("pa=tectune%40hdfcbank");
    expect(upi).toContain("am=1180.00");
    expect(upi).toContain("cu=INR");

    const svg = await generateUpiQrSvg(upi ?? "");
    expect(svg).toContain("<svg");
  });

  it("matches snapshot for A4 Standard GST invoice definition (including HSN, round-off, amount in words, UPI QR)", () => {
    const docDef = buildInvoicePdfDefinition({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
      upiQrSvg: "<svg><rect width='10' height='10'/></svg>",
    });
    expect(docDef).toMatchSnapshot();
  });

  it("matches snapshot for A5 Compact and Thermal 80mm templates", () => {
    const a5 = buildInvoicePdfDefinition({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a5",
      copyLabel: "duplicate",
      upiQrSvg: "<svg><rect width='10' height='10'/></svg>",
    });
    const thermal = buildInvoicePdfDefinition({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "thermal80",
      copyLabel: "triplicate",
      upiQrSvg: "<svg><rect width='10' height='10'/></svg>",
    });
    expect(a5).toMatchSnapshot();
    expect(thermal).toMatchSnapshot();
  });

  it("applies CANCELLED watermark and Rule 53 original invoice details on notes", () => {
    const cancelledNote = buildInvoicePdfDefinition({
      invoice: {
        ...sampleInvoice,
        doc_type: "credit_note",
        doc_number: "CN/26-27/0003",
        linked_invoice_id: "inv-orig-1",
        linked_invoice_number: "INV/26-27/0001",
        linked_invoice_date: "2026-06-15",
        note_reason: "Damaged units returned",
        status: "cancelled",
        cancel_reason: "Duplicate entry",
        grand_total: "295.00",
        amount_in_words: "Rupees Two Hundred Ninety Five Only",
      },
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
    });
    expect(cancelledNote.watermark).toEqual({
      text: "CANCELLED",
      color: "#DC2626",
      opacity: 0.16,
      bold: true,
    });
    expect(JSON.stringify(cancelledNote)).toContain("CREDIT NOTE");
    expect(JSON.stringify(cancelledNote)).toContain("INV/26-27/0001");
    expect(JSON.stringify(cancelledNote)).toContain("Duplicate entry");
  });

  it.each([
    ["a4", "classic"],
    ["a4", "modern_blue"],
    ["a5", "tax_invoice_format"],
    ["thermal80", "classic"],
  ] as const)(
    "honors logo and signature overrides for %s / %s",
    (template, design) => {
      const issuerLogo = "data:image/png;base64,ISSUER";
      const customLogo = "data:image/png;base64,CUSTOM";
      const signature = "data:image/png;base64,SIGNATURE";
      const input = {
        invoice: sampleInvoice,
        business: { ...sampleBusiness, logo_data_url: issuerLogo },
        stateNames,
        template,
        design,
        copyLabel: "original" as const,
      };

      expect(JSON.stringify(buildInvoicePdfDefinition(input))).toContain(
        issuerLogo,
      );

      const hidden = buildInvoicePdfDefinition({
        ...input,
        logoDataUrl: null,
        signatureDataUrl: null,
      });
      expect(JSON.stringify(hidden)).not.toContain('"image":');

      const custom = JSON.stringify(
        buildInvoicePdfDefinition({
          ...input,
          logoDataUrl: customLogo,
          signatureDataUrl: signature,
        }),
      );
      expect(custom).toContain(customLogo);
      expect(custom).toContain(signature);
      expect(custom).not.toContain(issuerLogo);
    },
  );

  it("preserves authoritative round-off and Indian amount-in-words variants verbatim", () => {
    const cases: Array<{
      roundOff: string;
      expectedRoundOff: string;
      grandTotal: string;
      expectedGrandTotal: string;
      words: string;
    }> = [
      {
        roundOff: "0.49",
        expectedRoundOff: "₹0.49",
        grandTotal: "1180.00",
        expectedGrandTotal: "₹1,180.00",
        words: "Rupees One Thousand One Hundred Eighty Only",
      },
      {
        roundOff: "-0.49",
        expectedRoundOff: "-₹0.49",
        grandTotal: "1179.00",
        expectedGrandTotal: "₹1,179.00",
        words: "Rupees One Thousand One Hundred Seventy Nine Only",
      },
      {
        roundOff: "0.00",
        expectedRoundOff: "₹0.00",
        grandTotal: "1234567.89",
        expectedGrandTotal: "₹12,34,567.89",
        words:
          "Rupees Twelve Lakh Thirty Four Thousand Five Hundred Sixty Seven and Eighty Nine Paise Only",
      },
      {
        roundOff: "0.00",
        expectedRoundOff: "₹0.00",
        grandTotal: "0.00",
        expectedGrandTotal: "₹0.00",
        words: "Rupees Zero Only",
      },
    ];

    for (const c of cases) {
      const def = buildInvoicePdfDefinition({
        invoice: {
          ...sampleInvoice,
          round_off: c.roundOff,
          grand_total: c.grandTotal,
          amount_in_words: c.words,
        },
        business: sampleBusiness,
        stateNames,
        template: "a4",
        copyLabel: "original",
      });
      const serialized = JSON.stringify(def);
      expect(serialized).toContain(c.words);
      expect(serialized).toContain(c.expectedRoundOff);
      expect(serialized).toContain(c.expectedGrandTotal);
    }
  });

  it("renders valid %PDF- bytes offline with bundled NotoSans + NotoSansDevanagari fonts and UPI QR", async () => {
    const bytes = await generateSalesInvoicePdfBytes({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
    });
    expect(bytes.byteLength).toBeGreaterThan(5000);
    const header = new TextDecoder().decode(bytes.slice(0, 5));
    expect(header).toBe("%PDF-");
  });

  it("defaults goods to three copies and services to two, then combines them into one PDF", async () => {
    expect(defaultInvoiceCopies(sampleInvoice)).toEqual([
      "original",
      "duplicate",
      "triplicate",
    ]);
    const servicesOnly: SalesInvoiceDto = {
      ...sampleInvoice,
      lines: sampleInvoice.lines.map((line) => ({
        ...line,
        is_service_snapshot: true,
      })),
    };
    expect(defaultInvoiceCopies(servicesOnly)).toEqual([
      "original",
      "duplicate",
    ]);
    expect(resolveCopyBadge("duplicate", servicesOnly)).toBe(
      "DUPLICATE FOR SUPPLIER",
    );

    const copyLabels = ["original", "duplicate", "triplicate"] as const;
    const definition = buildInvoicePdfCopiesDefinition({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
      copyLabels,
      upiQrSvg: "<svg><rect width='10' height='10'/></svg>",
    });
    const serialized = JSON.stringify(definition);
    expect(serialized).toContain("ORIGINAL FOR RECIPIENT");
    expect(serialized).toContain("DUPLICATE FOR TRANSPORTER");
    expect(serialized).toContain("TRIPLICATE FOR SUPPLIER");
    expect(serialized.match(/"pageBreak":"before"/g)).toHaveLength(2);

    const bytes = await generateSalesInvoicePdfBytes({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
      copyLabels,
    });
    const pdfText = new TextDecoder().decode(bytes);
    expect(pdfText).toMatch(/\/Count\s+3\b/);
  });

  it("pdf_includes_einvoice_irn_and_signed_qr_for_a4_and_thermal", () => {
    const qrMarker = "<svg data-einvoice-qr='signed'/>";
    for (const template of ["a4", "thermal80"] as const) {
      const definition = buildInvoicePdfDefinition({
        invoice: sampleInvoice,
        business: sampleBusiness,
        stateNames,
        template,
        copyLabel: "original",
        einvoice: sampleEinvoiceRegistration,
        einvoiceQrSvg: qrMarker,
      });
      const serialized = JSON.stringify(definition);
      expect(serialized).toContain(sampleEinvoiceRegistration.irn);
      expect(serialized).toContain(sampleEinvoiceRegistration.ack_no);
      expect(serialized).toContain(sampleEinvoiceRegistration.ack_date);
      expect(serialized).toContain(qrMarker);
      expect(serialized).toContain(
        "Signature unverified — public key not available offline",
      );
    }

    // Every copy carries the block because the definition is built per copy.
    const copies = buildInvoicePdfCopiesDefinition({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
      copyLabels: ["original", "duplicate"],
      einvoice: sampleEinvoiceRegistration,
      einvoiceQrSvg: qrMarker,
    });
    const copyCount = JSON.stringify(copies).split(qrMarker).length - 1;
    expect(copyCount).toBe(2);

    // No registration means no block and no stray IRN.
    const withoutRegistration = JSON.stringify(
      buildInvoicePdfDefinition({
        invoice: sampleInvoice,
        business: sampleBusiness,
        stateNames,
        template: "a4",
        copyLabel: "original",
      }),
    );
    expect(withoutRegistration).not.toContain("e-Invoice");
    expect(withoutRegistration).not.toContain(
      sampleEinvoiceRegistration.irn,
    );
  });

  it("generates the signed QR SVG offline from the registration payload", async () => {
    const svg = await generateEinvoiceQrSvg(
      sampleEinvoiceRegistration.signed_qr,
    );
    expect(svg).toContain("<svg");
    expect(einvoiceQrDataUrl(svg)).toContain("data:image/svg+xml;charset=utf-8,");
  });
});

describe("EinvoicePrintBlock", () => {
  it("renders the IRN, acknowledgement, signed QR alt text and unverified label", () => {
    render(
      <EinvoicePrintBlock
        registration={sampleEinvoiceRegistration}
        qrSrc={einvoiceQrDataUrl("<svg/>")}
      />,
    );

    expect(screen.getByText("e-Invoice")).toBeInTheDocument();
    expect(screen.getByTestId("einvoice-irn")).toHaveTextContent(
      sampleEinvoiceRegistration.irn,
    );
    const ackLine = screen.getByText(/Ack No:/).closest("p");
    expect(ackLine).toHaveTextContent(sampleEinvoiceRegistration.ack_no);
    expect(ackLine).toHaveTextContent(sampleEinvoiceRegistration.ack_date);
    expect(
      screen.getByAltText(
        `Signed e-Invoice QR for IRN ${sampleEinvoiceRegistration.irn.slice(0, 12)}`,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Signature unverified — public key not available offline",
      ),
    ).toBeInTheDocument();
  });

  it("renders nothing when no registration is present", () => {
    const { container } = render(<EinvoicePrintBlock registration={null} />);
    expect(container).toBeEmptyDOMElement();
  });
});

describe("InvoicePrintPreviewDialog UI flow", () => {
  const signedInSession = {
    user: { id: "user-test", username: "owner" },
    can_signup: false,
  };

  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
  });

  it("opens preview modal from detail page, renders UPI QR and HSN summary, and triggers export_sales_invoice_pdf", async () => {
    const user = userEvent.setup();
    const exportedCalls: unknown[] = [];

    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_auth_session") return signedInSession;
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_states") {
        return [
          { code: "27", name: "Maharashtra", is_ut: false },
          { code: "29", name: "Karnataka", is_ut: false },
        ];
      }
      if (command === "get_business_settings") {
        return {
          profile: sampleBusiness,
          active_financial_year: {
            id: "fy-1",
            label: "2026-27",
            start_date: "2026-04-01",
            end_date: "2027-03-31",
            is_active: true,
            is_locked: false,
          },
          document_series: [],
        };
      }
      if (command === "get_document_layout") return null;
      if (command === "get_layout_default") return null;
      if (command === "get_sales_invoice") {
        return sampleInvoice;
      }
      if (command === "get_einvoice_registration") return null;
      if (command === "get_invoice_template_preference") {
        return { template_id: "classic" };
      }
      if (command === "export_sales_invoice_pdf") {
        exportedCalls.push(args);
        return {
          file_name: "INV-26-27-0001-a5-duplicate.pdf",
          relative_path: "exports/INV-26-27-0001-a5-duplicate.pdf",
          export_path:
            "C:/Users/demo/AppData/Roaming/Billify/exports/INV-26-27-0001-a5-duplicate.pdf",
          size_bytes: 14200,
        };
      }
      throw new Error(`Unexpected invoke: ${command}`);
    });

    const router = createMemoryRouter(routes, {
      initialEntries: ["/sales/inv-pdf-1"],
    });

    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );

    await screen.findByRole("heading", { name: "INV/26-27/0001" });
    await user.click(
      screen.getByRole("button", { name: "Preview invoice INV/26-27/0001" }),
    );
    expect(
      await screen.findByRole("heading", { name: "Invoice preview" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(screen.getByText("120%")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Share invoice" })).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Download invoice PDF" }),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Close" }));
    await user.click(screen.getByRole("button", { name: "Print" }));

    expect(
      await screen.findByRole("heading", { name: "Print & Export PDF" }),
    ).toBeInTheDocument();
    expect(
      await screen.findByAltText("UPI Payment QR code"),
    ).toBeInTheDocument();
    expect(screen.getByText("Tax Summary by HSN / SAC")).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Paper template"), "a5");
    await user.click(
      screen.getByRole("checkbox", { name: "ORIGINAL FOR RECIPIENT" }),
    );
    await user.click(
      screen.getByRole("checkbox", { name: "TRIPLICATE FOR SUPPLIER" }),
    );

    await user.click(screen.getByRole("button", { name: "Save PDF" }));

    await waitFor(() => expect(exportedCalls).toHaveLength(1));
    expect(JSON.stringify(exportedCalls[0])).toContain(
      '"copy_label":"duplicate"',
    );
    expect(
      await screen.findByText(/Saved INV-26-27-0001-a5-duplicate\.pdf/),
    ).toBeInTheDocument();

    // Switch to Thermal 80mm receipt -> uses compact overflow-hidden receipt table without wide 8-col headers
    await user.selectOptions(
      screen.getByLabelText("Paper template"),
      "thermal80",
    );
    const sheet = screen.getByTestId("invoice-print-sheet");
    expect(sheet.className).toContain("overflow-hidden");
    expect(sheet.className).toContain("max-w-[320px]");
    expect(screen.queryByText("Rate / Item")).not.toBeInTheDocument();
  });

  it("renders Modern Blue Banner template when configured as default in settings", async () => {
    const def = buildInvoicePdfDefinition({
      invoice: sampleInvoice,
      business: sampleBusiness,
      stateNames,
      template: "a4",
      copyLabel: "original",
      design: "modern_blue",
      upiQrSvg: "<svg><rect width='10' height='10'/></svg>",
    });
    const serialized = JSON.stringify(def);
    expect(serialized).toContain("#0B74E5");
    expect(serialized).toContain("Balance Due");
    expect(serialized).toContain("BANK AND UPI DETAILS");

    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_auth_session") return signedInSession;
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_states") {
        return [
          { code: "27", name: "Maharashtra", is_ut: false },
          { code: "29", name: "Karnataka", is_ut: false },
        ];
      }
      if (command === "get_business_settings") {
        return {
          profile: sampleBusiness,
          active_financial_year: {
            id: "fy-1",
            label: "2026-27",
            start_date: "2026-04-01",
            end_date: "2027-03-31",
            is_active: true,
            is_locked: false,
          },
          document_series: [],
        };
      }
      if (command === "get_document_layout") return null;
      if (command === "get_layout_default") return null;
      if (command === "get_sales_invoice") {
        return sampleInvoice;
      }
      if (command === "get_einvoice_registration") return null;
      if (command === "get_invoice_template_preference") {
        return { template_id: "modern_blue" };
      }
      throw new Error(`Unexpected invoke: ${command}`);
    });

    const router = createMemoryRouter(routes, {
      initialEntries: ["/sales/inv-pdf-1"],
    });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );

    await screen.findByRole("heading", { name: "INV/26-27/0001" });
    await user.click(screen.getByRole("button", { name: "Print" }));

    expect(await screen.findByText("Balance Due")).toBeInTheDocument();
    expect(screen.getByText("Billed To")).toBeInTheDocument();
    expect(screen.getByTestId("invoice-print-sheet")).toHaveAttribute(
      "data-design",
      "modern_blue",
    );
  });

  it("supports all 7 attached templates, EarlyPay integer math, dynamic accent color, and inline template editing", async () => {
    const early = computeEarlyPayExact("1180.00", "2.5");
    expect(early).toEqual({
      discountAmount: "29.50",
      payableAmount: "1150.50",
    });

    const templates: Array<{
      id: InvoiceDesignTemplate;
      expectedText: string;
    }> = [
      { id: "tax_gst_bill", expectedText: "Amount Chargeable (in words)" },
      { id: "tax_invoice_format", expectedText: "E-way Bill No" },
      { id: "construction_work", expectedText: "Bank Account Details" },
      { id: "proforma_invoice", expectedText: "EarlyPay Amount" },
      { id: "quotation", expectedText: "Quotation#" },
      { id: "delivery_challan", expectedText: "Expected return" },
      { id: "purchase_order", expectedText: "Purchase Order No#" },
    ];

    const customMeta = emptyTemplateMeta({
      destination: "Pune Hub",
      eway_bill_no: "331001234567",
      early_pay_discount_pct: "5",
      early_pay_cutoff: "2026-06-25",
      country_of_supply: "India",
      ecommerce_operator: "Amazon India",
    });

    for (const tpl of templates) {
      const def = buildPrintablePdfDefinition({
        doc: {
          ...mapSalesDtoToPrintable(sampleInvoice, sampleBusiness, customMeta),
          docType:
            tpl.id === "purchase_order"
              ? "purchase_order"
              : tpl.id === "delivery_challan"
                ? "delivery_challan"
                : tpl.id === "proforma_invoice"
                  ? "proforma_invoice"
                  : tpl.id === "quotation"
                    ? "quotation"
                    : "sales_invoice",
        },
        business: sampleBusiness,
        stateNames,
        design: tpl.id,
        template: "a4",
        copyLabel: "original",
        accentColor: "#C026D3",
        docTitle:
          tpl.id === "purchase_order"
            ? "Purchase Order"
            : tpl.id === "delivery_challan"
              ? "Delivery Challan"
              : tpl.id === "proforma_invoice"
                ? "Proforma Invoice"
                : tpl.id === "quotation"
                  ? "Quotation"
                  : "TAX INVOICE",
        logoDataUrl: null,
        signatureDataUrl: null,
        upiQrSvg: null,
        meta: customMeta,
      });
      const serialized = JSON.stringify(def);
      expect(serialized).toContain("#C026D3");
      expect(serialized).toContain(tpl.expectedText);
    }

    const poBytes = await generatePrintableDocumentPdfBytes({
      doc: mapSalesDtoToPrintable(sampleInvoice, sampleBusiness, customMeta),
      business: sampleBusiness,
      stateNames,
      design: "purchase_order",
      template: "a4",
      copyLabel: "original",
      accentColor: "#C026D3",
      docTitle: "Purchase Order",
      logoDataUrl: null,
      signatureDataUrl: null,
      meta: customMeta,
    });
    expect(new TextDecoder().decode(poBytes.slice(0, 5))).toBe("%PDF-");

    const user = userEvent.setup();
    const savedConfigs: unknown[] = [];

    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_auth_session") return signedInSession;
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_states") {
        return [
          { code: "27", name: "Maharashtra", is_ut: false },
          { code: "29", name: "Karnataka", is_ut: false },
        ];
      }
      if (command === "get_business_settings") {
        return {
          profile: sampleBusiness,
          active_financial_year: {
            id: "fy-1",
            label: "2026-27",
            start_date: "2026-04-01",
            end_date: "2027-03-31",
            is_active: true,
            is_locked: false,
          },
          document_series: [],
        };
      }
      if (command === "get_document_layout") return null;
      if (command === "get_layout_default") return null;
      if (command === "get_sales_invoice") {
        return sampleInvoice;
      }
      if (command === "get_einvoice_registration") return null;
      if (command === "get_invoice_template_preference") {
        return { template_id: "tax_invoice_format" };
      }
      if (command === "get_template_design_settings") {
        return {
          default_sales_template: "tax_invoice_format",
          accent_color: "#475569",
          signature_data_url: null,
          website: null,
          bank_account_holder: null,
          bank_account_type: "Current",
          country_of_supply: "India",
          default_declaration: "Declaration",
          default_cheque_note: "",
          saved_presets_json: "{}",
        };
      }
      if (command === "get_document_template_config") {
        return null;
      }
      if (command === "save_document_template_config") {
        savedConfigs.push(args);
        const inp = (args as { input: Record<string, unknown> }).input;
        return {
          id: "cfg-1",
          doc_scope: inp.doc_scope,
          doc_id: inp.doc_id,
          template_id: inp.template_id,
          accent_color: inp.accent_color,
          document_title: inp.document_title,
          meta_json: inp.meta_json,
          logo_mode: inp.logo_mode,
          logo_data_url: inp.logo_data_url,
          signature_mode: inp.signature_mode,
          signature_data_url: inp.signature_data_url,
          created_at: "2026-06-15T10:00:00Z",
          updated_at: "2026-06-15T10:05:00Z",
        };
      }
      throw new Error(`Unexpected invoke: ${command}`);
    });

    const router = createMemoryRouter(routes, {
      initialEntries: ["/sales/inv-pdf-1"],
    });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );

    await screen.findByRole("heading", { name: "INV/26-27/0001" });
    await user.click(screen.getByRole("button", { name: "Print" }));

    expect(await screen.findByTestId("invoice-print-sheet")).toHaveAttribute(
      "data-design",
      "tax_invoice_format",
    );

    await user.click(
      screen.getByRole("button", { name: "Edit template data" }),
    );
    const titleInput = screen.getByLabelText("Tax invoice title");
    await user.clear(titleInput);
    await user.type(titleInput, "ORIGINAL TAX BILL");

    await user.click(
      screen.getByRole("button", { name: "Save template changes" }),
    );

    await waitFor(() => expect(savedConfigs).toHaveLength(1));
    expect(JSON.stringify(savedConfigs[0])).toContain("ORIGINAL TAX BILL");
  });
});
