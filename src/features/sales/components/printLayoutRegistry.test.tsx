import { render, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import ts from "typescript";
import { PrintLayoutRenderer } from "./PrintLayoutRenderer";
import { legacyLayoutIds, printLayoutRegistry } from "./printLayoutRegistry";
import { sampleBusiness, sampleInvoice, stateNames } from "./preview.fixture";
import {
  emptyTemplateMeta,
  mapSalesDtoToPrintable,
} from "../pdf/template-model";

it("advertises the paper sizes each layout can actually render", () => {
  for (const [id, entry] of Object.entries(printLayoutRegistry)) {
    if (id === "LAY-PUR") {
      expect(entry.supportedPaper).toEqual(["A4", "A5"]);
    } else {
      expect(entry.supportedPaper).toEqual(["A4", "A5", "THERMAL80"]);
    }
  }
});

it("keeps layout modules independent of form hooks, stores, and write commands", () => {
  const modules = import.meta.glob<string>(
    [
      "./templates/**/*.{ts,tsx}",
      "./InvoicePreviewLayouts.tsx",
      "./PrintLayoutRenderer.tsx",
      "./printLayoutRegistry.ts",
      "./printLayoutTypes.ts",
    ],
    { eager: true, query: "?raw", import: "default" },
  );
  const allowed = new Set([
    "react",
    "@/lib/format",
    "@/types/generated/bindings",
    "@/features/sales/pdf/indic-text",
    "@/features/sales/pdf/invoice-doc-def",
    "@/features/sales/pdf/template-model",
    "../pdf/template-model",
    "@/features/sales/components/templates/TemplateSharedParts",
    "./printLayoutRegistry",
    "./printLayoutTypes",
    "../printLayoutTypes",
    "./PrintLayoutRenderer",
  ]);
  for (const [file, source] of Object.entries(modules)) {
    for (const { fileName } of ts.preProcessFile(source, true, true)
      .importedFiles) {
      // Only allow relative template imports when their own source is also checked.
      const local = new URL(
        fileName,
        new URL(file, "file:///components/"),
      ).pathname.replace("/components/", "./");
      expect(
        allowed.has(fileName) ||
          `${local}.tsx` in modules ||
          `${local}.ts` in modules,
        `${file} imports ${fileName}`,
      ).toBe(true);
    }
  }
});

it("switches through every registered preview without inputs or document changes", async () => {
  const meta = emptyTemplateMeta();
  const props = {
    doc: mapSalesDtoToPrintable(sampleInvoice, sampleBusiness, meta),
    rawSalesInvoice: sampleInvoice,
    business: sampleBusiness,
    stateNames,
    meta,
    docTitle: "Tax Invoice",
    copyBadge: "Original",
    accentColor: "#24528a",
    safeLogo: null,
    safeSignature: null,
    qrImgSrc: null,
    logoMode: "hidden",
    signatureMode: "hidden",
  } as const;
  const before = structuredClone(props);
  const view = render(<></>);
  for (const [legacy, id] of Object.entries(legacyLayoutIds)) {
    expect(printLayoutRegistry[id].design).toBe(legacy);
    view.rerender(<PrintLayoutRenderer layoutId={id} {...props} />);
    await waitFor(() =>
      expect(view.container).toHaveTextContent("Industrial Barcode Scanner"),
    );
    expect(
      view.container.querySelector(
        "input,select,textarea,form,[contenteditable=true]",
      ),
    ).toBeNull();
    expect(props).toEqual(before);
    view.rerender(<></>);
  }
});
