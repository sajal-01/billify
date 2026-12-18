// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback } from "react";
import { useSearchParams } from "react-router";
import { WallyPanel } from "@/features/wally/components/WallyPanel";
import { ApprovalsInbox } from "@/features/wally/components/ApprovalsInbox";
import { AgentActivityView } from "@/features/wally/components/AgentActivityView";
import { WallyArchive } from "./WallyArchive";

/**
 * Full-window Wally workspace.
 *
 * A regular route rather than a sheet: the transcript gets the whole height of
 * the workspace, which is what makes long replies scroll correctly. The chat
 * id lives in the URL so a recent-chat link can open the exact thread.
 */
export function WallyPage() {
  const [params, setParams] = useSearchParams();
  const chat = params.get("chat");
  const view = params.get("view");
  const selectChat = useCallback(
    (id: string | null) => {
      setParams(id ? { chat: id } : {}, { replace: true });
    },
    [setParams],
  );

  return (
    <div className="wally-screen w-full">
      {view === "archived" ? (
        <WallyArchive />
      ) : view === "approvals" ? (
        <ApprovalsInbox />
      ) : view === "activity" ? (
        <AgentActivityView />
      ) : (
        <WallyPanel
          initialConversationId={chat}
          onConversationSelected={selectChat}
          enablePreviewPanel
          className="h-full w-full"
        />
      )}
    </div>
  );
}
