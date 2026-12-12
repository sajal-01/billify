// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useRef, useState } from "react";
import { Popover } from "@base-ui/react/popover";
import { InfoIcon } from "lucide-react";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet";
import {
  TEMPLATE_CATALOG,
  type InvoiceDesignTemplate,
  type TemplateCatalogEntry,
} from "@/features/sales/pdf/template-model";
import { MiniTemplateThumbnail } from "@/features/settings/components/TemplateGalleryPreview";
import { TemplatePreviewCanvas } from "@/features/settings/components/TemplatePreviewCanvas";

function TemplateInfo({ template }: { template: TemplateCatalogEntry }) {
  return (
    <Popover.Root>
      <Popover.Trigger
        type="button"
        aria-label={`About ${template.name}`}
        openOnHover
        delay={2000}
        className="relative z-10 inline-flex size-7 min-h-0 min-w-0 shrink-0 items-center justify-center rounded-full border-0 p-0 text-foreground outline-none hover:bg-muted focus-visible:bg-accent"
      >
        <InfoIcon aria-hidden="true" className="size-5" strokeWidth={2.75} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner sideOffset={6} className="z-50">
          <Popover.Popup className="w-72 max-w-[calc(100vw-2rem)] rounded-md border bg-popover p-3 text-sm text-popover-foreground shadow-md">
            <Popover.Title className="font-heading font-semibold">
              {template.purpose}
            </Popover.Title>
            <Popover.Description className="mt-1 mb-0 text-xs text-muted-foreground">
              {template.description}
            </Popover.Description>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

interface InvoiceTemplateGalleryProps {
  selectedTemplate: InvoiceDesignTemplate;
  accentColor: string;
  selectionDisabled: boolean;
  onSelectDefault: (
    template: TemplateCatalogEntry,
  ) => boolean | Promise<boolean>;
}

export function InvoiceTemplateGallery({
  selectedTemplate,
  accentColor,
  selectionDisabled,
  onSelectDefault,
}: InvoiceTemplateGalleryProps) {
  const [preview, setPreview] = useState<TemplateCatalogEntry | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const previewTrigger = useRef<HTMLButtonElement>(null);
  const previewViewport = useRef<HTMLDivElement>(null);
  const sortedTemplates = [...TEMPLATE_CATALOG].sort(
    (a, b) =>
      Number(b.id === selectedTemplate) - Number(a.id === selectedTemplate),
  );

  return (
    <>
      <fieldset className="border-0 p-0">
        <legend className="sr-only">
          Default sales invoice design template
        </legend>
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {sortedTemplates.map((template) => {
            const selected = selectedTemplate === template.id;
            return (
              <div
                key={template.id}
                className={`group/card relative isolate flex flex-col gap-3 rounded-lg border p-3.5 transition-colors ${
                  selected
                    ? "border-primary bg-primary/5 ring-2 ring-primary/30"
                    : "border-border bg-card hover:border-primary/50"
                }`}
              >
                <div className="flex items-start gap-2">
                  <TemplateInfo template={template} />
                  <input
                    type="radio"
                    name="default_sales_invoice_template"
                    value={template.id}
                    aria-label={`Use ${template.name} as the default`}
                    checked={selected}
                    disabled={selectionDisabled}
                    onChange={() => {
                      if (!selected) void onSelectDefault(template);
                    }}
                    className="relative z-10 mt-1.5 size-[1em] shrink-0 cursor-pointer text-sm accent-primary disabled:cursor-not-allowed"
                  />
                  <span className="pt-1 text-sm font-semibold">{template.name}</span>
                </div>
                <div className="mt-auto grid">
                  <div className="col-start-1 row-start-1">
                    <MiniTemplateThumbnail
                      templateId={template.id}
                      accentColor={accentColor}
                    />
                  </div>
                  <button
                    type="button"
                    aria-label={`View ${template.name}`}
                    aria-haspopup="dialog"
                    onClick={(event) => {
                      previewTrigger.current = event.currentTarget;
                      setPreview(template);
                      setPreviewOpen(true);
                    }}
                    className="group/view col-start-1 row-start-1 min-h-0 min-w-0 cursor-pointer border-0 p-0 outline-none before:absolute before:inset-0 before:rounded-lg focus-visible:before:ring-2 focus-visible:before:ring-ring"
                  >
                    <span className="relative grid h-full place-items-center rounded-sm bg-background/15 opacity-0 backdrop-blur-[2px] transition-opacity group-hover/card:opacity-100 group-focus-visible/view:opacity-100 pointer-coarse:opacity-100">
                      <span className="rounded-md bg-primary px-3 py-1.5 text-xs font-semibold text-primary-foreground shadow">
                        View
                      </span>
                    </span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </fieldset>

      <Sheet open={previewOpen} onOpenChange={setPreviewOpen}>
        {preview && (
          <SheetContent
            side="right"
            showCloseButton={false}
            initialFocus={previewViewport}
            finalFocus={previewTrigger}
            className="w-full sm:w-[min(85vw,56rem)] sm:max-w-none"
          >
            <SheetTitle className="sr-only">{preview.name} preview</SheetTitle>
            <SheetDescription className="sr-only">
              Sample document. Scroll or drag to pan. Double-click or double-tap
              to zoom or reset. Press Escape to close.
            </SheetDescription>
            <TemplatePreviewCanvas
              key={preview.id}
              design={preview.id}
              accentColor={accentColor}
              viewportRef={previewViewport}
              selectionDisabled={selectionDisabled}
              onSelect={async () => {
                if (
                  preview.id === selectedTemplate ||
                  (await onSelectDefault(preview))
                ) {
                  setPreviewOpen(false);
                }
              }}
              onClose={() => setPreviewOpen(false)}
            />
          </SheetContent>
        )}
      </Sheet>
    </>
  );
}
