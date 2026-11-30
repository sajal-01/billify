import { Component, type PropsWithChildren } from "react";
import { Link } from "react-router";

export function RouteError() {
  return (
    <section role="alert">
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
          <h1>Something went wrong</h1>
          <p>Reload the application to try again.</p>
          <button onClick={() => window.location.reload()}>Reload</button>
        </main>
      );
    return this.props.children;
  }
}
