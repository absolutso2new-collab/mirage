/**
 * Tokenless persistent media & avatar cache across restarts.
 * Keys every resource by stable canonical cacheKey (without ephemeral IPC tokens)
 * across:
 *   1) Synchronously accessible in-memory ObjectURL Map (0 ms on re-mount / switch)
 *   2) Tauri custom "mirage-cache" local-disk protocol (zero-copy, bypassing loopback HTTP)
 *   3) Coalesced fetch with X-Mirage-Token header to tg-daemon (which checks data/cache/ in 0 ms)
 */

const CACHE_STORAGE_NAME = 'mirage-media-v1';
const NEGATIVE_TTL_MS = 60 * 1000;
const MAX_OBJECT_URLS = 240;
const MAX_DIRECT_URLS = 1200;
const MAX_BYTES_ENTRIES = 6;
const MAX_RAW_BYTES_TOTAL = 1536 * 1024;
const MAX_CONCURRENT_MEDIA_URL_LOADS = 24;
const MAX_CONCURRENT_PROTOCOL_PROBES = 24;
let activeMediaUrlLoads = 0;
const mediaUrlLoadWaiters: Array<() => void> = [];
let activeProtocolProbes = 0;
const protocolProbeWaiters: Array<() => void> = [];
let rawBytesTotal = 0;
let legacyCachePurged = false;

async function withProtocolProbeSlot<T>(task: () => Promise<T>, signal?: AbortSignal): Promise<T> {
  if (signal?.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
  if (activeProtocolProbes >= MAX_CONCURRENT_PROTOCOL_PROBES) {
    await new Promise<void>((resolve, reject) => {
      let onAbort: (() => void) | null = null;
      const wake = () => {
        if (signal && onAbort) {
          signal.removeEventListener('abort', onAbort);
        }
        resolve();
      };
      onAbort = () => {
        const idx = protocolProbeWaiters.indexOf(wake);
        if (idx >= 0) {
          protocolProbeWaiters.splice(idx, 1);
        }
        reject(new DOMException('Aborted', 'AbortError'));
      };
      if (signal) {
        signal.addEventListener('abort', onAbort, { once: true });
      }
      protocolProbeWaiters.push(wake);
    });
  }
  if (signal?.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
  activeProtocolProbes++;
  try {
    return await task();
  } finally {
    activeProtocolProbes = Math.max(0, activeProtocolProbes - 1);
    const next = protocolProbeWaiters.shift();
    if (next) next();
  }
}

async function withMediaUrlSlot<T>(task: () => Promise<T>, signal?: AbortSignal): Promise<T> {
  if (signal?.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
  if (activeMediaUrlLoads >= MAX_CONCURRENT_MEDIA_URL_LOADS) {
    await new Promise<void>((resolve, reject) => {
      let onAbort: (() => void) | null = null;
      const wake = () => {
        if (signal && onAbort) {
          signal.removeEventListener('abort', onAbort);
        }
        resolve();
      };
      onAbort = () => {
        const idx = mediaUrlLoadWaiters.indexOf(wake);
        if (idx >= 0) {
          mediaUrlLoadWaiters.splice(idx, 1);
        }
        reject(new DOMException('Aborted', 'AbortError'));
      };
      if (signal) {
        signal.addEventListener('abort', onAbort, { once: true });
      }
      mediaUrlLoadWaiters.push(wake);
    });
  }
  if (signal?.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
  activeMediaUrlLoads++;
  try {
    return await task();
  } finally {
    activeMediaUrlLoads = Math.max(0, activeMediaUrlLoads - 1);
    const next = mediaUrlLoadWaiters.shift();
    if (next) next();
  }
}

let authBaseUrl = '';
let authToken = '';

interface InflightEntry<T> {
  promise: Promise<T>;
  controller: AbortController;
  subscribers: number;
}

function attachInflightSubscriber<T>(
  entry: InflightEntry<T>,
  signal?: AbortSignal
): () => void {
  if (!signal) return () => {};
  let released = false;
  const onAbort = () => {
    if (released) return;
    released = true;
    entry.subscribers = Math.max(0, entry.subscribers - 1);
    if (entry.subscribers === 0) {
      entry.controller.abort();
    }
  };
  if (signal.aborted) {
    onAbort();
    return () => {};
  }
  signal.addEventListener('abort', onAbort, { once: true });
  return () => {
    if (released) return;
    released = true;
    signal.removeEventListener('abort', onAbort);
  };
}

const directUrlCache = new Map<string, string>();
const objectUrlCache = new Map<string, string>();
const rawBytesCache = new Map<string, { bytes: Uint8Array; mime: string }>();
const failedUntilCache = new Map<string, number>();
const inflightUrlMap = new Map<string, InflightEntry<string | null>>();
const inflightBytesMap = new Map<string, InflightEntry<{ bytes: Uint8Array; mime: string } | null>>();

function purgeLegacyCacheStorageOnce(): void {
  if (legacyCachePurged) return;
  legacyCachePurged = true;
  if (typeof window !== 'undefined' && 'caches' in window) {
    window.caches.delete(CACHE_STORAGE_NAME).catch(() => {});
  }
}

export function setMediaAuth(baseUrl: string, token: string): void {
  authBaseUrl = baseUrl.replace(/\/+$/, '');
  authToken = token;
}

export function getMediaAuth(): { baseUrl: string; token: string } {
  return { baseUrl: authBaseUrl, token: authToken };
}

function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

/**
 * Strips host & query (?token=..., ?_r=...) so cache keys stay identical across daemon restarts.
 */
export function extractApiPath(inputUrl: string): string {
  if (!inputUrl) return '';
  if (inputUrl.startsWith('blob:') || inputUrl.startsWith('data:')) return inputUrl;
  try {
    if (inputUrl.startsWith('http://') || inputUrl.startsWith('https://')) {
      const parsed = new URL(inputUrl);
      return parsed.pathname;
    }
  } catch {
    // ignore malformed URL and strip manually
  }
  const qIdx = inputUrl.indexOf('?');
  return qIdx >= 0 ? inputUrl.slice(0, qIdx) : inputUrl;
}

function extractQueryParam(inputUrl: string, key: string): string | null {
  const qIdx = inputUrl.indexOf('?');
  if (qIdx < 0) return null;
  try {
    return new URLSearchParams(inputUrl.slice(qIdx + 1)).get(key);
  } catch {
    return null;
  }
}

export function toCacheKey(inputUrl: string): string {
  const path = extractApiPath(inputUrl);
  const avPhoto = path.match(/^\/api\/avatars\/(-?\d+)\/(-?\d+)$/);
  if (avPhoto) {
    const size = extractQueryParam(inputUrl, 'size') === 'big' ? 'big' : 'small';
    return `avatar:${avPhoto[1]}:${avPhoto[2]}:${size}`;
  }
  const peerPhoto = path.match(/^\/api\/chats\/(-?\d+)\/photos\/(-?\d+)$/);
  if (peerPhoto) {
    const size = extractQueryParam(inputUrl, 'size') === 'small' ? 'small' : 'big';
    return `peer-photo:${peerPhoto[1]}:${peerPhoto[2]}:${size}`;
  }
  const accAvatar = path.match(/^\/api\/accounts\/([^/]+)\/avatar$/);
  if (accAvatar) {
    const size = extractQueryParam(inputUrl, 'size') === 'big' ? 'big' : 'small';
    return `account-avatar:${accAvatar[1]}:${size}`;
  }
  if (path === '/api/profile/avatar') {
    const size = extractQueryParam(inputUrl, 'size') === 'big' ? 'big' : 'small';
    return `profile-avatar:${size}`;
  }
  const avMatch = path.match(/^\/api\/(?:avatars|chats)\/(-?\d+)(?:\/avatar)?$/);
  if (avMatch) {
    const size = extractQueryParam(inputUrl, 'size') === 'big' ? 'big' : 'small';
    return `avatar:${avMatch[1]}:${size}`;
  }
  const lottie = path.match(/^\/api\/lottie\/(-?\d+)$/);
  if (lottie) return `lottie:${lottie[1]}`;
  if (path === '/api/music/album-art') {
    const artist = (extractQueryParam(inputUrl, 'artist') || '').trim().toLowerCase();
    const title = (extractQueryParam(inputUrl, 'title') || '').trim().toLowerCase();
    return `album-art:${artist}:${title}`;
  }
  const msgThumb = path.match(/^\/api\/chats\/(-?\d+)\/messages\/(\d+)\/thumb$/);
  if (msgThumb) return `msg-thumb:${msgThumb[1]}:${msgThumb[2]}`;
  const msgMedia = path.match(/^\/api\/chats\/(-?\d+)\/messages\/(\d+)\/media$/);
  if (msgMedia) return `msg-media:${msgMedia[1]}:${msgMedia[2]}`;
  const docThumb = path.match(/^\/api\/documents\/(-?\d+)\/thumb$/);
  if (docThumb) return `doc-thumb:${docThumb[1]}`;
  const docFull = path.match(/^\/api\/documents\/(-?\d+)$/);
  if (docFull) return `doc:${docFull[1]}`;
  const storyThumb = path.match(/^\/api\/stories\/(\d+)\/thumb$/);
  if (storyThumb) return `story-thumb:${storyThumb[1]}`;
  const storyMedia = path.match(/^\/api\/stories\/(\d+)\/media$/);
  if (storyMedia) return `story-media:${storyMedia[1]}`;
  const mediaId = path.match(/^\/api\/media\/(\d+)$/);
  if (mediaId) return `media:${mediaId[1]}`;
  return `path:${path}`;
}

function inferTauriCachePaths(path: string, rawUrl: string): string[] {
  const avPhoto = path.match(/^\/api\/avatars\/(-?\d+)\/(-?\d+)$/);
  if (avPhoto) {
    const size = extractQueryParam(rawUrl, 'size') === 'big' ? 'big' : 'small';
    return [`avatar/${avPhoto[1]}/${avPhoto[2]}?size=${size}`];
  }
  const peerPhoto = path.match(/^\/api\/chats\/(-?\d+)\/photos\/(-?\d+)$/);
  if (peerPhoto) {
    const sizeTag = extractQueryParam(rawUrl, 'size') === 'small' ? 'sm' : 'hd';
    return [`avatars/p_${peerPhoto[1]}_${peerPhoto[2]}_${sizeTag}.jpg`];
  }
  const avMatch = path.match(/^\/api\/(?:avatars|chats)\/(-?\d+)(?:\/avatar)?$/);
  if (avMatch) {
    // STRICT: NEVER serve legacy 160x160 small avatar when ?size=big HD avatar is requested!
    if (extractQueryParam(rawUrl, 'size') === 'big') return [];
    return [`avatars/${avMatch[1]}.jpg`];
  }
  const lottie = path.match(/^\/api\/lottie\/(-?\d+)$/);
  if (lottie) return [`lottie/${lottie[1]}.json`];
  const msgThumb = path.match(/^\/api\/chats\/(-?\d+)\/messages\/(\d+)\/thumb$/);
  if (msgThumb) return [`thumbs/${msgThumb[1]}_${msgThumb[2]}.jpg`];
  const msgMedia = path.match(/^\/api\/chats\/(-?\d+)\/messages\/(\d+)\/media$/);
  if (msgMedia) {
    return [
      `photos/${msgMedia[1]}_${msgMedia[2]}.jpg`,
      `photos/${msgMedia[1]}_${msgMedia[2]}.png`,
      `photos/${msgMedia[1]}_${msgMedia[2]}.webp`,
    ];
  }
  const docFull = path.match(/^\/api\/documents\/(-?\d+)$/);
  if (docFull) return [`doc/${docFull[1]}`];
  const docThumb = path.match(/^\/api\/documents\/(-?\d+)\/thumb$/);
  if (docThumb) return [`doc_thumb/${docThumb[1]}`];
  const storyThumb = path.match(/^\/api\/stories\/(\d+)\/thumb$/);
  if (storyThumb) return [`stories/story_${storyThumb[1]}_thumb.jpg`];
  const storyMedia = path.match(/^\/api\/stories\/(\d+)\/media$/);
  if (storyMedia) return [`stories/story_${storyMedia[1]}_full.jpg`];
  return [];
}

function setDirectUrl(key: string, url: string): void {
  if (directUrlCache.has(key)) {
    directUrlCache.delete(key);
  }
  directUrlCache.set(key, url);
  while (directUrlCache.size > MAX_DIRECT_URLS) {
    const oldest = directUrlCache.keys().next().value;
    if (oldest === undefined) break;
    directUrlCache.delete(oldest);
  }
}

function scheduleRevokeObjectUrl(url: string): void {
  if (!url.startsWith('blob:')) return;
  if (typeof window !== 'undefined') {
    window.setTimeout(() => URL.revokeObjectURL(url), 500);
  } else {
    URL.revokeObjectURL(url);
  }
}

function setObjectUrl(key: string, url: string): void {
  const prevUrl = objectUrlCache.get(key);
  if (prevUrl && prevUrl !== url) {
    objectUrlCache.delete(key);
    scheduleRevokeObjectUrl(prevUrl);
  } else if (objectUrlCache.has(key)) {
    objectUrlCache.delete(key);
  }
  objectUrlCache.set(key, url);
  if (objectUrlCache.size > MAX_OBJECT_URLS) {
    const oldest = objectUrlCache.keys().next().value;
    if (oldest !== undefined) {
      const oldUrl = objectUrlCache.get(oldest);
      objectUrlCache.delete(oldest);
      if (oldUrl) {
        scheduleRevokeObjectUrl(oldUrl);
      }
    }
  }
}

function setRawBytes(key: string, val: { bytes: Uint8Array; mime: string }): void {
  const prev = rawBytesCache.get(key);
  if (prev) {
    rawBytesTotal = Math.max(0, rawBytesTotal - prev.bytes.byteLength);
    rawBytesCache.delete(key);
  }
  rawBytesCache.set(key, val);
  rawBytesTotal += val.bytes.byteLength;
  while (rawBytesCache.size > MAX_BYTES_ENTRIES || rawBytesTotal > MAX_RAW_BYTES_TOTAL) {
    const oldest = rawBytesCache.keys().next().value;
    if (oldest === undefined) break;
    const evicted = rawBytesCache.get(oldest);
    rawBytesCache.delete(oldest);
    if (evicted) {
      rawBytesTotal = Math.max(0, rawBytesTotal - evicted.bytes.byteLength);
    }
  }
}

export function clearAllMediaCaches(): void {
  for (const url of objectUrlCache.values()) {
    scheduleRevokeObjectUrl(url);
  }
  objectUrlCache.clear();
  directUrlCache.clear();
  rawBytesCache.clear();
  rawBytesTotal = 0;
  failedUntilCache.clear();
}

export function trimMediaRamCaches(aggressive = false): void {
  rawBytesCache.clear();
  rawBytesTotal = 0;
  const now = Date.now();
  for (const [k, until] of failedUntilCache.entries()) {
    if (until <= now) failedUntilCache.delete(k);
  }
  const keepLimit = aggressive ? 8 : 24;
  while (objectUrlCache.size > keepLimit) {
    const oldest = objectUrlCache.keys().next().value;
    if (oldest === undefined) break;
    const oldUrl = objectUrlCache.get(oldest);
    objectUrlCache.delete(oldest);
    if (oldUrl) {
      scheduleRevokeObjectUrl(oldUrl);
    }
  }
  if (aggressive) {
    while (directUrlCache.size > 64) {
      const oldest = directUrlCache.keys().next().value;
      if (oldest === undefined) break;
      directUrlCache.delete(oldest);
    }
  }
}

async function tryResolveTauriDirectUrl(
  apiPath: string,
  rawUrl: string,
  signal?: AbortSignal
): Promise<string | null> {
  if (!isTauriRuntime() || signal?.aborted) return null;
  const rels = inferTauriCachePaths(apiPath, rawUrl);
  if (rels.length === 0) return null;
  return withProtocolProbeSlot(async () => {
    for (const rel of rels) {
      if (signal?.aborted) return null;
      const candidate = `http://mirage-cache.localhost/${rel}`;
      try {
        const res = await fetch(candidate, { method: 'HEAD', signal });
        if (res.ok) {
          return candidate;
        }
      } catch {
        if (signal?.aborted) return null;
        // protocol fallback silently falls through to authenticated HTTP IPC
      }
    }
    return null;
  }, signal);
}

async function tryFetchTauriProtocol(
  apiPath: string,
  rawUrl: string,
  signal?: AbortSignal
): Promise<{ bytes: Uint8Array; mime: string } | null> {
  if (!isTauriRuntime() || signal?.aborted) return null;
  const rels = inferTauriCachePaths(apiPath, rawUrl);
  for (const rel of rels) {
    if (signal?.aborted) return null;
    try {
      const res = await fetch(`http://mirage-cache.localhost/${rel}`, { signal });
      if (res.ok) {
        const bytes = new Uint8Array(await res.arrayBuffer());
        if (bytes.byteLength > 0) {
          const mime = res.headers.get('Content-Type') || 'application/octet-stream';
          return { bytes, mime };
        }
      }
    } catch {
      if (signal?.aborted) return null;
      // protocol fallback silently falls through to authenticated HTTP IPC
    }
  }
  return null;
}

function extractApiPathWithSafeQuery(inputUrl: string, apiPath: string): string {
  const qIdx = inputUrl.indexOf('?');
  if (qIdx < 0) return apiPath;
  try {
    const params = new URLSearchParams(inputUrl.slice(qIdx + 1));
    params.delete('token');
    params.delete('_r');
    const qs = params.toString();
    return qs ? `${apiPath}?${qs}` : apiPath;
  } catch {
    return apiPath;
  }
}

async function fetchAuthenticatedBytes(
  rawUrl: string,
  signal?: AbortSignal,
  skipTauriProtocol = false
): Promise<{ bytes: Uint8Array; mime: string; status: number } | null> {
  const apiPath = extractApiPath(rawUrl);
  if (!apiPath) return null;

  if (!skipTauriProtocol) {
    const tauriHit = await tryFetchTauriProtocol(apiPath, rawUrl, signal);
    if (tauriHit) {
      return { ...tauriHit, status: 200 };
    }
  }

  const apiPathWithQuery = extractApiPathWithSafeQuery(rawUrl, apiPath);
  const isAbsUrl = rawUrl.startsWith('http://') || rawUrl.startsWith('https://');
  const targetUrl = isAbsUrl
    ? rawUrl
    : authBaseUrl
      ? `${authBaseUrl}${apiPathWithQuery.startsWith('/') ? '' : '/'}${apiPathWithQuery}`
      : rawUrl;

  if (!targetUrl) return null;

  const headers = new Headers();
  if (authToken && authBaseUrl) {
    try {
      if (new URL(targetUrl).origin === new URL(authBaseUrl).origin) {
        headers.set('X-Mirage-Token', authToken);
      }
    } catch {
      // ignore invalid URL
    }
  }

  const fetchAc = new AbortController();
  const fetchTimer = window.setTimeout(() => fetchAc.abort(), 25_000);
  const onOuterAbort = () => fetchAc.abort();
  if (signal) {
    if (signal.aborted) {
      window.clearTimeout(fetchTimer);
      return null;
    }
    signal.addEventListener('abort', onOuterAbort, { once: true });
  }
  let res: Response;
  try {
    res = await fetch(targetUrl, { headers, signal: fetchAc.signal });
  } finally {
    window.clearTimeout(fetchTimer);
    if (signal) signal.removeEventListener('abort', onOuterAbort);
  }
  if (!res.ok) {
    return { bytes: new Uint8Array(0), mime: '', status: res.status };
  }
  const bytes = new Uint8Array(await res.arrayBuffer());
  if (bytes.byteLength === 0) {
    return { bytes, mime: '', status: 404 };
  }
  const mime = res.headers.get('Content-Type') || 'application/octet-stream';
  return { bytes, mime, status: 200 };
}

export function getCachedMediaUrlSync(src?: string | null): string | null {
  if (!src) return null;
  if (src.startsWith('blob:') || src.startsWith('data:')) return src;
  const key = toCacheKey(src);
  return directUrlCache.get(key) ?? objectUrlCache.get(key) ?? null;
}

export function getCachedMediaBytesSync(src?: string | null): { bytes: Uint8Array; mime: string } | null {
  if (!src) return null;
  return rawBytesCache.get(toCacheKey(src)) ?? null;
}

export function isMediaNegativeCached(src?: string | null): boolean {
  if (!src) return false;
  const until = failedUntilCache.get(toCacheKey(src));
  return until !== undefined && until > Date.now();
}

const negativeCacheClearListeners = new Set<() => void>();

export function subscribeMediaNegativeCacheClear(cb: () => void): () => void {
  negativeCacheClearListeners.add(cb);
  return () => {
    negativeCacheClearListeners.delete(cb);
  };
}

export function clearMediaNegativeCache(src?: string | null): void {
  if (!src) {
    failedUntilCache.clear();
    for (const cb of negativeCacheClearListeners) {
      try {
        cb();
      } catch {
        // ignore listener errors
      }
    }
    return;
  }
  failedUntilCache.delete(toCacheKey(src));
}

export async function acquireMediaBytes(
  src: string,
  options: { force?: boolean; signal?: AbortSignal; negativeOn404?: boolean } = {}
): Promise<{ bytes: Uint8Array; mime: string } | null> {
  if (!src || options.signal?.aborted) return null;
  if (src.startsWith('blob:') || src.startsWith('data:')) {
    const res = await fetch(src, { signal: options.signal });
    if (!res.ok) return null;
    const bytes = new Uint8Array(await res.arrayBuffer());
    return { bytes, mime: res.headers.get('Content-Type') || 'application/octet-stream' };
  }

  const cacheKey = toCacheKey(src);
  if (!options.force) {
    const mem = rawBytesCache.get(cacheKey);
    if (mem) {
      setRawBytes(cacheKey, mem);
      return mem;
    }
    const failUntil = failedUntilCache.get(cacheKey);
    if (failUntil && failUntil > Date.now()) {
      return null;
    }
  } else {
    failedUntilCache.delete(cacheKey);
  }

  const inflight = inflightBytesMap.get(cacheKey);
  if (inflight && !options.force) {
    inflight.subscribers++;
    const detach = attachInflightSubscriber(inflight, options.signal);
    try {
      const res = await inflight.promise;
      return options.signal?.aborted ? null : res;
    } finally {
      detach();
    }
  }

  const controller = new AbortController();
  const entry: InflightEntry<{ bytes: Uint8Array; mime: string } | null> = {
    promise: Promise.resolve(null),
    controller,
    subscribers: 1,
  };
  const detach = attachInflightSubscriber(entry, options.signal);

  const task = (async (): Promise<{ bytes: Uint8Array; mime: string } | null> => {
    try {
      purgeLegacyCacheStorageOnce();
      const fetched = await fetchAuthenticatedBytes(src, controller.signal);
      if (!fetched || fetched.status !== 200 || fetched.bytes.byteLength === 0) {
        if (options.negativeOn404 && fetched?.status === 404) {
          if (failedUntilCache.size >= 400) {
            const first = failedUntilCache.keys().next().value;
            if (first !== undefined) failedUntilCache.delete(first);
          }
          failedUntilCache.set(cacheKey, Date.now() + NEGATIVE_TTL_MS);
        }
        return null;
      }

      const payload = { bytes: fetched.bytes, mime: fetched.mime };
      setRawBytes(cacheKey, payload);
      failedUntilCache.delete(cacheKey);
      return payload;
    } catch {
      return null;
    } finally {
      if (inflightBytesMap.get(cacheKey) === entry) {
        inflightBytesMap.delete(cacheKey);
      }
    }
  })();

  entry.promise = task;
  inflightBytesMap.set(cacheKey, entry);
  try {
    const res = await task;
    return options.signal?.aborted ? null : res;
  } finally {
    detach();
  }
}

export async function acquireMediaUrl(
  src: string,
  options: { force?: boolean; negativeOn404?: boolean; signal?: AbortSignal } = {}
): Promise<string | null> {
  if (!src) return null;
  if (options.signal?.aborted) return null;
  if (src.startsWith('blob:') || src.startsWith('data:')) return src;

  purgeLegacyCacheStorageOnce();
  const cacheKey = toCacheKey(src);
  if (!options.force) {
    const direct = directUrlCache.get(cacheKey);
    if (direct) {
      setDirectUrl(cacheKey, direct);
      return direct;
    }
    const memUrl = objectUrlCache.get(cacheKey);
    if (memUrl) {
      setObjectUrl(cacheKey, memUrl);
      return memUrl;
    }
    const failUntil = failedUntilCache.get(cacheKey);
    if (failUntil && failUntil > Date.now()) {
      return null;
    }
  } else {
    failedUntilCache.delete(cacheKey);
    directUrlCache.delete(cacheKey);
  }

  const inflight = inflightUrlMap.get(cacheKey);
  if (inflight && !options.force) {
    inflight.subscribers++;
    const detach = attachInflightSubscriber(inflight, options.signal);
    try {
      const res = await inflight.promise;
      return options.signal?.aborted ? null : res;
    } finally {
      detach();
    }
  }

  const controller = new AbortController();
  const entry: InflightEntry<string | null> = {
    promise: Promise.resolve(null),
    controller,
    subscribers: 1,
  };
  const detach = attachInflightSubscriber(entry, options.signal);

  const task = (async (): Promise<string | null> => {
    try {
      const apiPath = extractApiPath(src);
      const tauriDirect = !options.force ? await tryResolveTauriDirectUrl(apiPath, src, controller.signal) : null;
      if (tauriDirect) {
        failedUntilCache.delete(cacheKey);
        setDirectUrl(cacheKey, tauriDirect);
        return tauriDirect;
      }

      const memBytes = !options.force ? rawBytesCache.get(cacheKey) : undefined;
      let payload = memBytes;
      if (!payload) {
        const skipProtocol = !options.force && isTauriRuntime();
        const fetched = await withMediaUrlSlot(
          () => fetchAuthenticatedBytes(src, controller.signal, skipProtocol),
          controller.signal
        );
        if (!fetched || fetched.status !== 200 || fetched.bytes.byteLength === 0) {
          if (options.negativeOn404 && fetched?.status === 404) {
            if (failedUntilCache.size >= 400) {
              const first = failedUntilCache.keys().next().value;
              if (first !== undefined) failedUntilCache.delete(first);
            }
            failedUntilCache.set(cacheKey, Date.now() + NEGATIVE_TTL_MS);
          }
          return null;
        }
        payload = { bytes: fetched.bytes, mime: fetched.mime };
        failedUntilCache.delete(cacheKey);
      }

      const existing = objectUrlCache.get(cacheKey);
      if (existing && !options.force) return existing;
      const body = payload.bytes.buffer.slice(
        payload.bytes.byteOffset,
        payload.bytes.byteOffset + payload.bytes.byteLength
      ) as ArrayBuffer;
      const url = URL.createObjectURL(new Blob([body], { type: payload.mime || 'image/jpeg' }));
      setObjectUrl(cacheKey, url);
      return url;
    } catch {
      return null;
    } finally {
      if (inflightUrlMap.get(cacheKey) === entry) {
        inflightUrlMap.delete(cacheKey);
      }
    }
  })();

  entry.promise = task;
  inflightUrlMap.set(cacheKey, entry);
  try {
    const res = await task;
    return options.signal?.aborted ? null : res;
  } finally {
    detach();
  }
}
