// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { commands, type GstfilingInput } from "@/types/generated/bindings";

export const gstr13bKeys = {
  all: ["gstr13b"] as const,
  scoped: (input: GstfilingInput) =>
    [...gstr13bKeys.all, input.business_id, input.financial_year_id, input.period] as const,
};

export function useGstr1Preflight(input: GstfilingInput, enabled: boolean) {
  return useQuery({
    queryKey: [...gstr13bKeys.scoped(input), "preflight"],
    queryFn: () => unwrapCommand(commands.getGstr1Preflight(input)),
    enabled,
  });
}

export function useGstr1ExportStatus(input: GstfilingInput, enabled: boolean) {
  return useQuery({
    queryKey: [...gstr13bKeys.scoped(input), "export-status"],
    queryFn: () => unwrapCommand(commands.getGstr1ExportStatus(input)),
    enabled,
  });
}

export function useGstr1PreparedSections(input: GstfilingInput, enabled: boolean) {
  return useQuery({
    queryKey: [...gstr13bKeys.scoped(input), "sections"],
    queryFn: () => unwrapCommand(commands.getGstr1PreparedSections(input)),
    enabled,
  });
}

export function useGstr3bSummary(input: GstfilingInput, enabled: boolean) {
  return useQuery({
    queryKey: [...gstr13bKeys.scoped(input), "gstr3b"],
    queryFn: () => unwrapCommand(commands.getGstr3bSummary(input)),
    enabled,
  });
}

export function useGstr3bTables(input: GstfilingInput, enabled: boolean) {
  return useQuery({
    queryKey: [...gstr13bKeys.scoped(input), "gstr3b-tables"],
    queryFn: () => unwrapCommand(commands.getGstr3bTables(input)),
    enabled,
  });
}

export function useRequestGstr1Export() {
  return useMutation({
    mutationFn: (input: GstfilingInput) =>
      unwrapCommand(commands.requestGstr1Export(input, "user")),
  });
}

export function useExportGstr1SectionCsvs() {
  return useMutation({
    mutationFn: (input: GstfilingInput) =>
      unwrapCommand(commands.exportGstr1SectionCsvs(input, "user")),
  });
}

export function useExportGstr3bCsv() {
  return useMutation({
    mutationFn: (input: GstfilingInput) =>
      unwrapCommand(commands.exportGstr3bCsv(input, "user")),
  });
}
