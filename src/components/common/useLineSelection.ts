// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";

const emptySelection: ReadonlySet<string> = new Set();

export function useLineSelection(documentId?: string, lines: readonly { id: string }[] = []) {
  const [selection, setSelection] = useState<{ documentId?: string; ids: ReadonlySet<string> }>({ ids: emptySelection });
  const ids = selection.documentId === documentId ? selection.ids : emptySelection;
  const count = lines.filter((line) => ids.has(line.id)).length;
  const all = lines.length > 0 && count === lines.length;
  return {
    all,
    mixed: count > 0 && !all,
    has: (id: string) => ids.has(id),
    setAll: (checked: boolean) => setSelection({ documentId, ids: checked ? new Set(lines.map((line) => line.id)) : emptySelection }),
    setLine: (id: string, checked: boolean) => setSelection((current) => {
      const next = new Set(current.documentId === documentId ? current.ids : emptySelection);
      if (checked) next.add(id);
      else next.delete(id);
      return { documentId, ids: next };
    }),
  };
}
