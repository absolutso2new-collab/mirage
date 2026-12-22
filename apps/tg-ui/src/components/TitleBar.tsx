import React, { useEffect, useRef, useState } from 'react';
import { DaemonStatus } from '../types/mirage';
import { useI18n } from '../utils/i18n';
import { IconClose } from './Icons';

interface TitleBarProps {
  status: DaemonStatus | null;
  unreadTotal?: number;
  onTrimRam: () => Promise<void> | void;
}

export const TitleBar: React.FC<TitleBarProps> = ({ status, unreadTotal = 0, onTrimRam }) => {
  const { t } = useI18n();
  const [isMaximized, setIsMaximized] = useState(false);
  const dragInFlightRef = useRef(false);
  const dragResetTimerRef = useRef<number | null>(null);

  const isTauri =
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

  useEffect(() => {
    if (!isTauri) return;

    let cancelled = false;
    let unlisten: (() => void) | undefined;
    let resizeDebounceTimer: number | null = null;
    (async () => {
      try {
        const { getCurrentWindow } = await import('@tauri-apps/api/window');
        const win = getCurrentWindow();
        const max = await win.isMaximized();
        if (!cancelled) setIsMaximized(max);
        const fn = await win.onResized(() => {
          if (cancelled) return;
          if (resizeDebounceTimer !== null) {
            window.clearTimeout(resizeDebounceTimer);
          }
          resizeDebounceTimer = window.setTimeout(async () => {
            resizeDebounceTimer = null;
            try {
              if (!cancelled) {
                setIsMaximized(await win.isMaximized());
              }
            } catch {
              // ignore
            }
          }, 120);
        });
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      } catch {
        // non-Tauri browser preview
      }
    })();

    const resetDragFlag = () => {
      dragInFlightRef.current = false;
      if (dragResetTimerRef.current !== null) {
        window.clearTimeout(dragResetTimerRef.current);
        dragResetTimerRef.current = null;
      }
    };
    window.addEventListener('mouseup', resetDragFlag);
    window.addEventListener('blur', resetDragFlag);

    return () => {
      cancelled = true;
      if (resizeDebounceTimer !== null) {
        window.clearTimeout(resizeDebounceTimer);
      }
      resetDragFlag();
      window.removeEventListener('mouseup', resetDragFlag);
      window.removeEventListener('blur', resetDragFlag);
      unlisten?.();
    };
  }, [isTauri]);

  const handleMinimize = async () => {
    if (!isTauri) return;
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().minimize();
    } catch {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('window_minimize');
      } catch {
        // ignore
      }
    }
  };

  const handleToggleMaximize = async () => {
    if (!isTauri) return;
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().toggleMaximize();
      setIsMaximized(await getCurrentWindow().isMaximized());
    } catch {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const maxed = await invoke<boolean>('window_toggle_maximize');
        setIsMaximized(Boolean(maxed));
      } catch {
        // ignore
      }
    }
  };

  const handleClose = async () => {
    if (!isTauri) return;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('window_hide_to_tray');
    } catch {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('window_close_app');
      } catch {
        try {
          const { getCurrentWindow } = await import('@tauri-apps/api/window');
          await getCurrentWindow().hide();
        } catch {
          // ignore
        }
      }
    }
  };

  const handleHeaderMouseDown = (e: React.MouseEvent<HTMLElement>) => {
    if (!isTauri || e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest('button, a, input, select, textarea, [data-no-drag]')) {
      return;
    }
    if (e.detail === 2) {
      e.preventDefault();
      void handleToggleMaximize();
      return;
    }
    if (dragInFlightRef.current) return;
    dragInFlightRef.current = true;
    if (dragResetTimerRef.current !== null) {
      window.clearTimeout(dragResetTimerRef.current);
    }
    dragResetTimerRef.current = window.setTimeout(() => {
      dragInFlightRef.current = false;
      dragResetTimerRef.current = null;
    }, 250);
    e.preventDefault();
    void (async () => {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('start_window_drag');
      } catch {
        // ignore
      }
    })();
  };

  const isOnline = status?.telegram_connected ?? false;
  const ramMb = status?.working_set_bytes
    ? `${(status.working_set_bytes / (1024 * 1024)).toFixed(0)} MB`
    : '';

  return (
    <header
      className="ios-titlebar"
      onMouseDown={handleHeaderMouseDown}
    >
      <div className="ios-titlebar-brand">
        <span className="td-titlebar-caption">Mirage</span>
        {unreadTotal > 0 && (
          <span className="td-titlebar-unread-pill">{unreadTotal > 999 ? '999+' : unreadTotal}</span>
        )}
        <button
          type="button"
          className="td-titlebar-dot-btn"
          data-no-drag="true"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={() => void onTrimRam()}
          title={`${isOnline ? t('tb_connected') : t('tb_offline')}${ramMb ? ` · ${ramMb}` : ''} (${t('tb_trim_ram')})`}
        >
          <span
            className="td-titlebar-dot"
            style={{ background: isOnline ? 'var(--tg-green)' : 'var(--tg-amber)' }}
          />
          {!isOnline && <span className="td-titlebar-sub">{t('tb_offline')}</span>}
        </button>
      </div>

      <div className="ios-titlebar-spacer" />

      <div className="ios-titlebar-actions" data-no-drag="true">
        <div className="ios-win-controls">
          <button
            type="button"
            className="ios-win-btn"
            data-no-drag="true"
            onMouseDown={(e) => e.stopPropagation()}
            onClick={() => void handleMinimize()}
            title={t('tb_minimize')}
            aria-label={t('tb_minimize')}
          >
            <svg width="10" height="10" viewBox="0 0 10 10">
              <rect x="0" y="5" width="10" height="1" fill="currentColor" />
            </svg>
          </button>
          <button
            type="button"
            className="ios-win-btn"
            data-no-drag="true"
            onMouseDown={(e) => e.stopPropagation()}
            onClick={() => void handleToggleMaximize()}
            title={isMaximized ? t('tb_restore') : t('tb_maximize')}
            aria-label={isMaximized ? t('tb_restore') : t('tb_maximize')}
          >
            {isMaximized ? (
              <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
                <rect x="0.75" y="2.75" width="6.5" height="6.5" stroke="currentColor" strokeWidth="1" />
                <path d="M2.75 2.75V0.75H9.25V7.25H7.25" stroke="currentColor" strokeWidth="1" />
              </svg>
            ) : (
              <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
                <rect x="0.75" y="0.75" width="8.5" height="8.5" stroke="currentColor" strokeWidth="1" />
              </svg>
            )}
          </button>
          <button
            type="button"
            className="ios-win-btn close"
            data-no-drag="true"
            onMouseDown={(e) => e.stopPropagation()}
            onClick={() => void handleClose()}
            title={t('tb_close')}
            aria-label={t('tb_close')}
          >
            <IconClose size={13} strokeWidth={1.5} />
          </button>
        </div>
      </div>
    </header>
  );
};
