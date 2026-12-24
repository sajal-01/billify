// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { useState, type ChangeEvent } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { IpcError } from "@/lib/ipc";
import { readFileAsBase64 } from "@/lib/ipc/file-base64";
import { useUIStore } from "@/stores/ui-store";
import {
  useCommitPartiesCsv,
  usePreviewPartiesCsv,
} from "@/features/parties/api/parties-api";
import type { PartyCsvPreviewResult } from "@/types/generated/bindings";

export type PartyCsvImportDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onImported: (count: number) => void;
};

export function PartyCsvImportDialog({
  open,
  onOpenChange,
  onImported,
}: PartyCsvImportDialogProps) {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const previewMutation = usePreviewPartiesCsv();
  const commitMutation = useCommitPartiesCsv(scope);

  const [contentsBase64, setContentsBase64] = useState<string | null>(null);
  const [preview, setPreview] = useState<PartyCsvPreviewResult | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const selection = useTableSelection(preview?.rows ?? [], (row) =>
    String(row.row_number),
  );

  async function onFileSelected(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    setErrorMsg(null);
    setPreview(null);
    try {
      const contents = await readFileAsBase64(file);
      setContentsBase64(contents);
      const report = await previewMutation.mutateAsync(contents);
      setPreview(report);
    } catch (err: unknown) {
      setErrorMsg(
        err instanceof IpcError
          ? err.message
          : "Unable to validate CSV file.",
      );
    }
  }

  async function onCommit() {
    if (contentsBase64 === null) return;
    setErrorMsg(null);
    try {
      const res = await commitMutation.mutateAsync(contentsBase64);
      onImported(res.imported_count);
      onOpenChange(false);
    } catch (err: unknown) {
      setErrorMsg(
        err instanceof IpcError ? err.message : "Unable to import parties.",
      );
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>Import parties from CSV</DialogTitle>
          <DialogDescription>
            Upload a UTF-8 CSV file. A dry-run validation report runs before
            any records are saved.
          </DialogDescription>
        </DialogHeader>

        <div className="min-w-0 space-y-4">
          <div>
            <label htmlFor="parties_csv_file" className="block text-sm font-medium">
              CSV file
            </label>
            <input
              id="parties_csv_file"
              type="file"
              accept=".csv,text/csv"
              onChange={(e) => {
                void onFileSelected(e);
              }}
              className="mt-1 min-h-11 max-w-full"
            />
          </div>

          {previewMutation.isPending && (
            <p role="status">Validating CSV rows…</p>
          )}

          {errorMsg && (
            <p role="alert" className="rounded border border-destructive p-2 text-sm text-destructive">
              {errorMsg}
            </p>
          )}

          {preview && (
            <div className="space-y-2">
              <p className="text-sm font-medium" role="status">
                {preview.total_rows} rows checked: {preview.valid_rows} valid,{" "}
                {preview.error_rows} with errors.
              </p>
              <p className="text-xs text-muted-foreground">
                Selection is for review only. Committing imports the entire file.
              </p>
              <div tabIndex={0} className="table-scroll max-h-60 overflow-auto rounded border border-border">
                <table className="w-full text-left text-xs">
                  <thead>
                    <tr className="border-b bg-muted">
                      <TableSelectAll selection={selection} />
                      <th className="p-2">Row</th>
                      <th className="p-2">Name</th>
                      <th className="p-2">GSTIN</th>
                      <th className="p-2">Status</th>
                    </tr>
                  </thead>
                  <tbody>
                    {preview.rows.map((row) => (
                      <tr key={row.row_number} className="border-b">
                        <TableSelectRow
                          selection={selection}
                          rowId={String(row.row_number)}
                          label={`CSV row ${row.row_number}`}
                        />
                        <td className="p-2">{row.row_number}</td>
                        <td className="p-2">{row.name || "—"}</td>
                        <td className="p-2">{row.gstin ?? "—"}</td>
                        <td className="p-2">
                          {row.valid ? (
                            <span className="text-success">
                              Valid
                              {row.warnings.length > 0
                                ? ` (${row.warnings.join("; ")})`
                                : ""}
                            </span>
                          ) : (
                            <span className="text-destructive">
                              {Object.entries(row.errors)
                                .map(([k, v]) => `${k}: ${v}`)
                                .join("; ")}
                            </span>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => onOpenChange(false)}
              className="min-h-11 min-w-11"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={
                !preview ||
                preview.valid_rows === 0 ||
                preview.error_rows > 0 ||
                commitMutation.isPending
              }
              onClick={() => {
                void onCommit();
              }}
              className="min-h-11 min-w-11 bg-primary text-primary-foreground"
            >
              {commitMutation.isPending ? "Importing…" : "Commit import"}
            </button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
