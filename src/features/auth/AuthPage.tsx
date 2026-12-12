// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { LogIn, UserPlus } from "lucide-react";
import { useRef, useState, type FormEvent } from "react";
import { Link, Navigate } from "react-router";
import { PageActions } from "@/components/common/PageActions";
import { Button, buttonVariants } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useAuthenticate, useAuthSession } from "./auth-api";
import appLogo from "../../../src-tauri/icons/32x32.png";

export function AuthPage({ mode }: { mode: "login" | "signup" }) {
  const { data: session } = useAuthSession();
  const authenticate = useAuthenticate();
  const passwordRef = useRef<HTMLInputElement>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const signup = mode === "signup";
  const SubmitIcon = signup ? UserPlus : LogIn;

  if (signup && !session?.can_signup) return <Navigate to="/login" replace />;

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
      await authenticate(
        mode,
        { username, password },
        fields.has("rememberMe"),
      );
    } catch (failure) {
      setError(
        failure instanceof Error ? failure.message : "Please try again.",
      );
      passwordRef.current?.focus();
    } finally {
      setPending(false);
    }
  }

  return (
    <main className="mx-auto grid min-h-full w-full max-w-md place-items-center px-4 py-6 sm:py-10">
      <section
        className="w-full rounded-xl border bg-card p-5 shadow-sm sm:p-8"
        aria-labelledby="auth-title"
      >
        <div className="mb-4 flex items-center gap-2 font-semibold text-primary">
          <img src={appLogo} alt="" width={28} height={28} />
          Billify App
        </div>
        {signup && <PageActions backTo="/login" className="mb-4" />}
        <h1 id="auth-title" className="mb-2 text-2xl">
          {signup ? "Create your local account" : "Sign in to Billify"}
        </h1>
        <p className="text-sm text-muted-foreground">
          {signup
            ? "Create an owner account for this installation. If your business is not set up yet, the setup wizard will open next."
            : "Use the username and password for this Billify installation."}
        </p>
        <form
          onSubmit={(event) => void submit(event)}
          className="mt-5 space-y-4"
        >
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
                Use 3–64 letters (A–Z), numbers, periods, underscores, or
                hyphens.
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
              <p
                id="auth-remember-hint"
                className="m-0 text-xs text-muted-foreground"
              >
                Stay signed in on this device for up to 30 days. Leave this off
                on shared devices.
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
                ? "Creating account…"
                : "Create account"
              : pending
                ? "Signing in…"
                : "Sign in"}
          </Button>
        </form>
        {!signup && session?.can_signup && (
          <PageActions className="mt-4">
            <Link
              to="/signup"
              className={buttonVariants({ variant: "outline" })}
            >
              <UserPlus aria-hidden="true" className="size-4" />
              Create a local account
            </Link>
          </PageActions>
        )}
      </section>
    </main>
  );
}
