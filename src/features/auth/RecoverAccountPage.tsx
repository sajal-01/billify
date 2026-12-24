// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Check, X } from "lucide-react";
import { useState, type FormEvent } from "react";
import { Link, useNavigate } from "react-router";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { IpcError } from "@/lib/ipc";
import type { RecoveryVerification } from "@/types/generated/bindings";
import { AuthCard, AuthError, authErrorMessage } from "./AuthCard";
import { LocalWorkspacePicker } from "./LocalWorkspacePicker";
import { resetWithRecovery, verifyRecovery } from "./auth-api";

function VerificationFeedback({
  message,
  success,
}: {
  message: string;
  success: boolean;
}) {
  const Icon = success ? Check : X;
  return (
    <p
      role={success ? "status" : "alert"}
      className="m-0 flex items-center gap-2 text-sm"
    >
      <span
        aria-hidden="true"
        className="grid size-7 shrink-0 place-items-center rounded-full bg-black motion-safe:animate-in motion-safe:duration-200 motion-safe:fade-in-0 motion-safe:zoom-in-75"
      >
        <Icon
          className={success ? "size-4 text-green-400" : "size-4 text-red-400"}
        />
      </span>
      {message}
    </p>
  );
}

export function RecoverAccountPage() {
  const navigate = useNavigate();
  const [verified, setVerified] = useState<RecoveryVerification | null>(null);
  const [editing, setEditing] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const [verificationError, setVerificationError] = useState("");

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending) return;
    const fields = new FormData(event.currentTarget);
    setError("");
    setVerificationError("");
    setPending(true);
    try {
      if (verified && editing) {
        const password = String(fields.get("password") ?? "");
        if (password !== fields.get("confirm")) {
          setError("Passwords do not match.");
          return;
        }
        await resetWithRecovery(verified.token, {
          username: String(fields.get("username") ?? ""),
          password,
        });
        setVerified(null);
        void navigate("/login", { replace: true, state: { recovered: true } });
      } else if (!verified) {
        setVerified(await verifyRecovery(String(fields.get("codes") ?? "")));
      }
    } catch (failure) {
      if (verified) setError(authErrorMessage(failure));
      else setVerificationError(authErrorMessage(failure));
      if (
        failure instanceof IpcError &&
        failure.code === "AUTH_RECOVERY_EXPIRED"
      ) {
        setVerified(null);
        setEditing(false);
      }
    } finally {
      setPending(false);
    }
  }

  return (
    <AuthCard
      title="Recover your account"
      description={
        editing
          ? "Keep or change your username and choose a new password. Your business data and recovery file will stay the same."
          : "Open your saved Gintee recovery file and paste the complete line of 12 comma-separated codes in its original order."
      }
    >
      {!verified && <LocalWorkspacePicker />}
      <form
        className="mt-5 flex flex-col gap-4"
        onSubmit={(event) => void submit(event)}
      >
        {!verified ? (
          <div className="flex flex-col gap-1.5">
            <label htmlFor="recovery-codes" className="text-sm font-medium">
              Recovery codes
            </label>
            <Textarea
              id="recovery-codes"
              name="codes"
              rows={4}
              wrap="soft"
              maxLength={2048}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              readOnly={pending}
              required
              className="field-sizing-fixed min-w-0 resize-y font-mono wrap-anywhere"
            />
          </div>
        ) : editing ? (
          <>
            <div className="flex flex-col gap-1.5">
              <label
                htmlFor="recovery-username"
                className="text-sm font-medium"
              >
                Username
              </label>
              <Input
                id="recovery-username"
                name="username"
                defaultValue={verified.username}
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                minLength={3}
                maxLength={64}
                required
                readOnly={pending}
                className="min-h-11"
              />
            </div>
            <div className="flex flex-col gap-1.5">
              <label
                htmlFor="recovery-password"
                className="text-sm font-medium"
              >
                New password
              </label>
              <Input
                id="recovery-password"
                name="password"
                type="password"
                autoComplete="new-password"
                minLength={8}
                maxLength={1024}
                required
                readOnly={pending}
                className="min-h-11"
              />
            </div>
            <div className="flex flex-col gap-1.5">
              <label htmlFor="recovery-confirm" className="text-sm font-medium">
                Confirm new password
              </label>
              <Input
                id="recovery-confirm"
                name="confirm"
                type="password"
                autoComplete="new-password"
                minLength={8}
                maxLength={1024}
                required
                readOnly={pending}
                className="min-h-11"
              />
            </div>
          </>
        ) : (
          <VerificationFeedback message="Recovery codes verified." success />
        )}
        {verificationError && (
          <VerificationFeedback message={verificationError} success={false} />
        )}
        <AuthError message={error} />
        {!verified && (
          <Button type="submit" disabled={pending}>
            {pending ? "Verifying…" : "Verify codes"}
          </Button>
        )}
        {!editing ? (
          <Button
            type="button"
            variant={verified ? "default" : "outline"}
            disabled={!verified || pending}
            onClick={() => setEditing(true)}
          >
            Recover my account
          </Button>
        ) : (
          <Button aria-busy={pending} type="submit" disabled={pending}>
            {pending ? "Saving…" : "Continue to sign in"}
          </Button>
        )}
      </form>
      <Link
        to="/login"
        className="mt-4 inline-block text-sm font-medium text-primary underline"
      >
        Back to sign in
      </Link>
    </AuthCard>
  );
}
