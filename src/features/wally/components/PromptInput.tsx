// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { InputGroup, InputGroupTextarea } from "@/components/ui/input-group";
import { cn } from "@/lib/utils";

/**
 * Floating prompt surface.
 *
 * Composed from the shadcn Input Group primitives, matching the documented
 * Prompt Input structure: a form wrapping a group, with header/footer addons
 * supplied by the caller.
 */
export function PromptInput({
  className,
  groupClassName,
  children,
  ...props
}: React.ComponentProps<"form"> & { groupClassName?: string }) {
  return (
    <form
      data-slot="prompt-input"
      className={cn(
        "relative mx-auto w-full max-w-3xl rounded-[1.75rem] bg-card/85 shadow-xl ring-1 ring-black/5 backdrop-blur-xl dark:ring-white/10",
        className,
      )}
      {...props}
    >
      <InputGroup
        className={cn(
          "rounded-[1.75rem] border-border/70 bg-transparent",
          groupClassName,
        )}
      >
        {children}
      </InputGroup>
    </form>
  );
}

export function PromptInputHeader({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="prompt-input-header"
      className={cn("flex w-full flex-wrap gap-1.5 px-2.5 pt-2.5", className)}
      {...props}
    />
  );
}

export function PromptInputTextarea({
  className,
  ...props
}: React.ComponentProps<typeof InputGroupTextarea>) {
  return (
    <InputGroupTextarea
      data-slot="prompt-input-textarea"
      className={cn("min-h-14 p-3 text-sm", className)}
      {...props}
    />
  );
}
