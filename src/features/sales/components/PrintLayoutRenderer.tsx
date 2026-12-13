import { Suspense } from "react";
import { resolveAccentPalette } from "../pdf/template-model";
import {
  legacyLayoutIds,
  printLayoutRegistry,
  type PrintLayoutId,
} from "./printLayoutRegistry";
import type { DynamicDocumentTemplateRendererProps } from "./printLayoutTypes";

export function DynamicDocumentTemplateRenderer({
  design,
  ...props
}: DynamicDocumentTemplateRendererProps) {
  let id: PrintLayoutId = legacyLayoutIds[design];
  // Legacy previews without a sales DTO use the printable-model equivalents.
  if (!props.rawSalesInvoice) {
    if (id === "LAY-CLS") id = "LAY-TGB";
    if (id === "LAY-MBL") id = "LAY-CWI";
  }
  const { Component } = printLayoutRegistry[id];
  return (
    <Suspense fallback={null}>
      <Component
        {...props}
        design={design}
        palette={resolveAccentPalette(props.accentColor)}
      />
    </Suspense>
  );
}

type PrintLayoutRendererProps = Readonly<
  Omit<
    DynamicDocumentTemplateRendererProps,
    "design" | "editMode" | `on${string}`
  > & { layoutId: PrintLayoutId }
>;
export function PrintLayoutRenderer({
  layoutId,
  ...props
}: PrintLayoutRendererProps) {
  return (
    <DynamicDocumentTemplateRenderer
      {...props}
      design={printLayoutRegistry[layoutId].design}
      editMode={false}
    />
  );
}
