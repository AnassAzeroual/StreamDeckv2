// Top-level crash guard: a render error in any screen/page must not leave the
// app blank. Presents a recoverable full-screen error and keeps the details in
// the console for diagnostics.

import { Component, type ErrorInfo, type ReactNode } from "react";
import { CircleAlert, RefreshCw } from "lucide-react";

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  override state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("StreamDeck UI error", error, info.componentStack);
  }

  override render() {
    const { error } = this.state;
    if (!error) {
      return this.props.children;
    }
    return (
      <div className="status-screen" role="alert" data-testid="ui-error">
        <div className="status-icon status-icon-error" aria-hidden="true">
          <CircleAlert size={34} />
        </div>
        <h1>StreamDeck hit a UI error</h1>
        <p className="status-detail">{error.message || "An unexpected rendering error occurred."}</p>
        <p className="status-detail">Your PC connection and saved pages are unaffected. Reload the app to continue.</p>
        <button type="button" className="primary-button" onClick={() => window.location.reload()}>
          <RefreshCw size={16} /> Reload app
        </button>
      </div>
    );
  }
}
