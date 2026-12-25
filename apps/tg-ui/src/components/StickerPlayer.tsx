import React, { useCallback, useEffect, useRef, useState } from 'react';
import { ungzip } from 'pako';
import lottie, { AnimationItem } from 'lottie-web';
import { acquireMediaBytes, acquireMediaUrl, toCacheKey } from '../api/mediaCache';
import { isWindowActive, subscribeWindowActivity } from '../utils/windowActivity';
import { isFastScrolling, subscribeScrollSettle } from '../utils/scrollActivity';
import { AppleEmoji } from './AppleEmoji';

export interface StickerPlayerProps {
  src?: string | null;
  fallbackSrc?: string | null;
  format?: string | null; // 'webp' | 'tgs' | 'webm' | 'auto'
  emoji?: string;
  fallbackEmoji?: string;
  size?: number;
  className?: string;
  lazy?: boolean;
  playMode?: 'once' | 'loop';
  hoverPlay?: boolean;
  externalHovered?: boolean;
  hideLoadingPlaceholder?: boolean;
  onClick?: () => void;
  onComplete?: () => void;
}

type CachedAsset =
  | { kind: 'lottie'; animationData: unknown }
  | { kind: 'blob'; mime: string; bytes: Uint8Array };

const MAX_CACHE_ENTRIES = 32;
const MAX_STATIC_FRAMES = 400;
const MAX_ACTIVE_LOTTIE = 16;
const ASSET_CACHE = new Map<string, CachedAsset>();
const STATIC_FRAME_CACHE = new Map<string, string>();
const STATIC_FRAME_INFLIGHT = new Map<string, Promise<string | null>>();
const ACTIVE_LOTTIE_POOL = new Map<symbol, () => void>();

function registerActiveLottie(token: symbol, evictCb: () => void): void {
  if (ACTIVE_LOTTIE_POOL.has(token)) {
    ACTIVE_LOTTIE_POOL.delete(token);
  }
  ACTIVE_LOTTIE_POOL.set(token, evictCb);
  while (ACTIVE_LOTTIE_POOL.size > MAX_ACTIVE_LOTTIE) {
    const oldest = ACTIVE_LOTTIE_POOL.keys().next().value;
    if (oldest === undefined || oldest === token) break;
    const fn = ACTIVE_LOTTIE_POOL.get(oldest);
    ACTIVE_LOTTIE_POOL.delete(oldest);
    try {
      fn?.();
    } catch {
      // ignore
    }
  }
}

function unregisterActiveLottie(token: symbol): void {
  ACTIVE_LOTTIE_POOL.delete(token);
}

function scheduleRevokeStaticUrl(url: string | undefined): void {
  if (!url || !url.startsWith('blob:')) return;
  if (typeof window !== 'undefined') {
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  } else {
    URL.revokeObjectURL(url);
  }
}

function staticFrameCacheSet(key: string, url: string): void {
  if (STATIC_FRAME_CACHE.has(key)) {
    const old = STATIC_FRAME_CACHE.get(key);
    STATIC_FRAME_CACHE.delete(key);
    if (old && old !== url) scheduleRevokeStaticUrl(old);
  }
  STATIC_FRAME_CACHE.set(key, url);
  while (STATIC_FRAME_CACHE.size > MAX_STATIC_FRAMES) {
    const oldest = STATIC_FRAME_CACHE.keys().next().value;
    if (oldest === undefined) break;
    const oldUrl = STATIC_FRAME_CACHE.get(oldest);
    STATIC_FRAME_CACHE.delete(oldest);
    scheduleRevokeStaticUrl(oldUrl);
  }
}

export function trimStickerAssetCache(aggressive = false): void {
  const keep = aggressive ? 0 : 4;
  while (ASSET_CACHE.size > keep) {
    const oldest = ASSET_CACHE.keys().next().value;
    if (oldest === undefined) break;
    ASSET_CACHE.delete(oldest);
  }
  const keepFrames = aggressive ? 0 : 20;
  while (STATIC_FRAME_CACHE.size > keepFrames) {
    const oldest = STATIC_FRAME_CACHE.keys().next().value;
    if (oldest === undefined) break;
    const oldUrl = STATIC_FRAME_CACHE.get(oldest);
    STATIC_FRAME_CACHE.delete(oldest);
    scheduleRevokeStaticUrl(oldUrl);
  }
}

// Shared singleton IntersectionObserver so grids of 80+ stickers/gifts don't allocate 80 observers
const OBSERVER_CALLBACKS = new WeakMap<Element, () => void>();
let SHARED_OBSERVER: IntersectionObserver | null = null;

function getSharedObserver(): IntersectionObserver | null {
  if (typeof IntersectionObserver === 'undefined') return null;
  if (!SHARED_OBSERVER) {
    SHARED_OBSERVER = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            const cb = OBSERVER_CALLBACKS.get(entry.target);
            if (cb) {
              OBSERVER_CALLBACKS.delete(entry.target);
              SHARED_OBSERVER?.unobserve(entry.target);
              cb();
            }
          }
        }
      },
      { rootMargin: '160px' }
    );
  }
  return SHARED_OBSERVER;
}

function observeVisibilityOnce(el: Element, cb: () => void): () => void {
  const io = getSharedObserver();
  if (!io) {
    cb();
    return () => {};
  }
  OBSERVER_CALLBACKS.set(el, cb);
  io.observe(el);
  return () => {
    OBSERVER_CALLBACKS.delete(el);
    io.unobserve(el);
  };
}

// Shared singleton IntersectionObserver for pausing offscreen looping Lottie animations
const PLAYBACK_CALLBACKS = new WeakMap<Element, (visible: boolean) => void>();
let SHARED_PLAYBACK_OBSERVER: IntersectionObserver | null = null;

function observePlaybackVisibility(el: Element, cb: (visible: boolean) => void): () => void {
  if (typeof IntersectionObserver === 'undefined') {
    cb(true);
    return () => {};
  }
  if (!SHARED_PLAYBACK_OBSERVER) {
    SHARED_PLAYBACK_OBSERVER = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const fn = PLAYBACK_CALLBACKS.get(entry.target);
          if (fn) fn(entry.isIntersecting);
        }
      },
      { rootMargin: '80px' }
    );
  }
  PLAYBACK_CALLBACKS.set(el, cb);
  SHARED_PLAYBACK_OBSERVER.observe(el);
  return () => {
    PLAYBACK_CALLBACKS.delete(el);
    SHARED_PLAYBACK_OBSERVER?.unobserve(el);
  };
}

function cacheSet(key: string, value: CachedAsset) {
  if (ASSET_CACHE.has(key)) ASSET_CACHE.delete(key);
  ASSET_CACHE.set(key, value);
  if (ASSET_CACHE.size > MAX_CACHE_ENTRIES) {
    const oldest = ASSET_CACHE.keys().next().value;
    if (oldest !== undefined) ASSET_CACHE.delete(oldest);
  }
}

async function decompressGzipText(bytes: Uint8Array): Promise<string> {
  if (typeof DecompressionStream !== 'undefined') {
    try {
      const ds = new DecompressionStream('gzip');
      const copy = new Uint8Array(bytes.byteLength);
      copy.set(bytes);
      const stream = new Blob([copy]).stream().pipeThrough(ds);
      return await new Response(stream).text();
    } catch {
      // fallback to pako below
    }
  }
  return new TextDecoder().decode(ungzip(bytes));
}

async function sniffAssetFromBytesAsync(
  bytes: Uint8Array,
  formatHint: string,
  headerMime: string
): Promise<CachedAsset> {
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
    try {
      const jsonStr = await decompressGzipText(bytes);
      return { kind: 'lottie', animationData: JSON.parse(jsonStr) };
    } catch {
      // fall through
    }
  }
  return sniffAssetFromBytes(bytes, formatHint, headerMime);
}

const MAX_CONCURRENT_SNAPSHOTS = 4;

function cloneLottieData(data: unknown): unknown {
  if (!data || typeof data !== 'object') return data;
  try {
    if (typeof structuredClone === 'function') {
      return structuredClone(data);
    }
  } catch {
    // fallback below
  }
  try {
    return JSON.parse(JSON.stringify(data));
  } catch {
    return data;
  }
}
let activeSnapshots = 0;
const snapshotWaiters: Array<() => void> = [];

async function withSnapshotSlot<T>(task: () => Promise<T>): Promise<T> {
  if (isFastScrolling()) {
    await new Promise<void>((resolve) => {
      const unsub = subscribeScrollSettle(() => {
        unsub();
        resolve();
      });
    });
  }
  if (activeSnapshots >= MAX_CONCURRENT_SNAPSHOTS) {
    await new Promise<void>((resolve) => snapshotWaiters.push(resolve));
  }
  activeSnapshots++;
  try {
    return await task();
  } finally {
    activeSnapshots = Math.max(0, activeSnapshots - 1);
    const next = snapshotWaiters.shift();
    if (next) next();
  }
}

function renderLottieSnapshotUrl(cacheKey: string, animationData: unknown, size: number): Promise<string | null> {
  const frameKey = cacheKey.startsWith('svg0:') ? cacheKey : `svg0:${cacheKey}`;
  const cached = STATIC_FRAME_CACHE.get(frameKey);
  if (cached) return Promise.resolve(cached);
  const inflight = STATIC_FRAME_INFLIGHT.get(frameKey);
  if (inflight) return inflight;

  const task = withSnapshotSlot(async () => {
    if (typeof document === 'undefined') return null;
    await new Promise<void>((resolve) => window.setTimeout(resolve, 0));
    const px = Math.max(48, Math.min(128, Math.round(size * 1.5)));
    const canvas = document.createElement('canvas');
    canvas.width = px;
    canvas.height = px;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    let anim: AnimationItem | null = null;
    try {
      const options = {
        renderer: 'canvas',
        loop: false,
        autoplay: false,
        animationData: cloneLottieData(animationData),
        rendererSettings: {
          context: ctx,
          dpr: 1,
          clearCanvas: true,
          preserveAspectRatio: 'xMidYMid meet',
          progressiveLoad: false,
        },
      } as unknown as Parameters<typeof lottie.loadAnimation<'canvas'>>[0];
      anim = lottie.loadAnimation<'canvas'>(options);
      anim.setSubframe(false);
      await new Promise<void>((resolve) => {
        let settled = false;
        let timerId = 0;
        const done = () => {
          if (settled) return;
          settled = true;
          if (timerId) window.clearTimeout(timerId);
          resolve();
        };
        anim?.addEventListener('DOMLoaded', done);
        timerId = window.setTimeout(done, 120);
      });
      const totalFrames = Math.max(1, Math.floor(anim.totalFrames || 1));
      const candidateFrames = [
        0,
        Math.round(totalFrames * 0.25),
        Math.round(totalFrames * 0.5),
        Math.round(totalFrames * 0.1),
      ];
      let hasPixels = false;
      for (const frame of candidateFrames) {
        ctx.clearRect(0, 0, px, px);
        anim.goToAndStop(Math.min(frame, totalFrames - 1), true);
        const data = ctx.getImageData(0, 0, px, px).data;
        for (let i = 3; i < data.length; i += 16) {
          if (data[i] !== 0) {
            hasPixels = true;
            break;
          }
        }
        if (hasPixels) break;
      }
      if (!hasPixels) {
        return null;
      }
      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((b) => resolve(b), 'image/webp', 0.88)
      );
      if (blob && blob.size > 0) {
        const blobUrl = URL.createObjectURL(blob);
        staticFrameCacheSet(frameKey, blobUrl);
        return blobUrl;
      }
      return null;
    } catch {
      return null;
    } finally {
      anim?.destroy();
      canvas.width = 0;
      canvas.height = 0;
    }
  }).finally(() => {
    STATIC_FRAME_INFLIGHT.delete(frameKey);
  });

  STATIC_FRAME_INFLIGHT.set(frameKey, task);
  return task;
}

function sniffAssetFromBytes(bytes: Uint8Array, formatHint: string, headerMime: string): CachedAsset {
  // 1. Gzipped .tgs Lottie JSON (0x1f 0x8b)
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
    try {
      const jsonStr = new TextDecoder().decode(ungzip(bytes));
      return { kind: 'lottie', animationData: JSON.parse(jsonStr) };
    } catch {
      // fall through
    }
  }

  // 2. Plain Lottie JSON
  if (bytes.length >= 2 && (bytes[0] === 0x7b || bytes[0] === 0x5b)) {
    try {
      const jsonStr = new TextDecoder().decode(bytes);
      const parsed = JSON.parse(jsonStr);
      if (parsed && typeof parsed === 'object') {
        return { kind: 'lottie', animationData: parsed };
      }
    } catch {
      // fall through
    }
  }

  // 3. EBML .webm video sticker
  if (
    bytes.length >= 4 &&
    bytes[0] === 0x1a &&
    bytes[1] === 0x45 &&
    bytes[2] === 0xdf &&
    bytes[3] === 0xa3
  ) {
    return { kind: 'blob', mime: 'video/webm', bytes };
  }

  // 4. MP4 (....ftyp)
  if (
    bytes.length >= 8 &&
    bytes[4] === 0x66 &&
    bytes[5] === 0x74 &&
    bytes[6] === 0x79 &&
    bytes[7] === 0x70
  ) {
    return { kind: 'blob', mime: 'video/mp4', bytes };
  }

  // 5. RIFF....WEBP
  if (
    bytes.length >= 12 &&
    bytes[0] === 0x52 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x46 &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  ) {
    return { kind: 'blob', mime: 'image/webp', bytes };
  }

  // 6. PNG
  if (
    bytes.length >= 8 &&
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47
  ) {
    return { kind: 'blob', mime: 'image/png', bytes };
  }

  // 7. JPEG
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return { kind: 'blob', mime: 'image/jpeg', bytes };
  }

  // 8. GIF
  if (bytes.length >= 4 && bytes[0] === 0x47 && bytes[1] === 0x49 && bytes[2] === 0x46) {
    return { kind: 'blob', mime: 'image/gif', bytes };
  }

  // 9. Hint fallback
  if (headerMime.includes('webm') || formatHint === 'webm') {
    return { kind: 'blob', mime: 'video/webm', bytes };
  }
  return { kind: 'blob', mime: headerMime && headerMime !== 'application/octet-stream' ? headerMime : 'image/webp', bytes };
}

const MAX_CONCURRENT_LOADS = 14;
let activeStickerLoads = 0;
const stickerLoadWaiters: Array<() => void> = [];

async function withStickerLoadSlot<T>(signal: AbortSignal, task: () => Promise<T>): Promise<T> {
  if (signal.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
  if (activeStickerLoads >= MAX_CONCURRENT_LOADS) {
    await new Promise<void>((resolve, reject) => {
      const onAbort = () => {
        const idx = stickerLoadWaiters.indexOf(wakeup);
        if (idx >= 0) stickerLoadWaiters.splice(idx, 1);
        reject(new DOMException('Aborted', 'AbortError'));
      };
      const wakeup = () => {
        signal.removeEventListener('abort', onAbort);
        resolve();
      };
      signal.addEventListener('abort', onAbort, { once: true });
      stickerLoadWaiters.push(wakeup);
    });
  }
  activeStickerLoads++;
  try {
    return await task();
  } finally {
    activeStickerLoads = Math.max(0, activeStickerLoads - 1);
    const next = stickerLoadWaiters.shift();
    if (next) next();
  }
}

async function fetchWithRetry(url: string, signal: AbortSignal): Promise<CachedAsset> {
  return withStickerLoadSlot(signal, async () => {
    const payload = await acquireMediaBytes(url, { signal });
    if (!payload || payload.bytes.byteLength === 0) {
      throw new Error('Asset unavailable');
    }
    return sniffAssetFromBytesAsync(payload.bytes, 'auto', payload.mime.toLowerCase());
  });
}

const StickerPlayerInner: React.FC<StickerPlayerProps> = ({
  src,
  fallbackSrc,
  format = 'auto',
  emoji = '✨',
  fallbackEmoji,
  size = 148,
  className = '',
  lazy = false,
  playMode = 'loop',
  hoverPlay = false,
  externalHovered = false,
  hideLoadingPlaceholder = false,
  onClick,
  onComplete,
}) => {
  const resolvedFallbackEmoji = fallbackEmoji !== undefined ? fallbackEmoji : emoji;
  const hostRef = useRef<HTMLDivElement | null>(null);
  const lottieContainerRef = useRef<HTMLDivElement | null>(null);
  const animRef = useRef<AnimationItem | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const onCompleteRef = useRef<(() => void) | undefined>(onComplete);
  onCompleteRef.current = onComplete;
  const [inView, setInView] = useState(!lazy);

  useEffect(() => {
    if (!lazy || inView) return;
    const el = hostRef.current;
    if (!el) {
      setInView(true);
      return;
    }
    return observeVisibilityOnce(el, () => setInView(true));
  }, [lazy, inView]);

  const [status, setStatus] = useState<'loading' | 'lottie' | 'video' | 'image' | 'failed'>(
    src || fallbackSrc ? 'loading' : 'failed'
  );
  const [lottieData, setLottieData] = useState<unknown | null>(null);
  const [blobUrl, setBlobUrl] = useState<string | null>(null);
  const [staticFrameUrl, setStaticFrameUrl] = useState<string | null>(null);
  const staticFrameUrlRef = useRef<string | null>(null);
  staticFrameUrlRef.current = staticFrameUrl;
  const blobUrlRef = useRef<string | null>(null);
  blobUrlRef.current = blobUrl;
  const isMountedRef = useRef(true);
  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
    };
  }, []);
  const [isHovered, setIsHovered] = useState(false);
  const effectiveHovered = Boolean(externalHovered || isHovered);
  const effectiveHoveredRef = useRef(effectiveHovered);
  effectiveHoveredRef.current = effectiveHovered;
  const loadedLottieRef = useRef<unknown | null>(null);
  const playedOnceRef = useRef<boolean>(false);

  const degradeToStaticImage = useCallback(() => {
    if (!isMountedRef.current) return;
    if (staticFrameUrlRef.current) {
      setStatus('image');
      return;
    }
    const primary = src || fallbackSrc || null;
    if (primary) {
      const primaryKey = toCacheKey(primary);
      const fbKey = fallbackSrc ? toCacheKey(fallbackSrc) : null;
      const staticHit =
        STATIC_FRAME_CACHE.get(`svg0:${primaryKey}`) ||
        (fbKey ? STATIC_FRAME_CACHE.get(`svg0:${fbKey}`) : undefined);
      if (staticHit) {
        setStaticFrameUrl(staticHit);
        setStatus('image');
        return;
      }
      if (loadedLottieRef.current) {
        void renderLottieSnapshotUrl(`svg0:${primaryKey}`, loadedLottieRef.current, size).then(
          (snapUrl) => {
            if (!isMountedRef.current || effectiveHoveredRef.current) return;
            if (snapUrl) {
              setStaticFrameUrl(snapUrl);
              setStatus('image');
            } else if (fallbackSrc) {
              void acquireMediaUrl(fallbackSrc, { negativeOn404: true }).then((fbUrl) => {
                if (!isMountedRef.current || effectiveHoveredRef.current) return;
                if (fbUrl) {
                  setStaticFrameUrl(fbUrl);
                  setStatus('image');
                } else {
                  setStatus('failed');
                }
              });
            } else {
              setStatus('failed');
            }
          }
        );
        return;
      }
    }
    if (blobUrlRef.current) {
      setStatus('image');
      return;
    }
    if (fallbackSrc) {
      void acquireMediaUrl(fallbackSrc, { negativeOn404: true }).then((fbUrl) => {
        if (!isMountedRef.current || effectiveHoveredRef.current) return;
        if (fbUrl) {
          setStaticFrameUrl(fbUrl);
          setStatus('image');
        } else {
          setStatus('failed');
        }
      });
      return;
    }
    setStatus('failed');
  }, [src, fallbackSrc, size]);

  const degradeToStaticImageRef = useRef(degradeToStaticImage);
  degradeToStaticImageRef.current = degradeToStaticImage;

  useEffect(() => {
    if (!inView) return;
    const primary = src || fallbackSrc || null;
    if (!primary) {
      setStatus('failed');
      setBlobUrl(null);
      setLottieData(null);
      setStaticFrameUrl(null);
      return;
    }

    const primaryKey = toCacheKey(primary);
    const fbKey = fallbackSrc ? toCacheKey(fallbackSrc) : null;

    if (hoverPlay && !effectiveHoveredRef.current && !loadedLottieRef.current) {
      const staticHit =
        STATIC_FRAME_CACHE.get(`svg0:${primaryKey}`) ||
        (fbKey ? STATIC_FRAME_CACHE.get(`svg0:${fbKey}`) : undefined);
      if (staticHit) {
        setLottieData(null);
        setBlobUrl(null);
        setStaticFrameUrl(staticHit);
        setStatus('image');
        return;
      }
    }

    let cancelled = false;
    let activeBlobUrl: string | null = null;
    let settleTimer: number | null = null;
    const ac = new AbortController();

    const applyAsset = (asset: CachedAsset, usedKey: string) => {
      if (cancelled) return;
      if (asset.kind === 'lottie') {
        loadedLottieRef.current = asset.animationData;
        if (hoverPlay && !effectiveHoveredRef.current) {
          void renderLottieSnapshotUrl(`svg0:${usedKey}`, asset.animationData, size).then((snapUrl) => {
            if (cancelled) return;
            if (snapUrl && !effectiveHoveredRef.current) {
              setBlobUrl(null);
              setLottieData(null);
              setStaticFrameUrl(snapUrl);
              setStatus('image');
            } else {
              setBlobUrl(null);
              setLottieData(asset.animationData);
              setStatus('lottie');
            }
          });
          return;
        }
        setBlobUrl(null);
        setLottieData(asset.animationData);
        setStatus('lottie');
      } else {
        loadedLottieRef.current = null;
        setStaticFrameUrl(null);
        const blobPart = asset.bytes.buffer.slice(
          asset.bytes.byteOffset,
          asset.bytes.byteOffset + asset.bytes.byteLength
        ) as ArrayBuffer;
        const url = URL.createObjectURL(new Blob([blobPart], { type: asset.mime }));
        activeBlobUrl = url;
        setLottieData(null);
        setBlobUrl(url);
        setStatus(asset.mime.startsWith('video/') ? 'video' : 'image');
      }
    };

    // Fast path for hoverPlay with a lightweight /thumb URL: render static thumbnail immediately
    // with 0 Lottie CPU/RAM until user actually hovers (falls back to full .tgs if thumb 404s)
    if (hoverPlay && !effectiveHoveredRef.current && fallbackSrc && fallbackSrc !== src) {
      setStatus('loading');
      void acquireMediaUrl(fallbackSrc, { negativeOn404: true, signal: ac.signal }).then((thumbUrl) => {
        if (cancelled) return;
        if (thumbUrl && !effectiveHoveredRef.current) {
          setLottieData(null);
          setBlobUrl(null);
          setStaticFrameUrl(thumbUrl);
          setStatus('image');
          return;
        }
        // Thumb unavailable OR user hovered while thumb was loading -> load full asset immediately
        const cachedFull = ASSET_CACHE.get(primaryKey);
        if (cachedFull) {
          cacheSet(primaryKey, cachedFull);
          applyAsset(cachedFull, primaryKey);
          return;
        }
        void fetchWithRetry(primary, ac.signal)
          .then((decoded) => {
            if (cancelled) return;
            cacheSet(primaryKey, decoded);
            applyAsset(decoded, primaryKey);
          })
          .catch(() => {
            if (!cancelled) {
              if (thumbUrl) {
                setStaticFrameUrl(thumbUrl);
                setStatus('image');
              } else {
                setStatus('failed');
              }
            }
          });
      });
      return () => {
        cancelled = true;
        ac.abort();
        setStaticFrameUrl(null);
        if (activeBlobUrl) {
          URL.revokeObjectURL(activeBlobUrl);
          activeBlobUrl = null;
        }
      };
    }

    const cached = ASSET_CACHE.get(primaryKey) || (fbKey ? ASSET_CACHE.get(fbKey) : undefined);
    if (cached) {
      const hitKey = ASSET_CACHE.has(primaryKey) ? primaryKey : fbKey || primaryKey;
      cacheSet(hitKey, cached);
      applyAsset(cached, hitKey);
    } else {
      setStatus('loading');
      const startFetch = async () => {
        try {
          const asset = await fetchWithRetry(primary, ac.signal);
          cacheSet(primaryKey, asset);
          applyAsset(asset, primaryKey);
        } catch {
          if (cancelled) return;
          if (fallbackSrc && fallbackSrc !== primary && fbKey) {
            try {
              const fbAsset = await fetchWithRetry(fallbackSrc, ac.signal);
              cacheSet(fbKey, fbAsset);
              applyAsset(fbAsset, fbKey);
              return;
            } catch {
              // fall through
            }
          }
          if (!cancelled) setStatus('failed');
        }
      };
      if (hoverPlay) {
        settleTimer = window.setTimeout(() => {
          settleTimer = null;
          if (!cancelled) {
            void startFetch();
          }
        }, 55);
      } else {
        void startFetch();
      }
    }

    return () => {
      cancelled = true;
      if (settleTimer !== null) {
        window.clearTimeout(settleTimer);
        settleTimer = null;
      }
      ac.abort();
      loadedLottieRef.current = null;
      playedOnceRef.current = false;
      setLottieData(null);
      setStaticFrameUrl(null);
      if (activeBlobUrl) {
        URL.revokeObjectURL(activeBlobUrl);
      }
    };
  }, [src, fallbackSrc, format, inView, hoverPlay, size]);

  // Promote static snapshot to interactive canvas lottie once on hover without destroying instance
  useEffect(() => {
    if (!hoverPlay || !effectiveHovered || status !== 'image') return;
    if (loadedLottieRef.current) {
      setLottieData(loadedLottieRef.current);
      setStatus('lottie');
      return;
    }
    const primary = src || fallbackSrc || null;
    if (!primary) return;
    const primaryKey = toCacheKey(primary);
    const fbKey = fallbackSrc ? toCacheKey(fallbackSrc) : null;
    const cached = ASSET_CACHE.get(primaryKey) || (fbKey ? ASSET_CACHE.get(fbKey) : undefined);
    if (cached && cached.kind === 'lottie') {
      loadedLottieRef.current = cached.animationData;
      setLottieData(cached.animationData);
      setStatus('lottie');
    } else {
      const ac = new AbortController();
      void fetchWithRetry(primary, ac.signal)
        .then((asset) => {
          if (ac.signal.aborted) return;
          cacheSet(primaryKey, asset);
          if (asset.kind === 'lottie') {
            loadedLottieRef.current = asset.animationData;
            setLottieData(asset.animationData);
            setStatus('lottie');
          } else if (asset.mime.startsWith('video/')) {
            const blobPart = asset.bytes.buffer.slice(
              asset.bytes.byteOffset,
              asset.bytes.byteOffset + asset.bytes.byteLength
            ) as ArrayBuffer;
            const url = URL.createObjectURL(new Blob([blobPart], { type: asset.mime }));
            setLottieData(null);
            setBlobUrl((prev) => {
              if (prev && prev.startsWith('blob:') && prev !== url) {
                window.setTimeout(() => URL.revokeObjectURL(prev), 500);
              }
              return url;
            });
            setStatus('video');
          }
        })
        .catch(() => {});
      return () => {
        ac.abort();
      };
    }
  }, [hoverPlay, effectiveHovered, status, src, fallbackSrc]);

  useEffect(() => {
    if (status !== 'lottie' || !lottieData || !lottieContainerRef.current) return;
    const container = lottieContainerRef.current;
    const isOnce = playMode === 'once';
    let isVisibleInViewport = true;
    let mediaFocusPaused = false;
    let handleDomLoaded: (() => void) | null = null;
    let handleAnimComplete: (() => void) | null = null;

    const poolToken = Symbol('lottie');

    const teardownAnim = () => {
      unregisterActiveLottie(poolToken);
      const cur = animRef.current;
      if (cur) {
        if (handleDomLoaded) cur.removeEventListener('DOMLoaded', handleDomLoaded);
        if (handleAnimComplete) cur.removeEventListener('complete', handleAnimComplete);
        try {
          cur.destroy();
        } catch {
          // ignore
        }
        animRef.current = null;
      }
      handleDomLoaded = null;
      handleAnimComplete = null;
      const canvases = container.querySelectorAll('canvas');
      canvases.forEach((c) => {
        c.width = 0;
        c.height = 0;
      });
      container.innerHTML = '';
    };

    const mountAnim = () => {
      if (animRef.current) return;
      registerActiveLottie(poolToken, () => {
        teardownAnim();
        degradeToStaticImageRef.current();
      });
      const shouldAutoplay = isOnce
        ? !playedOnceRef.current && isWindowActive() && !mediaFocusPaused
        : hoverPlay
          ? effectiveHoveredRef.current && isWindowActive() && !mediaFocusPaused
          : isWindowActive() && !mediaFocusPaused && isVisibleInViewport;

      const clonedData = cloneLottieData(lottieData);
      const anim = lottie.loadAnimation<'canvas'>({
        container,
        renderer: 'canvas',
        loop: !isOnce,
        autoplay: shouldAutoplay,
        animationData: clonedData,
        rendererSettings: {
          preserveAspectRatio: 'xMidYMid meet',
          progressiveLoad: false,
          clearCanvas: true,
        },
      });
      // Clamp Lottie interpolation to native animation framerate instead of 240Hz subframes
      anim.setSubframe(false);

      handleDomLoaded = () => {
        if (hoverPlay) {
          if (effectiveHoveredRef.current && isWindowActive() && !mediaFocusPaused) {
            anim.goToAndPlay(0, true);
          } else {
            const total = Math.max(1, Math.floor(anim.totalFrames || 1));
            const previewFrame = total > 4 ? Math.min(Math.round(total * 0.25), total - 1) : 0;
            anim.goToAndStop(previewFrame, true);
          }
        } else if (isOnce && (playedOnceRef.current || !isWindowActive() || mediaFocusPaused)) {
          anim.goToAndStop(0, true);
        }
      };
      handleAnimComplete = () => {
        if (isOnce) {
          playedOnceRef.current = true;
          anim.pause();
          onCompleteRef.current?.();
        }
      };
      if (hoverPlay || isOnce) {
        anim.addEventListener('DOMLoaded', handleDomLoaded);
      }
      if (isOnce) {
        anim.addEventListener('complete', handleAnimComplete);
      }
      animRef.current = anim;
    };

    let mountTimer: number | null = null;
    const syncPlaybackState = () => {
      if (!isVisibleInViewport) {
        if (mountTimer !== null) {
          window.clearTimeout(mountTimer);
          mountTimer = null;
        }
        teardownAnim();
        return;
      }
      if (!animRef.current) {
        if (mountTimer === null) {
          mountTimer = window.setTimeout(() => {
            mountTimer = null;
            if (isVisibleInViewport && !animRef.current) {
              mountAnim();
              syncPlaybackState();
            }
          }, 100);
        }
        return;
      }
      const anim = animRef.current;
      if (!anim) return;
      const winActive = isWindowActive();
      if (hoverPlay) {
        if (!winActive || mediaFocusPaused || !effectiveHoveredRef.current) {
          anim.pause();
        } else {
          anim.play();
        }
        return;
      }
      if (isOnce) {
        if (!winActive || mediaFocusPaused) {
          anim.pause();
        }
        return;
      }
      if (!winActive || mediaFocusPaused) {
        anim.pause();
      } else {
        anim.play();
      }
    };

    mountAnim();
    const unsubActivity = subscribeWindowActivity(() => syncPlaybackState());
    const onMediaFocus = (ev: Event) => {
      const detail = (ev as CustomEvent<{ active?: boolean }>).detail;
      mediaFocusPaused = Boolean(detail?.active);
      syncPlaybackState();
    };
    window.addEventListener('mirage:media-focus', onMediaFocus);

    // Destroy offscreen Lottie instances and zero canvas buffers to minimize WebView2 RAM
    const stopPlaybackObserver = observePlaybackVisibility(container, (visible) => {
      isVisibleInViewport = visible;
      syncPlaybackState();
    });

    return () => {
      if (mountTimer !== null) {
        window.clearTimeout(mountTimer);
        mountTimer = null;
      }
      stopPlaybackObserver();
      unsubActivity();
      window.removeEventListener('mirage:media-focus', onMediaFocus);
      teardownAnim();
    };
  }, [status, lottieData, playMode, hoverPlay]);

  useEffect(() => {
    if (!hoverPlay) return;
    if (status === 'lottie') {
      const anim = animRef.current;
      if (effectiveHovered && isWindowActive()) {
        anim?.goToAndPlay(0, true);
        return;
      }
      anim?.goToAndStop(0, true);
      const t = window.setTimeout(() => {
        if (!effectiveHoveredRef.current) {
          degradeToStaticImageRef.current();
        }
      }, 350);
      return () => window.clearTimeout(t);
    }
    if (status === 'video') {
      const vid = videoRef.current;
      if (effectiveHovered && isWindowActive()) {
        if (vid) {
          vid.loop = true;
          void vid.play().catch(() => {});
        }
        return;
      }
      if (vid) {
        try {
          vid.pause();
        } catch {
          // ignore
        }
      }
      const t = window.setTimeout(() => {
        if (!effectiveHoveredRef.current) {
          degradeToStaticImageRef.current();
        }
      }, 350);
      return () => window.clearTimeout(t);
    }
  }, [effectiveHovered, hoverPlay, status]);

  useEffect(() => {
    const url = blobUrl;
    return () => {
      if (url && url.startsWith('blob:')) {
        window.setTimeout(() => URL.revokeObjectURL(url), 500);
      }
    };
  }, [blobUrl]);

  useEffect(() => {
    if (status !== 'video' || !blobUrl) return;
    const vid = videoRef.current;
    if (!vid) return;
    const isOnce = playMode === 'once';
    let isVisible = true;
    let mediaFocusPaused = false;
    const syncVideo = () => {
      const winActive = isWindowActive();
      if (hoverPlay || isOnce) {
        if ((!winActive || mediaFocusPaused) && !vid.paused) {
          vid.pause();
        }
        return;
      }
      if (!winActive || mediaFocusPaused || !isVisible) {
        if (!vid.paused) vid.pause();
      } else if (vid.paused) {
        void vid.play().catch(() => {});
      }
    };
    const unsubActivity = subscribeWindowActivity(() => syncVideo());
    const onMediaFocus = (ev: Event) => {
      const detail = (ev as CustomEvent<{ active?: boolean }>).detail;
      mediaFocusPaused = Boolean(detail?.active);
      syncVideo();
    };
    window.addEventListener('mirage:media-focus', onMediaFocus);
    let stopObs: (() => void) | null = null;
    if (!hoverPlay && !isOnce) {
      stopObs = observePlaybackVisibility(vid, (visible) => {
        isVisible = visible;
        syncVideo();
      });
    }
    return () => {
      stopObs?.();
      unsubActivity();
      window.removeEventListener('mirage:media-focus', onMediaFocus);
      if (!vid.paused) vid.pause();
      vid.removeAttribute('src');
      vid.load();
    };
  }, [status, blobUrl, playMode, hoverPlay]);

  const handleHoverReplay = useCallback(() => {
    if (!hoverPlay) return;
    setIsHovered(true);
    if (animRef.current) {
      animRef.current.goToAndPlay(0, true);
    } else if (videoRef.current) {
      try {
        videoRef.current.currentTime = 0;
        void videoRef.current.play();
      } catch {
        // ignore
      }
    }
  }, [hoverPlay]);

  const handleHoverLeave = useCallback(() => {
    if (!hoverPlay) return;
    setIsHovered(false);
    if (videoRef.current && !videoRef.current.paused) {
      try {
        videoRef.current.pause();
      } catch {
        // ignore
      }
    }
  }, [hoverPlay]);

  const handleInteract = useCallback(() => {
    if (playMode === 'once') {
      if (animRef.current) {
        animRef.current.goToAndPlay(0, true);
      } else if (videoRef.current) {
        try {
          videoRef.current.currentTime = 0;
          void videoRef.current.play();
        } catch {
          // ignore
        }
      }
    }
    onClick?.();
  }, [playMode, onClick]);

  if (!inView || status === 'loading') {
    if (hideLoadingPlaceholder) {
      return <div key="loading-empty" ref={hostRef} style={{ width: size, height: size, pointerEvents: 'none' }} aria-hidden="true" />;
    }
    return (
      <div
        key="loading-shimmer"
        ref={hostRef}
        className={`ios-sticker-shimmer ${className}`}
        style={{ width: size, height: size }}
        onClick={handleInteract}
        aria-label="Загрузка стикера"
      />
    );
  }

  if (status === 'failed') {
    if (hideLoadingPlaceholder) {
      return null;
    }
    return (
      <div
        key="failed"
        className={`sticker-fallback ${className}`}
        style={{ width: size, height: size, fontSize: Math.round(size * 0.5) }}
        onClick={handleInteract}
      >
        <AppleEmoji emoji={resolvedFallbackEmoji || '✨'} size={Math.round(size * 0.54)} />
      </div>
    );
  }

  if (status === 'lottie') {
    return (
      <div
        key="lottie"
        ref={lottieContainerRef}
        className={`sticker-lottie-wrap ${className}`}
        style={{ width: size, height: size }}
        onMouseEnter={handleHoverReplay}
        onMouseLeave={handleHoverLeave}
        onClick={handleInteract}
      />
    );
  }

  if (status === 'video' && blobUrl) {
    return (
      <video
        key="video"
        ref={videoRef}
        src={blobUrl}
        autoPlay={!hoverPlay}
        loop={!hoverPlay && playMode !== 'once'}
        preload={hoverPlay ? 'metadata' : 'auto'}
        muted
        playsInline
        className={`sticker-video-wrap ${className}`}
        style={{ width: size, height: size }}
        onMouseEnter={handleHoverReplay}
        onMouseLeave={handleHoverLeave}
        onError={() => setStatus('failed')}
        onClick={handleInteract}
      />
    );
  }

  const displayImgUrl = staticFrameUrl || blobUrl;
  if (status === 'image' && displayImgUrl) {
    return (
      <img
        key="image"
        src={displayImgUrl}
        alt={resolvedFallbackEmoji || 'Sticker'}
        decoding="async"
        className={`sticker-img-wrap ${className}`}
        style={{ width: size, height: size }}
        onMouseEnter={hoverPlay ? handleHoverReplay : undefined}
        onMouseLeave={hoverPlay ? handleHoverLeave : undefined}
        onError={() => setStatus('failed')}
        onClick={handleInteract}
      />
    );
  }

  if (hideLoadingPlaceholder) {
    return null;
  }

  return (
    <div
      key="fallback"
      className={`sticker-fallback ${className}`}
      style={{ width: size, height: size, fontSize: Math.round(size * 0.5) }}
      onClick={handleInteract}
    >
      <span>{resolvedFallbackEmoji || '✨'}</span>
    </div>
  );
};

export const StickerPlayer = React.memo(StickerPlayerInner);
