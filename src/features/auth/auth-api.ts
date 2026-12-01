// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import { commands, type AuthCredentials } from "@/types/generated/bindings";

const sessionKey = ["auth", "session"] as const;

export function useAuthSession() {
  return useQuery({
    queryKey: sessionKey,
    queryFn: () => unwrapCommand(commands.getAuthSession()),
    staleTime: Infinity,
  });
}

export function useAuthenticate() {
  const client = useQueryClient();
  return async (
    mode: "login" | "signup",
    input: AuthCredentials,
    rememberMe: boolean,
  ) => {
    // Don't place credentials in the React Query mutation cache.
    const session = await unwrapCommand(
      mode === "signup"
        ? commands.authSignup(input)
        : commands.authLogin(input, rememberMe),
    );
    client.setQueryData(sessionKey, session);
  };
}

export function useLogout() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => unwrapCommand(commands.authLogout()),
    onSuccess: (session) => {
      void client.cancelQueries();
      client.setQueryData(sessionKey, session);
      useUIStore.getState().setActiveContext(null, null);
      useUIStore.getState().setPaletteOpen(false);
      client.removeQueries({
        predicate: (query) => query.queryKey[0] !== sessionKey[0],
      });
      client.getMutationCache().clear();
    },
  });
}
