// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { PropsWithChildren } from "react";
import { Navigate } from "react-router";
import { StartupReady } from "@/app/StartupReady";
import { Button } from "@/components/ui/button";
import { useAuthSession } from "./auth-api";
import { RecoveryEnrollment } from "./RecoveryKitScreen";

export function AuthGate({
  guest = false,
  children,
}: PropsWithChildren<{ guest?: boolean }>) {
  const session = useAuthSession();
  if (session.isPending) {
    return (
      <p className="p-6 text-muted-foreground" role="status">
        Checking local session…
      </p>
    );
  }
  if (session.isError) {
    return (
      <main className="mx-auto max-w-md p-6">
        <StartupReady />
        <p role="alert">Unable to check your local session.</p>
        <Button
          variant="outline"
          disabled={session.isFetching}
          onClick={() => void session.refetch()}
        >
          Retry
        </Button>
      </main>
    );
  }
  if (guest && session.data.user) return <Navigate to="/" replace />;
  if (!guest && !session.data.user) return <Navigate to="/login" replace />;
  if (session.data.recovery_required) {
    return (
      <>
        <StartupReady />
        <RecoveryEnrollment key={session.data.user?.id} />
      </>
    );
  }
  return guest ? (
    <>
      <StartupReady />
      {children}
    </>
  ) : (
    children
  );
}
