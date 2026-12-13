import { useQuery } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type LayoutDefaultOwner,
  type LayoutDocument,
  type LayoutId,
} from "@/types/generated/bindings";
import { printLayoutRegistry } from "@/features/sales/components/printLayoutRegistry";
import type { InvoiceDesignTemplate } from "@/features/sales/pdf/template-model";
import { layoutDocTypes } from "./doc-type-config";

export function defaultForType(
  docType: string,
  party?: LayoutId | null,
  business?: LayoutId | null,
) {
  return (
    [party, business].find((id) => id && layoutDocTypes[id] === docType) ?? null
  );
}

export const defaultKey = (owner: LayoutDefaultOwner | null) =>
  ["layout-default", owner] as const;
export function useLayoutDefault(owner: LayoutDefaultOwner | null) {
  return useQuery({
    queryKey: defaultKey(owner),
    enabled: !!owner,
    queryFn: () =>
      owner ? unwrapCommand(commands.getLayoutDefault(owner)) : null,
  });
}

async function readSnapshot(document: LayoutDocument) {
  const id = await unwrapCommand(commands.getDocumentLayout(document));
  if (id !== null && !Object.prototype.hasOwnProperty.call(printLayoutRegistry, id)) {
    throw new Error("Unrecognized document print layout.");
  }
  return id;
}

export function useEditorLayout(
  document: LayoutDocument | null,
  business: string | null,
  party: string | undefined,
  docType: string,
) {
  const snapshot = useQuery({
    queryKey: ["document-layout", document],
    enabled: !!document,
    queryFn: () => (document ? readSnapshot(document) : null),
  });
  const partyDefault = useLayoutDefault(!document && party ? { party } : null);
  const businessDefault = useLayoutDefault(
    !document && business ? { business } : null,
  );
  const id = document
    ? snapshot.data
    : defaultForType(docType, partyDefault.data, businessDefault.data);
  return id ? printLayoutRegistry[id].design : null;
}

// Saving legacy metadata also writes layout_id. Never promote a transient preview
// fallback over the snapshot chosen by the insert trigger (including autosaves).
export async function templateForConfigWrite(
  document: LayoutDocument,
  explicit: InvoiceDesignTemplate | null,
  metadataEdited: boolean,
  fallback: InvoiceDesignTemplate,
) {
  if (explicit || !metadataEdited) return explicit;
  const snapshot = await readSnapshot(document);
  return snapshot ? printLayoutRegistry[snapshot].design : fallback;
}
