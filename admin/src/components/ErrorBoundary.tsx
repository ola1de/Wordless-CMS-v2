/**
 * Error boundary for the lazy pages. A chunk that never loads (or a
 * page that throws on render) used to leave the admin on "Loading
 * page…" forever — there was no boundary anywhere. Now the owner gets
 * a plain explanation and a Retry button instead of a stuck spinner.
 */
import { Component } from "react";
import type { ReactNode } from "react";
import { Button, Card } from "./elements";

interface Props {
  /** Changing this remounts the boundary and clears the error. */
  resetKey: string;
  children: ReactNode;
}

interface State {
  error: Error | null;
}

export class PageErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error): void {
    // eslint-disable-next-line no-console
    console.error("Admin page failed to load:", error);
  }

  componentDidUpdate(prevProps: Props): void {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error !== null) {
      this.setState({ error: null });
    }
  }

  render(): ReactNode {
    if (this.state.error !== null) {
      return (
        <Card title="This page couldn't load">
          <p style={{ marginTop: 0 }}>
            Something went wrong opening this page — usually a stalled connection, not your content. Your work is
            safe; nothing was changed.
          </p>
          <p className="muted">{this.state.error.message}</p>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <Button variant="primary" onClick={() => this.setState({ error: null })}>
              Try again
            </Button>
            <Button variant="secondary" onClick={() => window.location.reload()}>
              Reload the page
            </Button>
          </div>
        </Card>
      );
    }
    return this.props.children;
  }
}
