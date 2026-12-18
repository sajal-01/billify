// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type HoldCartInput,
  type PosCheckoutInput,
} from "@/types/generated/bindings";
import { salesKeys } from "@/features/sales/api/query-keys";

export const posKeys = {
  all: ["pos"] as const,
  heldCarts: () => [...posKeys.all, "held-carts"] as const,
};

export function usePosCheckout() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: PosCheckoutInput) =>
      unwrapCommand(commands.posCheckout(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: salesKeys.all });
      void queryClient.invalidateQueries({ queryKey: ["payments"] });
    },
  });
}

export function useHeldCarts(enabled = true) {
  return useQuery({
    queryKey: posKeys.heldCarts(),
    queryFn: () => unwrapCommand(commands.posListHeldCarts()),
    enabled,
  });
}

export function useHoldCart() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: HoldCartInput) =>
      unwrapCommand(commands.posHoldCart(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: posKeys.heldCarts() });
    },
  });
}

export function useDeleteHeldCart() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) =>
      unwrapCommand(commands.posDeleteHeldCart(id, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: posKeys.heldCarts() });
    },
  });
}

export function usePosUpiQr(invoiceId: string | null) {
  return useQuery({
    queryKey: [...posKeys.all, "upi-qr", invoiceId ?? ""],
    queryFn: () => unwrapCommand(commands.posUpiQr(invoiceId ?? "")),
    enabled: Boolean(invoiceId),
    retry: false,
  });
}
