// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { wallyKeys } from "../api/wally-api";
import {
  createWallySession,
  WallySessionContext,
} from "../hooks/use-wally-composer";

export function WallySessionProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const [session] = useState(() => {
    const refreshConversation = (id: string) => {
      void queryClient.invalidateQueries({
        queryKey: wallyKeys.conversation(id),
      });
      void queryClient.invalidateQueries({
        queryKey: wallyKeys.conversations(),
      });
    };
    return createWallySession((id) => {
      refreshConversation(id);
      void queryClient.invalidateQueries({ queryKey: wallyKeys.status() });
      void queryClient.invalidateQueries({
        queryKey: wallyKeys.recentActivity(5),
      });
    }, refreshConversation);
  });
  useEffect(() => () => session.dispose(), [session]);
  return (
    <WallySessionContext.Provider value={session}>
      {children}
    </WallySessionContext.Provider>
  );
}
