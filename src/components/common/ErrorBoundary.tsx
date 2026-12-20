// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Component, type PropsWithChildren } from "react";
import { Link } from "react-router";
import { StartupReady } from "@/app/StartupReady";

export function RouteError() {
  return (
    <section role="alert">
      <StartupReady />
      <h1>Unable to display this page</h1>
      <p>Please return to the dashboard or reload the application.</p>
      <Link to="/">Dashboard</Link>{" "}
      <button onClick={() => window.location.reload()}>Reload</button>
    </section>
  );
}

export class ErrorBoundary extends Component<
  PropsWithChildren,
  { failed: boolean }
> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    if (this.state.failed)
      return (
        <main role="alert">
          <StartupReady />
          <h1>Something went wrong</h1>
          <p>Reload the application to try again.</p>
          <button onClick={() => window.location.reload()}>Reload</button>
        </main>
      );
    return this.props.children;
  }
}
