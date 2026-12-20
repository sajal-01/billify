// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";
import { AppChromeHeader } from "@/app/layout/AppChromeHeader";
import appLogo from "../../../src-tauri/icons/32x32.png";

export function AuthCard({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex min-h-full flex-col">
      <AppChromeHeader
        center={
          <div
            className="flex items-center gap-1 font-semibold"
            data-tauri-drag-region
          >
            <img
              className="pointer-events-none"
              src={appLogo}
              alt="Billify logo"
              width={24}
              height={24}
            />
            <span className="pointer-events-none">Billify</span>
          </div>
        }
      />
      <main className="mx-auto grid w-full max-w-md flex-1 grid-cols-[minmax(0,1fr)] place-items-center px-4 py-6 sm:py-10">
        <section
          className="w-full rounded-xl border bg-card p-5 shadow-sm sm:p-8"
          aria-labelledby="auth-title"
        >
          <h1 id="auth-title" className="mb-2 text-2xl">
            {title}
          </h1>
          {description && (
            <p className="text-sm text-muted-foreground">{description}</p>
          )}
          {children}
        </section>
      </main>
    </div>
  );
}

export function AuthError({ message }: { message: string }) {
  if (!message) return null;
  return (
    <p
      role="alert"
      className="m-0 rounded-md bg-destructive/10 p-3 text-sm text-destructive"
    >
      {message}
    </p>
  );
}

export function authErrorMessage(error: unknown) {
  return error instanceof Error ? error.message : "Please try again.";
}
