import { Component, type ErrorInfo, type ReactNode } from "react";
import { reportCrash } from "../lib/crashReporter";

interface Props {
  readonly children: ReactNode;
  readonly label?: string;
  readonly fallbackRaw?: string;
  readonly fullScreen?: boolean;
}

interface State {
  readonly error: Error | null;
}

export class WidgetErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error(`[WidgetErrorBoundary:${this.props.label ?? "app"}]`, error, info.componentStack);
    reportCrash({
      source: "react_boundary",
      message: `[${this.props.label ?? "app"}] ${error.message || "Unexpected rendering error"}`,
      stack: `${error.stack || ""}\n${info.componentStack || ""}`.trim(),
    });
  }

  componentDidUpdate(prevProps: Props) {
    if (this.state.error && prevProps.fallbackRaw !== this.props.fallbackRaw) {
      this.setState({ error: null });
    }
  }

  render() {
    if (!this.state.error) return this.props.children;
    const msg = this.state.error.message || "Unexpected rendering error";

    if (this.props.fullScreen) {
      return (
        <div
          style={{
            minHeight: "100vh",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: 12,
            padding: 24,
            background: "var(--bg-canvas, #1c1c1e)",
            color: "var(--ink, #eceef0)",
            fontFamily: "var(--font-sans, 'Segoe UI', system-ui, sans-serif)",
            textAlign: "center",
          }}
        >
          <div style={{ fontSize: 16, fontWeight: 600 }}>Something went wrong rendering this view</div>
          <div style={{ fontSize: 12.5, opacity: 0.75, maxWidth: 520, wordBreak: "break-word" }}>
            {msg}
          </div>
          <button
            type="button"
            onClick={() => window.location.reload()}
            style={{
              marginTop: 6,
              padding: "7px 14px",
              borderRadius: 8,
              border: "1px solid var(--border-strong, rgba(255,255,255,0.2))",
              background: "var(--bg-surface, #232326)",
              color: "inherit",
              cursor: "pointer",
              fontSize: 13,
            }}
          >
            Reload Zeto
          </button>
        </div>
      );
    }

    return (
      <div
        className="zbCodeBox"
        role="alert"
        style={{
          padding: "10px 12px",
          fontSize: 12.5,
          color: "var(--ink-secondary, var(--ink-muted))",
        }}
      >
        <div style={{ fontWeight: 600, marginBottom: 4 }}>
          Could not render {this.props.label || "visual"}: {msg}
        </div>
        {this.props.fallbackRaw ? (
          <pre className="zbGenFallbackPre" style={{ margin: 0, maxHeight: 180, overflow: "auto" }}>
            {this.props.fallbackRaw}
          </pre>
        ) : null}
      </div>
    );
  }
}
