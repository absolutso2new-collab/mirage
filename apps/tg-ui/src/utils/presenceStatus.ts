import { useEffect, useState } from 'react';
import { acquireMediaUrl } from '../api/mediaCache';
import { isWindowActive, subscribeWindowActivity } from './windowActivity';
import { getCurrentUiLang, getIntlLocale } from './i18n';

export const SERVICE_PEER_IDS = new Set<number>([777000, 42777, 333000]);

export function isServicePeerId(chatId?: number | null): boolean {
  return typeof chatId === 'number' && SERVICE_PEER_IDS.has(chatId);
}

function pluralRu(n: number, one: string, few: string, many: string): string {
  const mod100 = Math.abs(n) % 100;
  const mod10 = mod100 % 10;
  if (mod100 > 10 && mod100 < 20) return many;
  if (mod10 > 1 && mod10 < 5) return few;
  if (mod10 === 1) return one;
  return many;
}

export function formatLastSeenFromUnix(tsSec: number, nowSec: number, lang = getCurrentUiLang()): string {
  const isRu = lang === 'ru';
  const isUk = lang === 'uk';
  const isDe = lang === 'de';
  const diff = Math.max(0, Math.floor(nowSec - tsSec));
  if (diff < 60) {
    return isRu ? 'был(а) только что' : isUk ? 'був(ла) щойно' : isDe ? 'gerade eben gesehen' : 'last seen just now';
  }
  if (diff < 3600) {
    const mins = Math.floor(diff / 60);
    if (isRu) return `был(а) ${mins} ${pluralRu(mins, 'минуту', 'минуты', 'минут')} назад`;
    if (isUk) return `був(ла) ${mins} хв тому`;
    if (isDe) return `vor ${mins} Min. gesehen`;
    return `last seen ${mins}m ago`;
  }
  const d = new Date(tsSec * 1000);
  const nowD = new Date(nowSec * 1000);
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  const sameDay =
    d.getFullYear() === nowD.getFullYear() &&
    d.getMonth() === nowD.getMonth() &&
    d.getDate() === nowD.getDate();
  if (sameDay) {
    if (diff < 4 * 3600) {
      const hrs = Math.floor(diff / 3600);
      if (isRu) return `был(а) ${hrs} ${pluralRu(hrs, 'час', 'часа', 'часов')} назад`;
      if (isUk) return `був(ла) ${hrs} год тому`;
      if (isDe) return `vor ${hrs} Std. gesehen`;
      return `last seen ${hrs}h ago`;
    }
    if (isRu) return `был(а) сегодня в ${hh}:${mm}`;
    if (isUk) return `був(ла) сьогодні о ${hh}:${mm}`;
    if (isDe) return `heute um ${hh}:${mm} gesehen`;
    return `last seen today at ${hh}:${mm}`;
  }
  const yest = new Date(nowD);
  yest.setDate(nowD.getDate() - 1);
  const isYesterday =
    d.getFullYear() === yest.getFullYear() &&
    d.getMonth() === yest.getMonth() &&
    d.getDate() === yest.getDate();
  if (isYesterday) {
    if (isRu) return `был(а) вчера в ${hh}:${mm}`;
    if (isUk) return `був(ла) вчора о ${hh}:${mm}`;
    if (isDe) return `gestern um ${hh}:${mm} gesehen`;
    return `last seen yesterday at ${hh}:${mm}`;
  }
  const formatted = d.toLocaleDateString(getIntlLocale(lang));
  if (isRu) return `был(а) ${formatted}`;
  if (isUk) return `був(ла) ${formatted}`;
  if (isDe) return `zuletzt gesehen ${formatted}`;
  return `last seen ${formatted}`;
}

export interface PresenceInput {
  chat_id?: number | null;
  chat_type?: string | null;
  is_bot?: boolean;
  is_online?: boolean;
  last_seen_text?: string | null;
  status_was_online_at?: number | null;
  status_online_expires_at?: number | null;
}

export interface LivePresenceResult {
  isOnline: boolean;
  text: string;
}

export function computeLivePresence(
  peer: PresenceInput | null | undefined,
  nowSec: number,
  meUserId?: number | null,
  lang = getCurrentUiLang()
): LivePresenceResult {
  if (!peer) return { isOnline: false, text: '' };
  const isRu = lang === 'ru';
  const isUk = lang === 'uk';
  const isDe = lang === 'de';
  const cid = peer.chat_id ?? 0;
  if (isServicePeerId(cid)) {
    return {
      isOnline: false,
      text: isRu ? 'служебные уведомления' : isUk ? 'службові сповіщення' : isDe ? 'Servicemeldungen' : 'service notifications',
    };
  }
  if (peer.is_bot) {
    return { isOnline: false, text: isRu || isUk ? 'бот' : isDe ? 'Bot' : 'bot' };
  }
  if (meUserId && cid === meUserId) {
    return { isOnline: false, text: '' };
  }
  if (peer.chat_type && peer.chat_type !== 'private') {
    return { isOnline: false, text: '' };
  }

  const onlineText = isRu ? 'в сети' : isUk ? 'в мережі' : isDe ? 'online' : 'online';
  const expires = peer.status_online_expires_at;
  if (typeof expires === 'number' && expires > 0) {
    if (expires >= nowSec) {
      return { isOnline: true, text: onlineText };
    }
    return { isOnline: false, text: formatLastSeenFromUnix(expires, nowSec, lang) };
  }

  const wasOnline = peer.status_was_online_at;
  if (typeof wasOnline === 'number' && wasOnline > 0) {
    return { isOnline: false, text: formatLastSeenFromUnix(wasOnline, nowSec, lang) };
  }

  if (peer.is_online) {
    return { isOnline: true, text: onlineText };
  }
  return { isOnline: false, text: peer.last_seen_text || '' };
}

/**
 * Lightweight presence clock that updates every 30s only while the window is visible.
 */
export function usePresenceClock(intervalMs = 30000): number {
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    let timer: number | null = null;
    const stop = () => {
      if (timer !== null) {
        window.clearInterval(timer);
        timer = null;
      }
    };
    const start = () => {
      if (timer !== null || !isWindowActive()) return;
      timer = window.setInterval(() => {
        if (isWindowActive()) {
          setNowSec(Math.floor(Date.now() / 1000));
        }
      }, intervalMs);
    };
    const unsubActivity = subscribeWindowActivity((active) => {
      if (!active) {
        stop();
      } else {
        setNowSec(Math.floor(Date.now() / 1000));
        start();
      }
    });
    start();
    return () => {
      stop();
      unsubActivity();
    };
  }, [intervalMs]);

  return nowSec;
}

/**
 * Pauses all other <video> and <audio> elements in the document so only one
 * audio stream plays at a time (prevents WebView2 dual-stream stuttering/lag).
 */
export function pauseOtherMediaElements(except?: HTMLMediaElement | null): void {
  if (typeof document === 'undefined') return;
  const exceptSrc = except?.getAttribute('src') || except?.currentSrc || '__pause_all__';
  window.dispatchEvent(new CustomEvent('mirage:audio-play', { detail: exceptSrc }));
  const mediaEls = document.querySelectorAll<HTMLMediaElement>('video, audio');
  mediaEls.forEach((el) => {
    if (el === except) return;
    // Never pause active VoIP call audio/video or synced round-video elements
    if (el.dataset.callMedia === 'true' || el.dataset.roundActive === 'true') return;
    // Leave muted looping GIFs/stickers alone unless they have audio
    if (el.tagName === 'VIDEO' && (el as HTMLVideoElement).muted) return;
    try {
      if (!el.paused) {
        el.pause();
      }
    } catch {
      // ignore
    }
  });
}

/**
 * Local daemon-proxied album artwork resolver for profile tracks that lack
 * an embedded Telegram document thumbnail (respects TG_PROXY_URL & CSP).
 */
export async function lookupFallbackAlbumArt(
  artist: string,
  title: string
): Promise<string | null> {
  const cleanArtist = (artist || '').trim();
  const cleanTitle = (title || '').trim();
  if (!cleanTitle && !cleanArtist) return null;
  const params = new URLSearchParams();
  if (cleanArtist) params.set('artist', cleanArtist);
  if (cleanTitle) params.set('title', cleanTitle);
  return acquireMediaUrl(`/api/music/album-art?${params.toString()}`, {
    negativeOn404: true,
  });
}
