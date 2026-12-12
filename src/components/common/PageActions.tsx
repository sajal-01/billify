// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { ArrowRight, SquareArrowRightExit } from "lucide-react";
import { Link, type LinkProps, type To } from "react-router";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export function BackLink({ className, ...props }: Omit<LinkProps, "children">) {
  return (
    <Link
      {...props}
      className={cn(
        "group flex min-h-9 shrink-0 items-center justify-center rounded-sm border-0 bg-transparent text-sm font-bold text-foreground hover:bg-transparent",
        className,
      )}
    >
      <SquareArrowRightExit
        size={20}
        aria-hidden="true"
        strokeWidth={3}
        className="text-red-500 group-hover:text-white! transition-transform  duration-200 group-hover:translate-x-1"
      />
      <span className="group-hover:text-red-500! pl-2  ">Back</span>
    </Link>
  );
}

export function PageActions({
  backTo,
  children,
  className,
}: {
  backTo?: To;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex w-full flex-wrap items-start justify-end gap-x-4 gap-y-2 print:hidden",
        className,
      )}
    >
      {children != null && (
        <div className="flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2">
          {children}
        </div>
      )}
      {backTo != null && <BackLink to={backTo} className="ms-auto" />}
    </div>
  );
}
