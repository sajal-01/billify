import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import type { PropsWithChildren } from "react";
import { expect, it, vi } from "vitest";
import {
  commands,
  type LayoutDefaultOwner,
  type LayoutDocument,
} from "@/types/generated/bindings";
import {
  defaultForType,
  templateForConfigWrite,
  useEditorLayout,
} from "./editor-layout";
import { LayoutDefaultSetting } from "./LayoutDefaultSetting";

vi.mock("@/types/generated/bindings", () => ({
  commands: {
    getDocumentLayout: vi.fn(),
    getLayoutDefault: vi.fn(),
    setLayoutDefault: vi.fn(),
  },
}));
function provider() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return ({ children }: PropsWithChildren) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
}

it("matches insert-trigger document types, skipping incompatible party layouts", () => {
  expect(defaultForType("sales_invoice", "LAY-CWI", "LAY-CLS")).toBe("LAY-CWI");
  expect(defaultForType("quotation", "LAY-CLS", "LAY-QTN")).toBe("LAY-QTN");
  expect(defaultForType("purchase_order", "LAY-PUR", null)).toBe("LAY-PUR");
  for (const type of [
    "credit_note",
    "debit_note",
    "purchase_return",
    "purchase_bill",
  ]) {
    expect(defaultForType(type, "LAY-TIF", "LAY-PUR")).toBeNull();
  }
});

it.each<LayoutDocument>([{ sales: "s" }, { purchase: "p" }])(
  "does not apply current owner defaults to historical NULLs: %o",
  async (document) => {
    vi.mocked(commands.getDocumentLayout).mockResolvedValue({
      status: "ok",
      data: null,
    });
    const { result } = renderHook(
      () => useEditorLayout(document, "b", "p", "sales_invoice"),
      { wrapper: provider() },
    );
    await waitFor(() =>
      expect(commands.getDocumentLayout).toHaveBeenCalledWith(document),
    );
    expect(result.current).toBeNull();
    expect(commands.getLayoutDefault).not.toHaveBeenCalled();
  },
);

it("skips an untouched config, preserves explicit choices, and reads the inserted snapshot for metadata-only saves", async () => {
  const document = { sales: "new" };
  expect(
    await templateForConfigWrite(document, null, false, "classic"),
  ).toBeNull();
  expect(
    await templateForConfigWrite(document, "quotation", false, "classic"),
  ).toBe("quotation");
  expect(commands.getDocumentLayout).not.toHaveBeenCalled();
  vi.mocked(commands.getDocumentLayout).mockResolvedValueOnce({
    status: "ok",
    data: "LAY-MBL",
  });
  expect(await templateForConfigWrite(document, null, true, "classic")).toBe(
    "modern_blue",
  );
  expect(commands.getDocumentLayout).toHaveBeenCalledWith(document);
});

it.each<LayoutDefaultOwner>([{ business: "b" }, { party: "p" }])(
  "loads, changes and clears a default for %o",
  async (owner) => {
    vi.mocked(commands.getLayoutDefault).mockResolvedValue({
      status: "ok",
      data: "LAY-CLS",
    });
    vi.mocked(commands.setLayoutDefault).mockResolvedValue({
      status: "ok",
      data: null,
    });
    render(<LayoutDefaultSetting owner={owner} />, { wrapper: provider() });
    const select = screen.getByRole("combobox", {
      name: /Default print layout/,
    });
    await waitFor(() => expect(select).toHaveValue("LAY-CLS"));
    fireEvent.change(select, { target: { value: "LAY-TIF" } });
    await waitFor(() => expect(select).toHaveValue("LAY-TIF"));
    expect(commands.setLayoutDefault).toHaveBeenCalledWith(owner, "LAY-TIF");
    fireEvent.change(select, { target: { value: "" } });
    await waitFor(() => expect(select).toHaveValue(""));
    expect(commands.setLayoutDefault).toHaveBeenCalledWith(owner, null);
  },
);
