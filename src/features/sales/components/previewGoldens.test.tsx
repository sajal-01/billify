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
