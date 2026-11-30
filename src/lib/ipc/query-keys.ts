// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

export type QueryScope = Readonly<{
  businessId: string;
  financialYearId: string;
}>;
export type QueryFilters = Readonly<
  Record<string, string | number | boolean | null>
>;

/** Every persisted-data key is explicitly scoped; never read context from a global. */
export function createFeatureQueryKeys(feature: string) {
  return {
    all: [feature] as const,
    scope: (scope: QueryScope) => [feature, scope] as const,
    lists: (scope: QueryScope) => [feature, scope, "list"] as const,
    list: (scope: QueryScope, filters: QueryFilters = {}) =>
      [feature, scope, "list", filters] as const,
    detail: (scope: QueryScope, id: string) =>
      [feature, scope, "detail", id] as const,
  };
}
