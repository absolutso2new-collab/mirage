import React, { useCallback, useEffect, useRef, useState } from 'react';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { getGradientPair, getInitials } from './Avatar';
import { IconClose, IconPhone, IconPhoneHangup } from './Icons';

export interface DesktopNotificationItem {
  id: string;
  chat_id: number;
  title: string;
  body: string;
  avatar_url?: string | null;
  initials?: string | null;
  avatar_seed: number;
  corner: string;
  created_at_ms: number;
  kind?: 'message' | 'call';
  call_id_str?: string | null;
  is_video?: boolean;
}

const NOTIF_TTL_MS = 5500;
const EXIT_ANIM_MS = 170;

export const NotificationOverlayApp: React.FC = () => {
  const [items, setItems] = useState<DesktopNotificationItem[]>([]);
  const [exitingIds, setExitingIds] = useState<Record<string, boolean>>({});
  const [failedAvatars, setFailedAvatars] = useState<Record<string, boolean>>({});
  const hoveredRef = useRef(false);
  const pauseStartedAtRef = useRef<number | null>(null);
  const itemsRef = useRef<DesktopNotificationItem[]>([]);
  itemsRef.current = items;
  const exitingIdsRef = useRef<Record<string, boolean>>({});
  exitingIdsRef.current = exitingIds;
  const expiryTimerRef = useRef<number | null>(null);
  const dismissTimersRef = useRef<Record<string, number>>({});

  useEffect(() => {
    document.documentElement.classList.add('mirage-notif-window');
    const syncColorScheme = () => {
      let scheme: 'light' | 'dark' = 'dark';
      try {
        const storedScheme = localStorage.getItem('mirage_color_scheme');
        const storedMode = localStorage.getItem('mirage_theme_mode');
        if (storedScheme === 'light' || storedScheme === 'dark') {
          scheme = storedScheme;
        } else if (storedMode === 'day') {
          scheme = 'light';
        } else if (storedMode) {
          scheme = 'dark';
        } else if (window.matchMedia('(prefers-color-scheme: light)').matches) {
          scheme = 'light';
        }
      } catch {
        // default dark
      }
      document.documentElement.setAttribute('data-color-scheme', scheme);
      document.documentElement.style.colorScheme = scheme;
    };
    syncColorScheme();
    const mql = window.matchMedia('(prefers-color-scheme: light)');
    mql.addEventListener('change', syncColorScheme);
    window.addEventListener('storage', syncColorScheme);

    let unlisten: (() => void) | undefined;
    let cancelled = false;

    (async () => {
      try {
        const [{ invoke }, { listen }] = await Promise.all([
          import('@tauri-apps/api/core'),
          import('@tauri-apps/api/event'),
        ]);
        const un = await listen<DesktopNotificationItem[]>('mirage://notifications-sync', (ev) => {
          if (!cancelled && Array.isArray(ev.payload)) {
            const payload = ev.payload;
            setItems(payload);
            const activeSet = new Set(payload.map((x) => x.id));
            setExitingIds((prev) => {
              const next: Record<string, boolean> = {};
              for (const k of Object.keys(prev)) {
                if (activeSet.has(k)) next[k] = true;
              }
              return Object.keys(next).length === Object.keys(prev).length ? prev : next;
            });
            if (payload.length === 0) {
              hoveredRef.current = false;
              pauseStartedAtRef.current = null;
              void invoke('hide_desktop_notification_window').catch(() => {});
            }
          }
        });
        if (cancelled) {
          un();
          return;
        }
        unlisten = un;
        const initial = await invoke<DesktopNotificationItem[]>('get_desktop_notifications');
        if (!cancelled && Array.isArray(initial)) {
          setItems(initial);
        }
        if (!cancelled) {
          await invoke('notif_overlay_ready');
        }
      } catch {
        // ignore outside Tauri
      }
    })();

    return () => {
      cancelled = true;
      mql.removeEventListener('change', syncColorScheme);
      window.removeEventListener('storage', syncColorScheme);
      unlisten?.();
      if (expiryTimerRef.current !== null) {
        window.clearTimeout(expiryTimerRef.current);
        expiryTimerRef.current = null;
      }
      for (const tid of Object.values(dismissTimersRef.current)) {
        window.clearTimeout(tid);
      }
      dismissTimersRef.current = {};
    };
  }, []);

  const finishDismissOne = useCallback(async (id: string) => {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('dismiss_desktop_notification', { id });
    } catch {
      setItems((prev) => prev.filter((x) => x.id !== id));
    }
  }, []);

  const dismissOne = useCallback(
    (id: string) => {
      if (exitingIdsRef.current[id]) return;
      setExitingIds((prev) => ({ ...prev, [id]: true }));
      if (dismissTimersRef.current[id]) {
        window.clearTimeout(dismissTimersRef.current[id]);
      }
      dismissTimersRef.current[id] = window.setTimeout(() => {
        delete dismissTimersRef.current[id];
        void finishDismissOne(id);
      }, EXIT_ANIM_MS);
    },
    [finishDismissOne]
  );

  const dismissAll = useCallback(async () => {
    const allIds = itemsRef.current.map((x) => x.id);
    if (allIds.length > 0) {
      setExitingIds((prev) => {
        const next = { ...prev };
        for (const id of allIds) next[id] = true;
        return next;
      });
      await new Promise((r) => window.setTimeout(r, EXIT_ANIM_MS));
    }
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('dismiss_all_desktop_notifications');
      await invoke('hide_desktop_notification_window');
    } catch {
      setItems([]);
    }
  }, []);

  const openChat = useCallback(async (chatId: number) => {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('open_chat_from_notification', { chatId });
    } catch {
      // ignore
    }
  }, []);

  const respondCall = useCallback(
    async (callIdStr: string, action: 'accept' | 'accept_video' | 'decline' | 'open') => {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('respond_incoming_call_from_notification', {
          callIdStr,
          action,
        });
      } catch {
        // ignore
      }
    },
    []
  );

  const scheduleNextExpiry = useCallback(() => {
    if (expiryTimerRef.current !== null) {
      window.clearTimeout(expiryTimerRef.current);
      expiryTimerRef.current = null;
    }
    if (hoveredRef.current || itemsRef.current.length === 0) return;

    const now = Date.now();
    let earliestRemaining = Infinity;
    const expiredIds: string[] = [];
    for (const item of itemsRef.current) {
      if (item.kind === 'call') continue;
      if (exitingIdsRef.current[item.id]) continue;
      const remaining = NOTIF_TTL_MS - (now - item.created_at_ms);
      if (remaining <= 16) {
        expiredIds.push(item.id);
      } else if (remaining < earliestRemaining) {
        earliestRemaining = remaining;
      }
    }
    for (const id of expiredIds) {
      dismissOne(id);
    }
    if (Number.isFinite(earliestRemaining) && earliestRemaining > 0) {
      expiryTimerRef.current = window.setTimeout(() => {
        expiryTimerRef.current = null;
        scheduleNextExpiry();
      }, earliestRemaining + 12);
    }
  }, [dismissOne]);

  useEffect(() => {
    return () => {
      for (const tid of Object.values(dismissTimersRef.current)) {
        window.clearTimeout(tid);
      }
      dismissTimersRef.current = {};
    };
  }, []);

  // Exact single-shot timer for auto-dismiss (0 idle wakeups when empty or waiting)
  useEffect(() => {
    scheduleNextExpiry();
    return () => {
      if (expiryTimerRef.current !== null) {
        window.clearTimeout(expiryTimerRef.current);
        expiryTimerRef.current = null;
      }
    };
  }, [items, scheduleNextExpiry]);

  const corner = items[items.length - 1]?.corner || 'bottom-right';
  const isTopCorner = corner.startsWith('top');

  const hideAllButton =
    items.length >= 2 ? (
      <button
        type="button"
        className="tg-notif-hide-all"
        onClick={() => void dismissAll()}
      >
        Скрыть все
      </button>
    ) : null;

  return (
    <div
      className={`tg-notif-root ${isTopCorner ? 'is-top' : 'is-bottom'}`}
      onMouseEnter={() => {
        hoveredRef.current = true;
        pauseStartedAtRef.current = Date.now();
        if (expiryTimerRef.current !== null) {
          window.clearTimeout(expiryTimerRef.current);
          expiryTimerRef.current = null;
        }
      }}
      onMouseLeave={() => {
        hoveredRef.current = false;
        if (pauseStartedAtRef.current !== null) {
          const pausedDelta = Date.now() - pauseStartedAtRef.current;
          pauseStartedAtRef.current = null;
          setItems((prev) =>
            prev.map((item) => ({
              ...item,
              created_at_ms: item.created_at_ms + pausedDelta,
            }))
          );
        } else {
          scheduleNextExpiry();
        }
      }}
    >
      {!isTopCorner && hideAllButton}

      {items.map((item) => {
        const [gradA] = getGradientPair(item.avatar_seed || item.chat_id);
        const initials = item.initials || getInitials(item.title);
        const showImg = Boolean(item.avatar_url) && !failedAvatars[item.id];
        const isExiting = Boolean(exitingIds[item.id]);

        if (item.kind === 'call') {
          const callId = item.call_id_str || item.id.replace(/^call_/, '');
          return (
            <div
              key={item.id}
              className={`tg-notif-card is-call ${isExiting ? 'is-exiting' : ''}`}
            >
              <button
                type="button"
                className="tg-notif-card-main tg-notif-call-top"
                onClick={() => void respondCall(callId, 'open')}
              >
                <div
                  className="tg-notif-avatar is-call-ring"
                  style={!showImg ? { background: gradA } : undefined}
                >
                  {showImg ? (
                    <img
                      src={item.avatar_url || ''}
                      alt={item.title}
                      decoding="async"
                      className="tg-notif-avatar-img"
                      draggable={false}
                      onError={() =>
                        setFailedAvatars((prev) =>
                          prev[item.id] ? prev : { ...prev, [item.id]: true }
                        )
                      }
                    />
                  ) : (
                    <span className="tg-notif-avatar-initials">{initials}</span>
                  )}
                </div>

                <div className="tg-notif-content">
                  <div className="tg-notif-title">
                    {renderTextWithAppleEmojis(item.title, 15, `nt_${item.id}`)}
                  </div>
                  <div className="tg-notif-body is-call-sub">
                    {item.body || (item.is_video ? 'Входящий видеозвонок' : 'Входящий звонок')}
                  </div>
                </div>
              </button>

              <div className="tg-notif-call-actions">
                <button
                  type="button"
                  className="tg-notif-call-btn is-decline"
                  onClick={() => void respondCall(callId, 'decline')}
                >
                  <IconPhoneHangup size={14} />
                  <span>Отклонить</span>
                </button>
                <button
                  type="button"
                  className="tg-notif-call-btn is-accept"
                  onClick={() =>
                    void respondCall(callId, item.is_video ? 'accept_video' : 'accept')
                  }
                >
                  <IconPhone size={14} />
                  <span>Принять</span>
                </button>
              </div>
            </div>
          );
        }

        const arrowIdx = item.title.indexOf(' → ');
        const titleLeft = arrowIdx > 0 ? item.title.slice(0, arrowIdx) : item.title;
        const titleRight = arrowIdx > 0 ? item.title.slice(arrowIdx + 3) : null;

        return (
          <div
            key={item.id}
            className={`tg-notif-card ${isExiting ? 'is-exiting' : ''}`}
          >
            <button
              type="button"
              className="tg-notif-card-main"
              onClick={() => void openChat(item.chat_id)}
            >
              <div
                className="tg-notif-avatar"
                style={!showImg ? { background: gradA } : undefined}
              >
                {showImg ? (
                  <img
                    src={item.avatar_url || ''}
                    alt={item.title}
                    decoding="async"
                    className="tg-notif-avatar-img"
                    draggable={false}
                    onError={() =>
                      setFailedAvatars((prev) =>
                        prev[item.id] ? prev : { ...prev, [item.id]: true }
                      )
                    }
                  />
                ) : (
                  <span className="tg-notif-avatar-initials">{initials}</span>
                )}
              </div>

              <div className="tg-notif-content">
                <div className="tg-notif-title">
                  {renderTextWithAppleEmojis(titleLeft, 15, `nt_${item.id}`)}
                  {titleRight && (
                    <>
                      <span className="tg-notif-title-sep">→</span>
                      <span className="tg-notif-title-target">
                        {renderTextWithAppleEmojis(titleRight, 14, `ntr_${item.id}`)}
                      </span>
                    </>
                  )}
                </div>
                <div className="tg-notif-body">
                  {renderTextWithAppleEmojis(item.body, 14, `nb_${item.id}`)}
                </div>
              </div>
            </button>

            <button
              type="button"
              className="tg-notif-close"
              aria-label="Скрыть уведомление"
              onClick={() => dismissOne(item.id)}
            >
              <IconClose size={13} strokeWidth={1.6} />
            </button>
          </div>
        );
      })}

      {isTopCorner && hideAllButton}
    </div>
  );
};
