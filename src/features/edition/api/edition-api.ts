// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useQuery } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { commands, type EditionInfo } from "@/types/generated/bindings";

export const editionKeys = {
  all: ["edition"] as const,
  info: () => ["edition", "info"] as const,
};

export function isEditionInfo(value: unknown): value is EditionInfo {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Partial<EditionInfo>;
  return (
    (candidate.edition === "free" || candidate.edition === "cloud") &&
    typeof candidate.plan_name === "string" &&
    typeof candidate.status === "string" &&
    typeof candidate.source === "string"
  );
}

export function normalizeEditionInfo(value: unknown): EditionInfo | null {
  return isEditionInfo(value) ? value : null;
}

export async function getEditionInfo(): Promise<EditionInfo | null> {
  try {
    return normalizeEditionInfo(await unwrapCommand(commands.editionGet()));
  } catch {
    return null;
  }
}

export function useEdition() {
  return useQuery({
    queryKey: editionKeys.info(),
    queryFn: getEditionInfo,
    staleTime: 60_000,
  });
}
