// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Download } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import type { RecoveryKit } from "@/types/generated/bindings";
import { AuthCard, AuthError, authErrorMessage } from "./AuthCard";
import { prepareRecovery, useLogout, useSaveRecovery } from "./auth-api";

export function RecoveryEnrollment() {
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<
    { kit: RecoveryKit } | { error: string } | null
  >(null);
  const logout = useLogout();

  useEffect(() => {
    let current = true;
    void prepareRecovery().then(
      (kit) => {
        if (current) setResult({ kit });
      },
      (error: unknown) => {
        if (current) setResult({ error: authErrorMessage(error) });
      },
    );
    return () => {
      current = false;
    };
  }, [attempt]);

  if (result && "kit" in result) return <RecoveryKitScreen kit={result.kit} />;
  return (
    <AuthCard
      title="Secure your account"
      description="You need to save a recovery file before opening your workspace."
    >
      <div className="mt-5 flex flex-col gap-3">
        {result ? (
          <>
            <AuthError message={result.error} />
            <Button
              onClick={() => {
                setResult(null);
                setAttempt(attempt + 1);
              }}
            >
              Try again
            </Button>
          </>
        ) : (
          <p role="status">Preparing recovery codes…</p>
        )}
        <AuthError
          message={logout.error ? authErrorMessage(logout.error) : ""}
        />
        <Button
          variant="ghost"
          disabled={logout.isPending}
          onClick={() => logout.mutate()}
        >
          Sign out
        </Button>
      </div>
    </AuthCard>
  );
}

export function RecoveryKitScreen({
  kit,
  onBack,
}: {
  kit: RecoveryKit;
  onBack?: () => void;
}) {
  const save = useSaveRecovery();
  const logout = useLogout();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const [cancelled, setCancelled] = useState(false);

  async function download() {
    if (pending) return;
    setPending(true);
    setError("");
    setCancelled(false);
    try {
      if (!(await save(kit.id))) setCancelled(true);
    } catch (failure) {
      setError(authErrorMessage(failure));
    } finally {
      setPending(false);
    }
  }

  return (
    <AuthCard
      title="Save your recovery codes"
      description="If you forget your username or password, you’ll need all 12 codes in order. Save the file somewhere private and keep it separate from this installation. Anyone with the file can reset your credentials."
    >
      <ol
        aria-label="Recovery codes, read down the first column, then the second"
        className="mt-5 grid grid-flow-col grid-cols-2 grid-rows-6 gap-2 rounded-lg border bg-muted p-3"
      >
        {kit.codes.map((code, index) => (
          <li
            key={index}
            className="flex items-center gap-2 rounded-md bg-card px-2 py-1.5"
          >
            <span
              aria-hidden="true"
              className="w-5 text-xs text-muted-foreground tabular-nums"
            >
              {index + 1}.
            </span>
            <code className="font-mono text-sm font-semibold tracking-widest">
              {code}
            </code>
          </li>
        ))}
      </ol>
      <div className="mt-5 flex flex-col gap-3">
        {cancelled && (
          <p role="status" className="text-sm text-muted-foreground">
            No file was saved. Download it to continue.
          </p>
        )}
        <AuthError
          message={
            error || (logout.error ? authErrorMessage(logout.error) : "")
          }
        />
        <Button
          aria-busy={pending}
          type="button"
          disabled={pending || logout.isPending}
          onClick={() => void download()}
        >
          <Download aria-hidden="true" data-icon="inline-start" />
          {pending ? "Saving…" : "Download recovery codes"}
        </Button>
        <Button
          type="button"
          variant="ghost"
          disabled={pending || logout.isPending}
          onClick={onBack ?? (() => logout.mutate())}
        >
          {onBack ? "Back to signup" : "Sign out"}
        </Button>
      </div>
    </AuthCard>
  );
}
