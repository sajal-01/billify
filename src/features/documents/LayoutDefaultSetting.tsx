import { useMutation, useQueryClient } from "@tanstack/react-query";
import { TEMPLATE_CATALOG } from "@/features/sales/pdf/template-model";
import { legacyLayoutIds } from "@/features/sales/components/printLayoutRegistry";
import {
  commands,
  type LayoutDefaultOwner,
  type LayoutId,
} from "@/types/generated/bindings";
import { unwrapCommand } from "@/lib/ipc";
import { defaultKey, useLayoutDefault } from "./editor-layout";

export function LayoutDefaultSetting({ owner }: { owner: LayoutDefaultOwner }) {
  const current = useLayoutDefault(owner);
  const client = useQueryClient();
  const save = useMutation({
    mutationFn: (id: LayoutId | null) =>
      unwrapCommand(commands.setLayoutDefault(owner, id)),
    onSuccess: (_, id) => client.setQueryData(defaultKey(owner), id),
  });
  return (
    <section className="diagnostic flex flex-col gap-2">
      <label>
        Default print layout
        <select
          className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3"
          value={current.data ?? ""}
          disabled={!current.isSuccess || save.isPending}
          onChange={(event) =>
            save.mutate((event.target.value as LayoutId) || null)
          }
        >
          <option value="">
            {owner.party
              ? "Use business default"
              : "Use existing template preferences"}
          </option>
          {TEMPLATE_CATALOG.map(({ id, shortLabel }) => (
            <option key={id} value={legacyLayoutIds[id]}>
              {shortLabel}
            </option>
          ))}
        </select>
      </label>
      <p>
        Applies to new drafts of the matching document type only. A compatible
        party default takes priority.
      </p>
      {current.isError && (
        <p role="alert">
          Could not load the default print layout.{" "}
          <button type="button" onClick={() => void current.refetch()}>
            Retry
          </button>
        </p>
      )}
      {save.isError && (
        <p role="alert">
          Could not save the default print layout. Select it again to retry.
        </p>
      )}
      <span role="status">
        {save.isPending
          ? "Saving default…"
          : save.isSuccess
            ? "Default saved"
            : ""}
      </span>
    </section>
  );
}
