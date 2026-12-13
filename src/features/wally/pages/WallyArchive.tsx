// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { ArchiveRestore, Search, Trash2 } from "lucide-react";
import { useSearchParams } from "react-router";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  useArchiveWallyConversation,
  useArchivedWallyConversations,
  useDeleteWallyConversation,
} from "../api/wally-api";

const dateFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

function activityDate(iso: string): string {
  const time = Date.parse(iso);
  return Number.isFinite(time) ? dateFormat.format(time) : "";
}

/**
 * Archived conversation browser.
 *
 * Rendered in the main workspace when the sidebar's Archived chats entry is
 * chosen. Selecting a row opens that thread; restore and delete stay hidden
 * until the row is hovered or focused.
 */
export function WallyArchive() {
  const [, setParams] = useSearchParams();
  const archived = useArchivedWallyConversations();
  const restore = useArchiveWallyConversation();
  const remove = useDeleteWallyConversation();
  const [query, setQuery] = useState("");

  const items = Array.isArray(archived.data) ? archived.data : [];
  const needle = query.trim().toLowerCase();
  const filtered = needle
    ? items.filter((item) => item.title.toLowerCase().includes(needle))
    : items;

  return (
    <div className="flex h-full min-h-0 w-full flex-col">
      <header className="shrink-0 px-4 pt-5 pb-2 sm:px-6">
        <h1 className="m-0 text-base font-semibold">Archived chats</h1>
        <div className="relative mt-3 w-full max-w-xl">
          <Search
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
          />
          <Input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search archived chats…"
            aria-label="Search archived chats"
            className="pl-9"
          />
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6">
        {archived.isPending ? (
          <p role="status" className="m-0 text-sm text-muted-foreground">
            Loading archived chats…
          </p>
        ) : archived.isError ? (
          <div role="alert" className="flex flex-wrap items-center gap-2 text-sm">
            Unable to load archived chats.
            <Button
              variant="outline"
              size="sm"
              onClick={() => void archived.refetch()}
            >
              Retry
            </Button>
          </div>
        ) : filtered.length === 0 ? (
          <p className="m-0 text-sm text-muted-foreground">
            {needle
              ? "No archived chats match this search."
              : "No archived chats yet."}
          </p>
        ) : (
          <ul className="m-0 flex list-none flex-col gap-1 p-0">
            {filtered.map((item) => (
              <li
                key={item.id}
                className="group flex min-w-0 items-center gap-1 rounded-xl px-1 transition-colors hover:bg-muted"
              >
                <button
                  type="button"
                  className="flex min-w-0 flex-1 flex-col items-start gap-0.5 rounded-lg px-2 py-2 text-left"
                  onClick={() => setParams({ chat: item.id })}
                >
                  <span className="w-full truncate text-sm font-medium">
                    {item.title}
                  </span>
                  <span className="text-xs text-muted-foreground">
                    {activityDate(item.updated_at)}
                    {item.updated_at ? " · " : ""}
                    {item.message_count}{" "}
                    {item.message_count === 1 ? "message" : "messages"}
                  </span>
                </button>
                <div className="flex shrink-0 items-center gap-1 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`Restore ${item.title}`}
                    title="Restore chat"
                    disabled={restore.isPending}
                    onClick={() =>
                      restore.mutate({ id: item.id, archived: false })
                    }
                  >
                    <ArchiveRestore aria-hidden="true" />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`Delete ${item.title}`}
                    title="Delete chat"
                    disabled={remove.isPending}
                    onClick={() => remove.mutate(item.id)}
                  >
                    <Trash2 aria-hidden="true" />
                  </Button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
