// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { LogIn, UserPlus } from "lucide-react";
import { useRef, useState, type FormEvent } from "react";
import { Link, useLocation } from "react-router";
import { Button, buttonVariants } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { RecoveryKit } from "@/types/generated/bindings";
import { AuthCard, authErrorMessage } from "./AuthCard";
import { RecoveryKitScreen } from "./RecoveryKitScreen";
import { LocalWorkspacePicker } from "./LocalWorkspacePicker";
import { prepareRecovery, useAuthenticate, useAuthSession } from "./auth-api";

export function AuthPage({ mode }: { mode: "login" | "signup" }) {
  const { data: session } = useAuthSession();
  const authenticate = useAuthenticate();
  const location = useLocation();
  const [kit, setKit] = useState<RecoveryKit | null>(null);
  const passwordRef = useRef<HTMLInputElement>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const signup = mode === "signup";
  const SubmitIcon = signup ? UserPlus : LogIn;

  if (signup && !session?.can_signup) {
    return (
      <AuthCard
        title="Create new account"
        description="This workspace already has an owner. Sign in here, ask the owner to add you, or create a separate workspace."
      >
        <LocalWorkspacePicker create />
        <Link
          to="/login"
          className="mt-4 inline-block text-sm font-medium text-primary underline"
        >
          Back to sign in
        </Link>
      </AuthCard>
    );
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending) return;
    const fields = new FormData(event.currentTarget);
    const username = String(fields.get("username") ?? "").trim();
    const password = String(fields.get("password") ?? "");
    if (signup && password !== fields.get("confirmPassword")) {
      setError("Passwords do not match.");
      return;
    }
    setPending(true);
    setError("");
    try {
      const input = { username, password };
      if (signup) setKit(await prepareRecovery(input));
      else await authenticate(input, fields.has("rememberMe"));
    } catch (failure) {
      setError(authErrorMessage(failure));
      passwordRef.current?.focus();
    } finally {
      setPending(false);
    }
  }

  if (kit) return <RecoveryKitScreen kit={kit} onBack={() => setKit(null)} />;

  return (
    <AuthCard
      title={signup ? "Create New Account" : "Sign in to Billify"}
      description={
        signup
          ? "Create an owner account for this installation. You’ll save your recovery file before the account is created."
          : undefined
      }
    >
      <LocalWorkspacePicker />
      {!signup && location.state?.recovered === true && (
        <p role="status" className="mt-4 text-sm">
          Credentials saved. Sign in with your new details.
        </p>
      )}
      <form onSubmit={(event) => void submit(event)} className="mt-5 space-y-4">
        <div className="space-y-1.5">
          <label htmlFor="auth-username" className="text-sm font-medium">
            Username
          </label>
          <Input
            className="min-h-11"
            id="auth-username"
            name="username"
            autoComplete="username"
            autoCapitalize="none"
            spellCheck={false}
            maxLength={64}
            required
            readOnly={pending}
            aria-describedby={signup ? "auth-username-hint" : undefined}
          />
          {signup && (
            <p
              id="auth-username-hint"
              className="m-0 text-xs text-muted-foreground"
            >
              Use 3–64 letters (A–Z), numbers, periods, underscores, or hyphens.
            </p>
          )}
        </div>
        <div className="space-y-1.5">
          <label htmlFor="auth-password" className="text-sm font-medium">
            Password
          </label>
          <Input
            className="min-h-11"
            id="auth-password"
            name="password"
            ref={passwordRef}
            type="password"
            autoComplete={signup ? "new-password" : "current-password"}
            minLength={signup ? 8 : undefined}
            maxLength={1024}
            required
            readOnly={pending}
            aria-describedby={signup ? "auth-password-hint" : undefined}
          />
          {signup && (
            <p
              id="auth-password-hint"
              className="m-0 text-xs text-muted-foreground"
            >
              Use at least 8 characters.
            </p>
          )}
        </div>
        {signup && (
          <div className="space-y-1.5">
            <label htmlFor="auth-confirm" className="text-sm font-medium">
              Confirm password
            </label>
            <Input
              className="min-h-11"
              id="auth-confirm"
              name="confirmPassword"
              type="password"
              autoComplete="new-password"
              maxLength={1024}
              required
              readOnly={pending}
            />
          </div>
        )}
        {!signup && (
          <div>
            <div className="flex flex-row items-center justify-between gap-3">
              <label className="flex min-h-10 cursor-pointer items-center gap-2 text-sm font-medium">
                <input
                  type="checkbox"
                  name="rememberMe"
                  className="size-4 accent-primary"
                  aria-describedby="auth-remember-hint"
                  disabled={pending}
                />
                Remember me
              </label>
              <Link
                to="/recover-account"
                className="inline-flex min-h-10 items-center text-sm font-medium text-primary underline"
              >
                Recovery
              </Link>
            </div>
            <p
              id="auth-remember-hint"
              className="m-0 text-xs text-muted-foreground"
            >
              Stay signed in on this device for up to 30 days. Leave this off on
              shared devices.
            </p>
          </div>
        )}
        {error && (
          <p
            role="alert"
            className="m-0 rounded-md bg-destructive/10 p-3 text-sm text-destructive"
          >
            {error}
          </p>
        )}
        <Button type="submit" className="w-full" disabled={pending}>
          <SubmitIcon aria-hidden="true" className="size-4" />
          {signup
            ? pending
              ? "Preparing recovery codes…"
              : "Continue to recovery codes"
            : pending
              ? "Signing in…"
              : "Sign in"}
        </Button>
      </form>
      {signup && (
        <p className="mt-4 text-sm text-muted-foreground">
          Already have an account?{" "}
          <Link to="/login" className="font-medium text-primary underline">
            Sign in
          </Link>
        </p>
      )}
      {!signup && (
        <Link
          to="/signup"
          className={buttonVariants({
            variant: "outline",
            className: "mt-4 w-full",
          })}
        >
          <UserPlus aria-hidden="true" data-icon="inline-start" />
          Create new account
        </Link>
      )}
    </AuthCard>
  );
}
