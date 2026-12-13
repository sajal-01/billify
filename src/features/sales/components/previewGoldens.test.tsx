import { render, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { DynamicDocumentTemplateRenderer } from "./InvoicePreviewLayouts";
import { sampleBusiness, sampleInvoice, stateNames } from "./preview.fixture";
import {
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
} from "../pdf/template-model";

const meta = emptyTemplateMeta();
const doc = mapSalesDtoToPrintable(sampleInvoice, sampleBusiness, meta);

it.each([
  "tax_gst_bill",
  "tax_invoice_format",
  "classic",
  "modern_blue",
] as const)("preserves the issued invoice preview for %s", async (design) => {
  const { container } = render(
    <DynamicDocumentTemplateRenderer
      design={design}
      doc={doc}
      rawSalesInvoice={sampleInvoice}
      business={sampleBusiness}
      stateNames={stateNames}
      meta={meta}
      docTitle="Tax Invoice"
      copyBadge="Original"
      accentColor="#24528a"
      safeLogo={null}
      safeSignature={null}
      qrImgSrc={null}
      logoMode="default"
      signatureMode="default"
      editMode={false}
    />,
  );
  await waitFor(() =>
    expect(container.textContent).toContain("Industrial Barcode Scanner"),
  );
  expect(container.firstElementChild).toMatchSnapshot();
});

function invoiceWithLines(count: number) {
  const base = sampleInvoice.lines[0]!;
  return {
    ...sampleInvoice,
    lines: Array.from({ length: count }, (_, index) => ({
      ...base,
      id: `line-${index + 1}`,
      line_no: index + 1,
      item_name_snapshot: `Line item ${index + 1}`,
    })),
  };
}

it.each([3, 60])(
  "renders LAY-TGB with %i lines",
  async (count) => {
    const invoice = invoiceWithLines(count);
    const printable = mapSalesDtoToPrintable(invoice, sampleBusiness, meta);
    const { container } = render(
      <DynamicDocumentTemplateRenderer
        design="tax_gst_bill"
        doc={printable}
        rawSalesInvoice={invoice}
        business={sampleBusiness}
        stateNames={stateNames}
        meta={meta}
        docTitle="Tax Invoice"
        copyBadge="Original"
        accentColor="#000000"
        safeLogo={null}
        safeSignature={null}
        qrImgSrc={null}
        logoMode="default"
        signatureMode="default"
        editMode={false}
      />,
    );
    await waitFor(() =>
      expect(container.textContent).toContain("Line item 1"),
    );
    expect(container.firstElementChild).toMatchSnapshot();
  },
);

it.each([
  ["classic", 3],
  ["classic", 60],
  ["modern_blue", 3],
  ["modern_blue", 60],
] as const)("renders %s with %i lines", async (design, count) => {
  const invoice = invoiceWithLines(count);
  const printable = mapSalesDtoToPrintable(invoice, sampleBusiness, meta);
  const { container } = render(
    <DynamicDocumentTemplateRenderer
      design={design}
      doc={printable}
      rawSalesInvoice={invoice}
      business={sampleBusiness}
      stateNames={stateNames}
      meta={meta}
      docTitle="TAX INVOICE"
      copyBadge="ORIGINAL FOR RECIPIENT"
      accentColor="#1D4ED8"
      safeLogo={null}
      safeSignature={null}
      qrImgSrc={null}
      logoMode="default"
      signatureMode="default"
      editMode={false}
    />,
  );
  await waitFor(() =>
    expect(container.textContent).toContain("Line item 1"),
  );
  expect(container.firstElementChild).toMatchSnapshot();
});

it("shows balance due after receipts are allocated on LAY-MBL", async () => {
  const invoice = {
    ...sampleInvoice,
    settled_amount: "500.00",
    balance_due: "680.00",
  };
  const printable = mapSalesDtoToPrintable(invoice, sampleBusiness, meta);
  const { container } = render(
    <DynamicDocumentTemplateRenderer
      design="modern_blue"
      doc={printable}
      rawSalesInvoice={invoice}
      business={sampleBusiness}
      stateNames={stateNames}
      meta={meta}
      docTitle="TAX INVOICE"
      copyBadge="ORIGINAL FOR RECIPIENT"
      accentColor="#0B74E5"
      safeLogo={null}
      safeSignature={null}
      qrImgSrc={null}
      logoMode="default"
      signatureMode="default"
      editMode={false}
    />,
  );
  await waitFor(() =>
    expect(container.textContent).toContain("Industrial Barcode Scanner"),
  );
  expect(container.textContent).toContain("Balance Due");
  expect(container.textContent).toContain("₹680.00");
  expect(container.textContent).toContain("Received / Adjusted");
  expect(container.textContent).toContain("₹500.00");
});

it.each([
  [
    "all cells",
    {
      transporter_name: "Sagar Transport",
      transporter_id: "27AAPFU0939F1ZV",
      transport_mode: "road",
      vehicle_no: "MH12AB1234",
      vehicle_type: "regular",
      driver_name: "Ravi",
      driver_mobile: "9876543210",
      transport_doc_type: "lr",
      transport_doc_no: "LR-001",
      transport_doc_date: "2026-06-14",
      dispatch_from: "Pune",
      destination: "Bengaluru",
      eway_bill_no: "123456789012",
      eway_bill_valid_until: "2026-06-20",
      supplier_ref: "SUP-1",
      other_ref: "REF-1",
      distance_km: 840,
    },
  ],
  [
    "half cells",
    {
      transporter_name: "Sagar Transport",
      transporter_id: null,
      transport_mode: "road",
      vehicle_no: "MH12AB1234",
      vehicle_type: "regular",
      driver_name: null,
      driver_mobile: null,
      transport_doc_type: null,
      transport_doc_no: null,
      transport_doc_date: null,
      dispatch_from: null,
      destination: "Bengaluru",
      eway_bill_no: null,
      eway_bill_valid_until: null,
      supplier_ref: null,
      other_ref: null,
      distance_km: null,
    },
  ],
  ["none", null],
] as const)("renders LAY-TIF with %s", async (label, transport) => {
  const invoice = {
    ...sampleInvoice,
    customer_po_no: transport ? "PO-77" : null,
    payment_mode: transport ? "neft_rtgs" : null,
    transport,
  };
  const printable = mapSalesDtoToPrintable(invoice, sampleBusiness, meta);
  const { container } = render(
    <DynamicDocumentTemplateRenderer
      design="tax_invoice_format"
      doc={printable}
      rawSalesInvoice={invoice}
      business={sampleBusiness}
      stateNames={stateNames}
      meta={meta}
      docTitle="Tax Invoice"
      copyBadge="Original"
      accentColor="#000000"
      safeLogo={null}
      safeSignature={null}
      qrImgSrc={null}
      logoMode="default"
      signatureMode="default"
      editMode={false}
    />,
  );
  await waitFor(() =>
    expect(container.textContent).toContain("Industrial Barcode Scanner"),
  );
  expect(container.firstElementChild).toMatchSnapshot();
  void label;
});

it("renders a Bill of Supply without tax rows", async () => {
  const invoice = {
    ...sampleInvoice,
    document_kind: "bill_of_supply",
    tax_regime: "no_tax",
    total_cgst: "0.00",
    total_sgst: "0.00",
    total_igst: "0.00",
    total_cess: "0.00",
    total_tax: "0.00",
    grand_total: "1000.00",
    amount_in_words: "Rupees One Thousand Only",
  };
  const printable = mapSalesDtoToPrintable(invoice, sampleBusiness, meta);
  const { container } = render(
    <DynamicDocumentTemplateRenderer
      design="tax_gst_bill"
      doc={printable}
      rawSalesInvoice={invoice}
      business={sampleBusiness}
      stateNames={stateNames}
      meta={meta}
      docTitle="Bill of Supply"
      copyBadge="Original"
      accentColor="#000000"
      safeLogo={null}
      safeSignature={null}
      qrImgSrc={null}
      logoMode="default"
      signatureMode="default"
      editMode={false}
    />,
  );
  await waitFor(() =>
    expect(container.textContent).toContain("Bill of Supply"),
  );
  expect(container.textContent).toContain(
    "Tax not applicable — Bill of Supply",
  );
  expect(container.textContent).not.toContain("ADD CGST");
  expect(container.firstElementChild).toMatchSnapshot();
});
