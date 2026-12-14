// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Link } from "react-router";
import { cn } from "@/lib/utils";
import type { TranscriptEntry } from "../lib/transcript";
import { timeLabel } from "../lib/transcript";
import { WallyTrace } from "./WallyTrace";

/**
 * One transcript row.
 *
 * No avatar gutter: the bubble alignment and colour carry the speaker, which
 * keeps the conversation dense enough to read on a narrow sheet.
 */
export function WallyMessage({
  entry,
  streaming,
}: {
  entry: TranscriptEntry;
  streaming: boolean;
}) {
  const isUser = entry.role === "user";
  return (
    <div
      className={cn(
        "flex w-full min-w-0 px-1 text-sm",
        isUser && "justify-end",
      )}
    >
      <div
        className={cn(
          "flex min-w-0 max-w-[85%] flex-col gap-1.5",
          isUser && "items-end",
        )}
      >
        {/* Reasoning and activity sit above the answer so the disclosure
            controls never push the message body around. */}
        {!isUser && <WallyTrace entry={entry} streaming={streaming} />}
        <div
          className={cn(
            "min-w-0 rounded-xl px-3 py-2 text-sm leading-relaxed",
            isUser
              ? "bg-primary text-primary-foreground"
              : "bg-muted text-foreground",
          )}
        >
          {entry.text ? (
            <p className="m-0 whitespace-pre-wrap break-words">{entry.text}</p>
          ) : streaming ? (
            <span className="shimmer text-muted-foreground">
              Wally is thinking…
            </span>
          ) : null}
        </div>
        {!isUser && entry.links.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {entry.links.map((link) => (
              <Link
                key={`${link.href}:${link.label}`}
                to={link.href}
                className="inline-flex min-h-9 items-center rounded-md border border-border bg-background px-2 py-1 text-xs font-medium text-primary underline underline-offset-2 hover:bg-muted"
              >
                Open {link.label}
              </Link>
            ))}
          </div>
        )}
        {entry.createdAt && (
          <span className="px-1 text-[11px] text-muted-foreground tabular-nums">
            {timeLabel(entry.createdAt)}
          </span>
        )}
      </div>
    </div>
  );
}
