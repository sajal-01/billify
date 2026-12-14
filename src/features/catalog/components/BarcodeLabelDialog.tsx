// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useState } from "react";
import { Download } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  generateBarcodeLabelsPdfBytes,
  type BarcodeLabelItem,
} from "@/features/catalog/lib/barcode-label";
import type { ItemDto } from "@/types/generated/bindings";

interface BarcodeLabelDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  items: readonly ItemDto[];
}

/**
 * Prints Code128 barcode labels for the selected items. Each active barcode
 * becomes one label set; the user chooses copies per label.
 */
export function BarcodeLabelDialog({
  open,
  onOpenChange,
  items,
}: BarcodeLabelDialogProps) {
  const [copies, setCopies] = useState(1);
  const [saved, setSaved] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const labelItems = useMemo<BarcodeLabelItem[]>(() => {
    const out: BarcodeLabelItem[] = [];
    for (const item of items) {
      for (const barcode of item.barcodes) {
        if (!barcode.is_active) continue;
        out.push({
          name: item.name,
          sku: item.sku,
          barcode: barcode.barcode,
          price: item.sale_price,
        });
      }
    }
    return out;
  }, [items]);

  const totalLabels = labelItems.length * Math.max(1, copies);

  async function handleDownload() {
    setError(null);
    setSaved(null);
    try {
      const bytes = await generateBarcodeLabelsPdfBytes(labelItems, copies);
      const blob = new Blob([new Uint8Array(bytes)], {
        type: "application/pdf",
      });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "barcode-labels.pdf";
      anchor.click();
      URL.revokeObjectURL(url);
      setSaved(`Saved barcode-labels.pdf (${bytes.length} bytes).`);
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : "Unable to generate labels.",
      );
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Barcode labels</DialogTitle>
          <DialogDescription>
            {labelItems.length} active barcode(s) across {items.length} selected
            item(s). Labels print 3 per row on A4.
          </DialogDescription>
        </DialogHeader>
        {labelItems.length === 0 ? (
          <p role="alert" className="text-sm text-destructive">
            The selected items have no active barcodes. Add a barcode first.
          </p>
        ) : (
          <div className="space-y-3">
            <div>
              <label htmlFor="label_copies" className="block text-sm font-medium">
                Copies per barcode
              </label>
              <input
                id="label_copies"
                type="number"
                min={1}
                max={50}
                className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
                value={copies}
                onChange={(event) =>
                  setCopies(
                    Math.max(1, Math.min(50, parseInt(event.target.value, 10) || 1)),
                  )
                }
              />
              <p className="mt-1 text-xs text-muted-foreground">
                {Math.min(totalLabels, 300)} label(s) will print.
              </p>
            </div>
            {error && (
              <p role="alert" aria-live="assertive" className="text-sm text-destructive">
                {error}
              </p>
            )}
            {saved && (
              <p role="status" aria-live="polite" className="text-sm text-success">
                {saved}
              </p>
            )}
            <div className="flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                onClick={() => onOpenChange(false)}
              >
                Close
              </Button>
              <Button
                type="button"
                onClick={() => {
                  void handleDownload();
                }}
              >
                <Download size={16} aria-hidden="true" />
                Download PDF
              </Button>
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
