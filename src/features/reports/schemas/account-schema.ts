// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

export const createAccountSchema = z.object({
  code: z
    .string()
    .trim()
    .min(1, "Enter an account code.")
    .max(24, "Account code cannot exceed 24 characters."),
  name: z
    .string()
    .trim()
    .min(1, "Enter an account name.")
    .max(120, "Account name cannot exceed 120 characters."),
  account_type: z.enum(["asset", "liability", "equity", "income", "expense"]),
  parent_id: z.string().trim().optional().or(z.literal("")),
});

export type CreateAccountFormValues = z.infer<typeof createAccountSchema>;
