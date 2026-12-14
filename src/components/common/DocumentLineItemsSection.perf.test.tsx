// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

/**
 * P12 performance smoke test for DocumentLineItemsSection.
 *
 * The editor pages watch the whole form (`useWatch({ control })`), so a single
 * qty keystroke re-renders the editor and, historically, every line row.
 *
 * This harness mirrors that shape: `useForm` + `useFieldArray` + a whole-form
 * `useWatch`, with the real `DocumentLineItemsSection`. Each iteration commits
 * one qty change through `fireEvent.change` inside `act` and records:
 *   - wall clock around the change (performance.now), and
 *   - React Profiler `actualDuration` for the resulting commit.
 *
 * The medians are console.logged so they can be copied into
 * docs/audit/12-perf.md. Thresholds are deliberately generous (jsdom is much
 * slower than the webview) so this stays a regression smoke test, not a
 * benchmark.
 */

import {
  act,
  fireEvent,
  render,
  type RenderResult,
} from "@testing-library/react";
import {
  Profiler,
  useMemo,
  type ProfilerOnRenderCallback,
} from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";
import { afterEach, describe, expect, it } from "vitest";
import {
  DocumentLineItemsSection,
  type DocumentLineErrors,
  type DocumentLinePreviewTotal,
  type DocumentLineSummary,
} from "./DocumentLineItemsSection";

interface PerfLine {
  item_name: string;
  hsn_sac: string;
  quantity: string;
  unit_price: string;
  discount_kind: "none" | "percent" | "amount";
  discount_value: string;
  treatment: string;
  tax_inclusive: boolean;
}

interface PerfForm {
  invoice_discount_pct: string;
  lines: PerfLine[];
}

const ITERATIONS = 5;
const ROW_INDENT = 60;

function makeLines(count: number): PerfLine[] {
  return Array.from({ length: count }, (_, idx) => ({
    item_name: `Perf item ${idx + 1}`,
    hsn_sac: "8471",
    quantity: "1",
    unit_price: "100.00",
    discount_kind: "none",
    discount_value: "0",
    treatment: "taxable",
    tax_inclusive: false,
  }));
}

/**
 * Mirrors the editor: a whole-form watch re-renders the harness on every
 * keystroke, while every register callback is a fresh closure per render.
 */
function PerfHarness({
  lineCount,
  onRender,
}: {
  lineCount: number;
  onRender: ProfilerOnRenderCallback;
}) {
  const { control, register } = useForm<PerfForm>({
    defaultValues: {
      invoice_discount_pct: "0",
      lines: makeLines(lineCount),
    },
  });
  const { fields, append, remove } = useFieldArray({
    control,
    name: "lines",
  });
  const watched = useWatch({ control });

  const lines = useMemo(
    () => (watched.lines ?? []) as Array<PerfLine | undefined>,
    [watched.lines],
  );

  // Decimal strings only; the real app takes these from Rust.
  const previewLines = useMemo<DocumentLinePreviewTotal[]>(
    () =>
      lines.map((line) => ({
        line_total: `${line?.quantity ?? "0"}.00`,
      })),
    [lines],
  );

  const summaryLines = useMemo<Array<DocumentLineSummary | undefined>>(
    () =>
      lines.map((line) => ({
        item_name: line?.item_name,
        hsn_sac: line?.hsn_sac,
        discount_kind: line?.discount_kind,
      })),
    [lines],
  );

  const lineErrors: { [idx: number]: DocumentLineErrors } = {};

  return (
    <Profiler id="line-items-editor" onRender={onRender}>
      <DocumentLineItemsSection
        fields={fields}
        lines={summaryLines}
        lineErrors={lineErrors}
        previewLines={previewLines}
        invoiceDiscountPctProps={register("invoice_discount_pct")}
        onApplyInvoiceDiscount={() => undefined}
        onAddLine={() =>
          append({
            item_name: "",
            hsn_sac: "",
            quantity: "1",
            unit_price: "0.00",
            discount_kind: "none",
            discount_value: "0",
            treatment: "taxable",
            tax_inclusive: false,
          })
        }
        onRemoveLine={remove}
        onPickItem={() => undefined}
        registerQuantity={(idx) => register(`lines.${idx}.quantity`)}
        onQtyRef={() => undefined}
        registerUnitPrice={(idx) => register(`lines.${idx}.unit_price`)}
        registerDiscountKind={(idx) =>
          register(`lines.${idx}.discount_kind`)
        }
        registerDiscountValue={(idx) =>
          register(`lines.${idx}.discount_value`)
        }
        registerTreatment={(idx) => register(`lines.${idx}.treatment`)}
        registerTaxInclusive={(idx) =>
          register(`lines.${idx}.tax_inclusive`)
        }
      />
    </Profiler>
  );
}

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[middle]
    : (sorted[middle - 1] + sorted[middle]) / 2;
}

function round(value: number): number {
  return Math.round(value * 100) / 100;
}

interface Measurement {
  wallMs: number[];
  profilerMs: number[];
}

async function measure(lineCount: number): Promise<{
  result: RenderResult;
  measurement: Measurement;
}> {
  const measurement: Measurement = { wallMs: [], profilerMs: [] };
  let currentCommit: number[] = [];
  const onRender: ProfilerOnRenderCallback = (
    _id,
    _phase,
    actualDuration,
  ) => {
    currentCommit.push(actualDuration);
  };

  const result = render(
    <PerfHarness lineCount={lineCount} onRender={onRender} />,
  );

  // Warm-up commit so lazily-created caches do not pollute the median.
  currentCommit = [];
  const warmUp = document.getElementById(
    "line_qty_0",
  ) as HTMLInputElement | null;
  expect(warmUp).not.toBeNull();
  await act(async () => {
    fireEvent.change(warmUp as HTMLInputElement, {
      target: { value: "2" },
    });
  });

  for (let iteration = 0; iteration < ITERATIONS; iteration += 1) {
    const input = document.getElementById(
      "line_qty_0",
    ) as HTMLInputElement | null;
    expect(input).not.toBeNull();
    const nextValue = String(iteration + 3);

    currentCommit = [];
    let elapsed = 0;
    await act(async () => {
      const startedAt = performance.now();
      fireEvent.change(input as HTMLInputElement, {
        target: { value: nextValue },
      });
      elapsed = performance.now() - startedAt;
    });

    measurement.wallMs.push(elapsed);
    measurement.profilerMs.push(
      currentCommit.length > 0 ? Math.max(...currentCommit) : 0,
    );
  }

  return { result, measurement };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("DocumentLineItemsSection P12 performance smoke test", () => {
  it.each([50, 200])(
    "commits one qty keystroke within budget at %i lines",
    async (lineCount) => {
      // Keep each rendered tree height above the virtualisation threshold so
      // the 200-line case exercises the real large-document path.
      document.body.style.minHeight = `${lineCount * ROW_INDENT}px`;

      const { result, measurement } = await measure(lineCount);

      const wallMedian = median(measurement.wallMs);
      const profilerMedian = median(measurement.profilerMs);

      // Copy these into docs/audit/12-perf.md.
      console.log(
        `[P12 perf] ${lineCount} lines | qty change median: ` +
          `${round(wallMedian)} ms (raw ${measurement.wallMs
            .map(round)
            .join(", ")}) | Profiler actualDuration median: ` +
          `${round(profilerMedian)} ms (raw ${measurement.profilerMs
            .map(round)
            .join(", ")})`,
      );

      result.unmount();

      const budgetMs = lineCount >= 200 ? 250 : 120;
      expect(
        wallMedian,
        `${lineCount}-line qty commit took ${round(wallMedian)} ms ` +
          `(budget ${budgetMs} ms)`,
      ).toBeLessThan(budgetMs);
    },
    60_000,
  );
});
