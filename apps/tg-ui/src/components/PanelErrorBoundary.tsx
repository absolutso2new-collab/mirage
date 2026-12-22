import React from 'react';

interface PanelErrorBoundaryProps {
  panelName: string;
  resetKey?: string | number | null;
  children: React.ReactNode;
}

interface PanelErrorBoundaryState {
  hasError: boolean;
  message: string;
}

export class PanelErrorBoundary extends React.Component<
  PanelErrorBoundaryProps,
  PanelErrorBoundaryState
> {
  state: PanelErrorBoundaryState = { hasError: false, message: '' };

  static getDerivedStateFromError(err: unknown): PanelErrorBoundaryState {
    return {
      hasError: true,
      message: err instanceof Error ? err.message : String(err || 'Ошибка рендера'),
    };
  }

  componentDidCatch(err: unknown, info: React.ErrorInfo): void {
    console.warn(`PanelErrorBoundary (${this.props.panelName}):`, err, info);
  }

  componentDidUpdate(prevProps: PanelErrorBoundaryProps): void {
    if (this.state.hasError && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ hasError: false, message: '' });
    }
  }

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }
    return (
      <div
        role="alert"
        style={{
          flex: 1,
          minWidth: 0,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          gap: 10,
          padding: 20,
          textAlign: 'center',
          color: 'var(--text-secondary)',
          background: 'var(--bg-primary)',
        }}
      >
        <div style={{ fontSize: 14, fontWeight: 600, color: 'var(--text-primary)' }}>
          Сбой панели «{this.props.panelName}»
        </div>
        <div style={{ fontSize: 12, maxWidth: 320, wordBreak: 'break-word' }}>
          {this.state.message}
        </div>
        <button
          type="button"
          className="ios-btn-primary"
          onClick={() => this.setState({ hasError: false, message: '' })}
        >
          Перезагрузить панель
        </button>
      </div>
    );
  }
}
