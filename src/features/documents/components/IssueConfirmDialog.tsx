// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

export type IssueConfirmDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void | Promise<void>;
  isPending?: boolean;
  error?: string | null;
};

/**
 * P13 / GLB-07: issuing is the user's decision. The agent can only request it,
 * and this dialog states the consequences before the user's own click commits.
 */
export function IssueConfirmDialog({
  open,
  onOpenChange,
  onConfirm,
  isPending = false,
  error = null,
}: IssueConfirmDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Issue this document?</DialogTitle>
          <DialogDescription>
            Issuing is final. Check the party, lines, tax and totals before you
            continue.
          </DialogDescription>
        </DialogHeader>
        <ul className="list-disc space-y-1 pl-5 text-sm">
          <li>The document number is locked permanently.</li>
          <li>Stock moves for stock-tracked goods.</li>
          <li>The ledger and GST records post.</li>
          <li>
            The document cannot be edited afterwards; use cancellation or a
            credit note instead.
          </li>
        </ul>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <DialogFooter className="gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={isPending}
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            type="button"
            disabled={isPending}
            onClick={() => void onConfirm()}
          >
            {isPending ? "Issuing…" : "Issue document"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
