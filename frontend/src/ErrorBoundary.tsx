import React from 'react';

type ErrorBoundaryState = { error: Error | null };

export default class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error('QueryForge UI error', error, info);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="crash-screen">
        <div className="crash-card">
          <h1>QueryForge hit an error</h1>
          <p>The interface could not render. Your saved connections are untouched.</p>
          <pre>{this.state.error.message}</pre>
          <button className="btn primary" onClick={() => window.location.reload()}>
            Reload QueryForge
          </button>
        </div>
      </div>
    );
  }
}
