// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { PartyForm } from "@/features/parties/components/PartyForm";
import type { PartyDto } from "@/types/generated/bindings";

export type QuickAddPartyDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  defaultType?: "customer" | "vendor" | "both";
  onCreated: (party: PartyDto) => void;
};

export function QuickAddPartyDialog({
  open,
  onOpenChange,
  defaultType = "customer",
  onCreated,
}: QuickAddPartyDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Quick add party</DialogTitle>
          <DialogDescription>
            Create a customer or vendor without leaving your workflow.
          </DialogDescription>
        </DialogHeader>
        <PartyForm
          compact
          defaultType={defaultType}
          onSuccess={(party) => {
            onCreated(party);
            onOpenChange(false);
          }}
          onCancel={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}
