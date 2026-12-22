import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import { NotificationOverlayApp } from './components/NotificationOverlayApp';
import { ToastProvider } from './components/LiquidToast';
import { t } from './utils/i18n';
import './styles/iosLiquidGlass.css';

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
  stack: string;
  copied: boolean;
}

class AppErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { hasError: false, message: '', stack: '', copied: false };

  static getDerivedStateFromError(err: unknown): Partial<ErrorBoundaryState> {
    const message = err instanceof Error ? err.message : String(err || 'Unknown UI error');
    const stack = err instanceof Error && err.stack ? err.stack : '';
    return { hasError: true, message, stack };
  }

  componentDidCatch(err: unknown, info: React.ErrorInfo) {
    console.error('Mirage UI crashed:', err, info);
    if (info?.componentStack && !this.state.stack) {
      this.setState({ stack: info.componentStack });
    }
  }

  private copiedTimer: number | null = null;

  componentDidMount() {
    window.addEventListener('unhandledrejection', this.handleUnhandledRejection);
  }

  componentWillUnmount() {
    window.removeEventListener('unhandledrejection', this.handleUnhandledRejection);
    if (this.copiedTimer !== null) {
      window.clearTimeout(this.copiedTimer);
      this.copiedTimer = null;
    }
  }

  private handleUnhandledRejection = (ev: PromiseRejectionEvent) => {
    const reason = ev.reason;
    const msg = reason instanceof Error ? reason.message : String(reason || '');
    // Ignore expected AbortError cancellations
    if (reason && typeof reason === 'object' && 'name' in reason && (reason as { name?: string }).name === 'AbortError') {
      return;
    }
    if (msg.toLowerCase().includes('abort')) return;
    console.warn('Unhandled promise rejection:', reason);
  };

  private handleCopyDetails = () => {
    const details = `${this.state.message}\n\n${this.state.stack}`.trim();
    if (!details || !navigator.clipboard) return;
    void navigator.clipboard.writeText(details).then(() => {
      this.setState({ copied: true });
      if (this.copiedTimer !== null) window.clearTimeout(this.copiedTimer);
      this.copiedTimer = window.setTimeout(() => {
        this.copiedTimer = null;
        this.setState({ copied: false });
      }, 2000);
    }).catch(() => {});
  };

  private handleDrag = (e: React.MouseEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement)?.closest('button')) return;
    if ('__TAURI_INTERNALS__' in window || '__TAURI__' in window) {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('start_window_drag'))
        .catch(() => {});
    }
  };

  private handleClose = () => {
    if ('__TAURI_INTERNALS__' in window || '__TAURI__' in window) {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('window_close_app'))
        .catch(() => window.close());
    } else {
      window.close();
    }
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }
    return (
      <div
        style={{
          position: 'fixed',
          inset: 0,
          display: 'flex',
          flexDirection: 'column',
          background: '#0d0f14',
          color: '#f2f4f8',
          fontFamily: 'system-ui, -apple-system, Segoe UI, sans-serif',
        }}
      >
        <div
          data-tauri-drag-region
          onMouseDown={this.handleDrag}
          style={{
            height: 36,
            padding: '0 10px 0 14px',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            background: 'rgba(255,255,255,0.04)',
            borderBottom: '1px solid rgba(255,255,255,0.08)',
            userSelect: 'none',
            cursor: 'grab',
          }}
        >
          <span style={{ fontSize: 13, fontWeight: 700 }}>{t('error_ui_title')}</span>
          <button
            type="button"
            onClick={this.handleClose}
            style={{
              border: 'none',
              background: 'transparent',
              color: '#f2f4f8',
              fontSize: 16,
              cursor: 'pointer',
              padding: '4px 8px',
            }}
            aria-label={t('tb_close')}
          >
            ✕
          </button>
        </div>
        <div
          style={{
            flex: 1,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 24,
            textAlign: 'center',
            gap: 12,
          }}
        >
          <div style={{ fontSize: 16, fontWeight: 600 }}>{t('error_ui_heading')}</div>
          <div
            style={{
              maxWidth: 520,
              fontSize: 12.5,
              color: 'rgba(255,255,255,0.7)',
              background: 'rgba(255,255,255,0.06)',
              padding: '8px 12px',
              borderRadius: 8,
              wordBreak: 'break-word',
            }}
          >
            {this.state.message}
          </div>
          <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', justifyContent: 'center' }}>
            <button
              type="button"
              onClick={() => window.location.reload()}
              style={{
                border: 'none',
                borderRadius: 10,
                padding: '9px 18px',
                background: '#4082bc',
                color: '#fff',
                fontSize: 13.5,
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              {t('error_ui_reload')}
            </button>
            <button
              type="button"
              onClick={this.handleCopyDetails}
              style={{
                border: '1px solid rgba(255,255,255,0.18)',
                borderRadius: 10,
                padding: '9px 16px',
                background: 'rgba(255,255,255,0.06)',
                color: '#f2f4f8',
                fontSize: 13.5,
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              {this.state.copied ? t('error_ui_copied') : t('error_ui_copy')}
            </button>
          </div>
        </div>
      </div>
    );
  }
}

const isNotificationOverlay =
  typeof window !== 'undefined' &&
  new URLSearchParams(window.location.search).get('mode') === 'notifications';

if (isNotificationOverlay && typeof document !== 'undefined') {
  document.documentElement.classList.add('mirage-notif-window');
  document.documentElement.style.background = 'transparent';
}

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <AppErrorBoundary>
      {isNotificationOverlay ? (
        <NotificationOverlayApp />
      ) : (
        <ToastProvider>
          <App />
        </ToastProvider>
      )}
    </AppErrorBoundary>
  </React.StrictMode>
);
