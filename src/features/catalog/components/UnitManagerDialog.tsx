// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  SortableTableHeading,
  type SortDirection,
} from "@/components/ui/sortable-table-heading";
import { IpcError } from "@/lib/ipc";
import {
  useCreateUnit,
  useToggleUnitActive,
  useUnitsList,
} from "@/features/catalog/api/catalog-api";
import { unitCreateSchema } from "@/features/catalog/schemas/item-schema";
import type { UnitDto } from "@/types/generated/bindings";

export type UnitManagerDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onUnitCreated?: (unit: UnitDto) => void;
};

export function UnitManagerDialog({
  open,
  onOpenChange,
  onUnitCreated,
}: UnitManagerDialogProps) {
  const unitsQuery = useUnitsList(false);
  const createUnit = useCreateUnit();
  const toggleUnit = useToggleUnitActive();

  const [code, setCode] = useState("");
  const [description, setDescription] = useState("");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [codeSort, setCodeSort] = useState<SortDirection>();
  const units = unitsQuery.data ?? [];
  const selection = useTableSelection(units, (row) => row.code);
  const sortedUnits = codeSort
    ? [...units].sort((a, b) => {
        const order = a.code.localeCompare(b.code);
        return codeSort === "asc" ? order : -order;
      })
    : units;

  async function handleAddUnit() {
    setErrorMsg(null);
    const parsed = unitCreateSchema.safeParse({ code, description });
    if (!parsed.success) {
      setErrorMsg(parsed.error.issues[0]?.message ?? "Invalid unit.");
      return;
    }
    try {
      const created = await createUnit.mutateAsync(parsed.data);
      setCode("");
      setDescription("");
      onUnitCreated?.(created);
    } catch (err: unknown) {
      setErrorMsg(
        err instanceof IpcError ? err.message : "Unable to add unit.",
      );
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Manage units (UQC)</DialogTitle>
          <DialogDescription>
            Add custom units or enable/disable existing UQC measurement codes.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-4">
          {errorMsg && (
            <p role="alert" className="text-sm text-destructive">
              {errorMsg}
            </p>
          )}
          <div className="grid gap-2 sm:grid-cols-3">
            <input
              aria-label="Unit code"
              placeholder="Code (e.g. PKT)"
              value={code}
              onChange={(e) => setCode(e.target.value)}
              className="min-h-11 rounded border border-input bg-background px-2 py-1 uppercase"
            />
            <input
              aria-label="Unit description"
              placeholder="Description"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="min-h-11 rounded border border-input bg-background px-2 py-1"
            />
            <button
              type="button"
              disabled={createUnit.isPending}
              onClick={() => {
                void handleAddUnit();
              }}
              className="min-h-11 bg-primary text-primary-foreground"
            >
              Add unit
            </button>
          </div>

          <div tabIndex={0} className="table-scroll max-h-64 overflow-auto rounded border border-border">
            <table className="w-full text-left text-sm">
              <thead>
                <tr className="border-b bg-muted">
                  <TableSelectAll selection={selection} />
                  <SortableTableHeading
                    direction={codeSort}
                    onSort={() =>
                      setCodeSort((dir) => (dir === "asc" ? "desc" : "asc"))
                    }
                  >
                    Code
                  </SortableTableHeading>
                  <th className="p-2">Description</th>
                  <th className="p-2">Status</th>
                </tr>
              </thead>
              <tbody>
                {sortedUnits.map((u) => (
                  <tr key={u.code} className="border-b">
                    <TableSelectRow
                      selection={selection}
                      rowId={u.code}
                      label={u.code}
                    />
                    <td className="p-2 font-mono font-semibold">{u.code}</td>
                    <td className="p-2">{u.description}</td>
                    <td className="p-2">
                      <button
                        type="button"
                        onClick={() => {
                          void toggleUnit.mutateAsync({
                            code: u.code,
                            isActive: !u.is_active,
                          });
                        }}
                        className="min-h-11 text-xs"
                      >
                        {u.is_active ? "Active (Disable)" : "Inactive (Enable)"}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
