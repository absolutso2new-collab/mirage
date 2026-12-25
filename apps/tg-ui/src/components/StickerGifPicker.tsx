import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { GifItem, StickerCatalogResponse, StickerItem } from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { CustomScrollbar } from './CustomScrollbar';
import { CachedImg } from './CachedImg';
import { StickerPlayer } from './StickerPlayer';
import { AppleEmoji } from './AppleEmoji';
import { IconClock, IconClose, IconSearch, IconSmile, IconSparkles } from './Icons';
import { useHorizontalDragScroll } from '../utils/useHorizontalDragScroll';
import { markScrollActivity } from '../utils/scrollActivity';

interface StickerGifPickerProps {
  isOpen: boolean;
  docked?: boolean;
  onClose: () => void;
  onSelectEmoji: (emojiText: string) => void;
  onSelectSticker: (sticker: StickerItem) => void;
  onSelectGif: (gif: GifItem) => void;
  client: MirageApiClient | null;
  telegramConnected?: boolean;
  localPremiumEnabled: boolean;
  isSelfPremium?: boolean;
  onRequirePremium?: (featureLabel?: string) => void;
  powerSaving: boolean;
}

const RECENT_EMOJIS_KEY = 'mirage_recent_emojis_v1';
const CATALOG_SWR_KEY = 'mirage_sticker_catalog_swr_v2';

const LEGACY_STUB_TITLES = new Set([
  'Mirage Liquid Glass',
  'Liquid Premium Emojis',
  'Liquid Waves',
  'Glass Sphere',
  'Neon Pulse',
  'Cyber Rain',
]);

function sanitizeCatalog(raw: StickerCatalogResponse | null): StickerCatalogResponse | null {
  if (!raw) return null;
  const stickers = (raw.stickers || []).filter(
    (s) => !LEGACY_STUB_TITLES.has(s.pack_title) && s.document_id > 10_000
  );
  const custom_emojis = (raw.custom_emojis || []).filter(
    (s) => !LEGACY_STUB_TITLES.has(s.pack_title) && s.document_id > 10_000
  );
  const gifs = (raw.gifs || []).filter(
    (g) => !LEGACY_STUB_TITLES.has(g.title) && g.document_id > 10_000
  );
  return {
    stickers,
    custom_emojis,
    gifs,
    effective_premium: Boolean(raw.effective_premium),
  };
}

function writeCachedCatalog(_cat: StickerCatalogResponse): void {
  // Full catalog (all 160+ sticker packs & 120+ custom emoji packs) lives in tg-daemon SQLite
  // and loads in <50ms. Clear legacy truncated localStorage SWR cache so it never shadows full data.
  try {
    localStorage.removeItem(CATALOG_SWR_KEY);
  } catch {
    // ignore
  }
}

const DEFAULT_RECENT_EMOJIS = [
  '❤️', '🔥', '👍', '😂', '🥰', '😭', '🙏', '✨',
  '😎', '🤔', '👀', '💯', '🎉', '🤝', '🫡', '💀',
  '😍', '😘', '😁', '😉', '🥺',
];

const QUICK_FILTER_EMOTIONS = ['❤️', '👍', '👎', '🎉', '😀'];

const EMOJI_CATEGORIES: { id: string; icon: string; title: string; items: string[] }[] = [
  {
    id: 'smileys',
    icon: '😀',
    title: 'Смайлы и люди',
    items: [
      '😀', '😃', '😄', '😁', '😆', '😅', '🤣', '😂',
      '🙂', '😉', '😊', '😇', '🥰', '😍', '🤩', '😘',
      '😋', '😛', '😜', '🤪', '😝', '🤑', '🤗', '🤭',
      '🤫', '🤔', '🤐', '🤨', '😐', '😑', '😶', '😏',
      '😒', '🙄', '😬', '😮‍💨', '😌', '😔', '😪', '😴',
      '😷', '🤒', '🤕', '🤢', '🥵', '🥶', '🥴', '😵',
      '🤯', '🤠', '🥳', '🥸', '😎', '🤓', '🧐', '🥺',
      '🥹', '😭', '😤', '😡', '🤬', '😈', '💀', '🤡',
    ],
  },
  {
    id: 'gestures',
    icon: '👋',
    title: 'Жесты и эмоции',
    items: [
      '👍', '👎', '👏', '🙌', '🫶', '🤝', '🙏', '✌️',
      '🤞', '🫰', '🤟', '🤘', '👌', '🤌', '🤏', '👈',
      '👉', '👆', '👇', '☝️', '👋', '🤚', '🖐️', '💪',
      '🫡', '🤦', '🤷', '👀', '🧠', '💬', '💯', '💢',
    ],
  },
  {
    id: 'hearts',
    icon: '❤️',
    title: 'Сердца и эффекты',
    items: [
      '❤️', '🩷', '🧡', '💛', '💚', '🩵', '💙', '💜',
      '🖤', '🩶', '🤍', '🤎', '💔', '❤️‍🔥', '❣️', '💕',
      '💞', '💓', '💗', '💖', '💘', '💝', '💋', '✨',
      '🔥', '⚡', '💫', '🌟', '💥', '🎉', '🎊', '💎',
    ],
  },
  {
    id: 'nature',
    icon: '🐱',
    title: 'Животные и природа',
    items: [
      '🐱', '🐶', '🐭', '🐹', '🐰', '🦊', '🐻', '🐼',
      '🐻‍❄️', '🐨', '🐯', '🦁', '🐸', '🐵', '🐥', '🦉',
      '🦋', '🐝', '🦄', '🐢', '🌸', '🌹', '🥀', '🌺',
      '🌻', '🌿', '🍀', '🌙', '☀️', '🌊', '❄️', '🌈',
    ],
  },
  {
    id: 'food',
    icon: '🍕',
    title: 'Еда и напитки',
    items: [
      '🍏', '🍎', '🍊', '🍋', '🍉', '🍇', '🍓', '🍒',
      '🍑', '🥭', '🍍', '🥥', '🥝', '🍅', '🥑', '🥐',
      '🍕', '🍔', '🍟', '🌮', '🍣', '🍜', '🍩', '🍪',
      '🍰', '🍫', '🍿', '☕', '🍵', '🧋', '🍺', '🍸',
    ],
  },
  {
    id: 'objects',
    icon: '🚀',
    title: 'Объекты и символы',
    items: [
      '🚀', '🛸', '🎧', '🎵', '🎶', '🎸', '🎮', '🕹️',
      '📱', '💻', '⌚', '📷', '🎥', '🎬', '📌', '📍',
      '🔒', '🔑', '🛡️', '⚙️', '🏆', '🥇', '🎯', '✅',
      '❌', '⚠️', '❔', '❗️', '🔮', '🪙', '💳', '🎁',
    ],
  },
];

function readRecentEmojis(): string[] {
  try {
    const raw = localStorage.getItem(RECENT_EMOJIS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.length > 0) {
        return parsed.slice(0, 28);
      }
    }
  } catch {
    // ignore
  }
  return DEFAULT_RECENT_EMOJIS;
}

// Bidirectional viewport virtualization: unmounts offscreen cells to keep V8 heap & GPU textures flat!
const PICKER_CELL_CALLBACKS = new WeakMap<Element, (visible: boolean) => void>();
let PICKER_CELL_IO: IntersectionObserver | null = null;

const PickerScrollRootContext = React.createContext<Element | null>(null);
const PICKER_IO_BY_ROOT = new WeakMap<Element, IntersectionObserver>();

function observePickerCellVisibility(
  el: Element,
  root: Element | null,
  cb: (visible: boolean) => void
): () => void {
  if (typeof IntersectionObserver === 'undefined') {
    cb(true);
    return () => {};
  }
  let io: IntersectionObserver | null = null;
  if (root) {
    io = PICKER_IO_BY_ROOT.get(root) ?? null;
    if (!io) {
      io = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            const fn = PICKER_CELL_CALLBACKS.get(entry.target);
            if (fn) fn(entry.isIntersecting);
          }
        },
        { root, rootMargin: '160px 0px' }
      );
      PICKER_IO_BY_ROOT.set(root, io);
    }
  } else {
    if (!PICKER_CELL_IO) {
      PICKER_CELL_IO = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            const fn = PICKER_CELL_CALLBACKS.get(entry.target);
            if (fn) fn(entry.isIntersecting);
          }
        },
        { rootMargin: '120px 0px' }
      );
    }
    io = PICKER_CELL_IO;
  }
  PICKER_CELL_CALLBACKS.set(el, cb);
  io.observe(el);
  return () => {
    PICKER_CELL_CALLBACKS.delete(el);
    io?.unobserve(el);
  };
}

const VirtualPackSection: React.FC<{
  sectionKey: string;
  itemCount: number;
  cols: number;
  rowHeight: number;
  header: React.ReactNode;
  gridClassName: string;
  renderItems: () => React.ReactNode;
}> = React.memo(({ sectionKey, itemCount, cols, rowHeight, header, gridClassName, renderItems }) => {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const scrollRoot = React.useContext(PickerScrollRootContext);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    let mountTimer: number | null = null;
    const stop = observePickerCellVisibility(el, scrollRoot, (isIntersecting) => {
      if (isIntersecting) {
        if (mountTimer === null) {
          mountTimer = window.setTimeout(() => {
            mountTimer = null;
            setVisible(true);
          }, 55);
        }
      } else {
        if (mountTimer !== null) {
          window.clearTimeout(mountTimer);
          mountTimer = null;
        }
        setVisible(false);
      }
    });
    return () => {
      stop();
      if (mountTimer !== null) {
        window.clearTimeout(mountTimer);
      }
    };
  }, [scrollRoot]);

  const rows = Math.max(1, Math.ceil(itemCount / cols));
  const estHeight = rows * rowHeight;

  return (
    <div ref={hostRef} data-picker-sec={sectionKey}>
      {header}
      {visible ? (
        <div className={gridClassName}>{renderItems()}</div>
      ) : (
        <div style={{ height: estHeight }} aria-hidden="true" />
      )}
    </div>
  );
});

const VirtualPickerCell: React.FC<{
  children: React.ReactNode;
  placeholderHeight: number;
  className?: string;
  onClick?: () => void;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  title?: string;
}> = ({ children, placeholderHeight, className, onClick, onMouseEnter, onMouseLeave, title }) => {
  const hostRef = useRef<HTMLButtonElement | null>(null);
  const scrollRoot = React.useContext(PickerScrollRootContext);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    let mountTimer: number | null = null;
    const stop = observePickerCellVisibility(el, scrollRoot, (isIntersecting) => {
      if (isIntersecting) {
        if (mountTimer === null) {
          mountTimer = window.setTimeout(() => {
            mountTimer = null;
            setVisible(true);
          }, 25);
        }
      } else {
        if (mountTimer !== null) {
          window.clearTimeout(mountTimer);
          mountTimer = null;
        }
        setVisible(false);
      }
    });
    return () => {
      stop();
      if (mountTimer !== null) {
        window.clearTimeout(mountTimer);
      }
    };
  }, [scrollRoot]);

  return (
    <button
      ref={hostRef}
      type="button"
      className={className}
      onClick={onClick}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      title={title}
      style={{ minHeight: placeholderHeight }}
    >
      {visible ? (
        children
      ) : (
        <span className="ios-sticker-placeholder" style={{ width: '78%', height: '78%' }} />
      )}
    </button>
  );
};

interface PickerMediaCellProps {
  item: StickerItem;
  packTitle: string;
  client: MirageApiClient | null;
  size: number;
  placeholderHeight: number;
  className: string;
  telegramConnected: boolean;
  retryTick: number;
  lockedPremium?: boolean;
  onSelect: (item: StickerItem) => void;
}

const LazyStripThumb: React.FC<{
  src: string | null;
  emoji: string;
  size: number;
  failed: boolean;
  onError: () => void;
}> = React.memo(({ src, emoji, size, failed, onError }) => {
  const hostRef = useRef<HTMLSpanElement | null>(null);
  const [inStripView, setInStripView] = useState(false);

  useEffect(() => {
    const el = hostRef.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      setInStripView(true);
      return;
    }
    const root = el.closest('.td-picker-bottom-strip');
    const io = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          setInStripView(true);
          io.disconnect();
        }
      },
      { root, rootMargin: '0px 120px' }
    );
    io.observe(el);
    return () => io.disconnect();
  }, []);

  return (
    <span ref={hostRef} style={{ width: size, height: size, display: 'inline-flex', alignItems: 'center', justifyContent: 'center' }}>
      {inStripView && src && !failed ? (
        <CachedImg
          src={src}
          alt={emoji}
          negativeOn404
          style={{ width: size, height: size, objectFit: 'contain', display: 'block' }}
          onResolveError={onError}
        />
      ) : (
        <AppleEmoji emoji={emoji} size={Math.max(18, size - 2)} />
      )}
    </span>
  );
});

const PickerMediaCell = React.memo<PickerMediaCellProps>(
  ({
    item,
    packTitle,
    client,
    size,
    placeholderHeight,
    className,
    telegramConnected,
    retryTick,
    lockedPremium = false,
    onSelect,
  }) => {
    const [hovered, setHovered] = useState(false);
    const [fullFailed, setFullFailed] = useState(false);
    const [thumbFailed, setThumbFailed] = useState(false);
    const hoverTimerRef = useRef<number | null>(null);
    const { fullSrc, thumbSrc } = resolveItemSources(client, item);

    useEffect(() => {
      setFullFailed(false);
      setThumbFailed(false);
    }, [item.document_id, retryTick]);

    useEffect(() => {
      if (telegramConnected) {
        setFullFailed(false);
        setThumbFailed(false);
      }
    }, [telegramConnected]);

    useEffect(() => {
      return () => {
        if (hoverTimerRef.current !== null) {
          window.clearTimeout(hoverTimerRef.current);
          hoverTimerRef.current = null;
        }
      };
    }, []);

    const isStaticWebp = item.format === 'webp';
    const staticSrc = isStaticWebp
      ? !fullFailed && fullSrc
        ? fullSrc
        : !thumbFailed && thumbSrc && thumbSrc !== fullSrc
          ? thumbSrc
          : null
      : !thumbFailed && thumbSrc
        ? thumbSrc
        : null;
    const useAnimated = !isStaticWebp && (hovered || !thumbSrc || thumbFailed);

    return (
      <button
        type="button"
        className={className}
        style={{ minHeight: placeholderHeight }}
        onClick={() => onSelect(item)}
        onMouseEnter={() => {
          if (isStaticWebp) return;
          if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
          hoverTimerRef.current = window.setTimeout(() => {
            hoverTimerRef.current = null;
            setHovered(true);
          }, 160);
        }}
        onMouseLeave={() => {
          if (hoverTimerRef.current !== null) {
            window.clearTimeout(hoverTimerRef.current);
            hoverTimerRef.current = null;
          }
          setHovered(false);
        }}
        title={lockedPremium ? `${item.emoji} · ${packTitle} (Telegram Premium)` : `${item.emoji} · ${packTitle}`}
      >
        {lockedPremium && (
          <span
            aria-hidden="true"
            style={{
              position: 'absolute',
              right: 2,
              bottom: 2,
              fontSize: 10,
              lineHeight: 1,
              background: 'rgba(0,0,0,0.65)',
              color: '#ffd166',
              borderRadius: 6,
              padding: '1px 3px',
              pointerEvents: 'none',
              zIndex: 2,
            }}
          >
            🔒
          </span>
        )}
        {!useAnimated && staticSrc ? (
          <CachedImg
            src={staticSrc}
            alt={item.emoji}
            negativeOn404
            retryTick={retryTick}
            placeholder={<span className="ios-sticker-placeholder" style={{ width: '78%', height: '78%' }} />}
            style={{ width: size, height: size, objectFit: 'contain', display: 'block' }}
            onResolveError={() => {
              if (isStaticWebp && staticSrc === fullSrc) {
                setFullFailed(true);
              } else {
                setThumbFailed(true);
              }
            }}
          />
        ) : !isStaticWebp && (fullSrc || thumbSrc) ? (
          <StickerPlayer
            src={fullSrc || thumbSrc}
            fallbackSrc={thumbSrc}
            format="auto"
            emoji={item.emoji}
            size={size}
            playMode="loop"
            hoverPlay
            externalHovered={hovered}
          />
        ) : (
          <AppleEmoji emoji={item.emoji} size={Math.max(20, size - 2)} />
        )}
      </button>
    );
  }
);

interface PickerGifCellProps {
  gif: GifItem;
  client: MirageApiClient | null;
  onSelect: (gif: GifItem) => void;
}

const PickerGifCell = React.memo<PickerGifCellProps>(({ gif, client, onSelect }) => {
  const [hovered, setHovered] = useState(false);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const docRef = String(gif.document_id_str || gif.document_id);
  const videoSrc =
    gif.preview_url && client
      ? client.resolveAudioUrl(gif.preview_url)
      : client && docRef
        ? client.resolveAudioUrl(client.getDocumentUrl(docRef))
        : null;
  const posterPath = client ? client.getDocumentThumbUrl(docRef) : null;
  const posterStreamUrl = client && posterPath ? client.resolveAudioUrl(posterPath) : undefined;

  useEffect(() => {
    const v = videoRef.current;
    return () => {
      if (v) {
        try {
          v.pause();
          v.removeAttribute('src');
          v.load();
        } catch {
          // ignore
        }
      }
    };
  }, [hovered, videoSrc]);

  return (
    <VirtualPickerCell
      placeholderHeight={92}
      className="ios-gif-tile"
      onClick={() => onSelect(gif)}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      title={gif.title || 'GIF'}
    >
      {hovered && videoSrc ? (
        <video
          ref={videoRef}
          src={videoSrc}
          poster={posterStreamUrl}
          autoPlay
          loop
          muted
          playsInline
          preload="metadata"
          style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
        />
      ) : posterPath ? (
        <CachedImg
          src={posterPath}
          alt={gif.title || 'GIF'}
          style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
        />
      ) : (
        <span style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>GIF</span>
      )}
      <span className="ios-gif-pill">GIF</span>
    </VirtualPickerCell>
  );
});

function resolveItemSources(client: MirageApiClient | null, item: StickerItem): {
  fullSrc: string | null;
  thumbSrc: string | null;
} {
  if (!client) return { fullSrc: null, thumbSrc: null };
  const docRef = item.document_id_str || item.document_id;
  const fullSrc = item.full_url
    ? client.resolveResourceUrl(item.full_url)
    : docRef
      ? client.getDocumentUrl(docRef)
      : null;
  const thumbSrc = item.preview_url
    ? client.resolveResourceUrl(item.preview_url)
    : docRef
      ? client.getDocumentThumbUrl(docRef)
      : null;
  return { fullSrc, thumbSrc };
}

const StickerGifPickerInner: React.FC<StickerGifPickerProps> = ({
  isOpen,
  docked = false,
  onClose,
  onSelectEmoji,
  onSelectSticker,
  onSelectGif,
  client,
  telegramConnected = false,
  isSelfPremium = false,
  onRequirePremium,
}) => {
  const [tab, setTab] = useState<'emojis' | 'stickers' | 'gifs'>('emojis');
  const [catalog, setCatalog] = useState<StickerCatalogResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState('');
  const [searchedGifs, setSearchedGifs] = useState<GifItem[] | null>(null);
  const [searchingGifs, setSearchingGifs] = useState(false);
  const [recentEmojis, setRecentEmojis] = useState<string[]>(readRecentEmojis);
  const [failedThumbKeys, setFailedThumbKeys] = useState<Record<string, boolean>>({});
  const [mediaRetryTick, setMediaRetryTick] = useState<number>(0);

  const popoverRef = useRef<HTMLDivElement | null>(null);
  const [scrollRootEl, setScrollRootEl] = useState<HTMLDivElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const emojiStripRef = useRef<HTMLDivElement | null>(null);
  const stickerStripRef = useRef<HTMLDivElement | null>(null);
  const fetchingRef = useRef(false);
  const lastRefreshAtRef = useRef(0);
  const sectionScrollRafRef = useRef<number | null>(null);
  const prevConnectedRef = useRef(telegramConnected);

  useEffect(() => {
    const wasConnected = prevConnectedRef.current;
    prevConnectedRef.current = telegramConnected;
    if ((!wasConnected && telegramConnected) || (isOpen && telegramConnected)) {
      setFailedThumbKeys({});
      if (!wasConnected && telegramConnected) {
        setMediaRetryTick((t) => t + 1);
      }
    }
  }, [telegramConnected, isOpen]);

  useEffect(() => {
    return () => {
      if (sectionScrollRafRef.current !== null) {
        window.cancelAnimationFrame(sectionScrollRafRef.current);
        sectionScrollRafRef.current = null;
      }
    };
  }, []);

  useHorizontalDragScroll(emojiStripRef, isOpen && tab === 'emojis');
  useHorizontalDragScroll(stickerStripRef, isOpen && tab === 'stickers');

  const fetchCatalog = useCallback(
    async (forceRefresh: boolean) => {
      if (!client || fetchingRef.current) return;
      fetchingRef.current = true;
      setLoading(true);
      try {
        const res = await client.getStickerCatalog(forceRefresh);
        const clean = sanitizeCatalog(res);
        if (clean) {
          setCatalog((prev) => {
            const hasData =
              clean.stickers.length > 0 ||
              clean.custom_emojis.length > 0 ||
              clean.gifs.length > 0;
            if (hasData) {
              writeCachedCatalog(clean);
              return clean;
            }
            return prev ?? clean;
          });
        }
        lastRefreshAtRef.current = Date.now();
      } catch (err) {
        console.debug('Sticker catalog load failed:', err);
      } finally {
        fetchingRef.current = false;
        setLoading(false);
      }
    },
    [client]
  );

  // Preload from daemon cache immediately on connect
  useEffect(() => {
    if (!client) return;
    void fetchCatalog(false);
  }, [client, fetchCatalog]);

  // Automatically pull real MTProto stickers/custom emojis/GIFs once when Telegram session connects
  const syncedOnConnectRef = useRef(false);
  useEffect(() => {
    if (!client || !telegramConnected) return;
    const isEmpty =
      !catalog ||
      (catalog.stickers.length === 0 &&
        catalog.custom_emojis.length === 0 &&
        catalog.gifs.length === 0);
    if (isEmpty && !syncedOnConnectRef.current) {
      syncedOnConnectRef.current = true;
      void fetchCatalog(true);
    }
  }, [client, telegramConnected, catalog, fetchCatalog]);

  // Also refresh on open if catalog was still completely empty
  useEffect(() => {
    if (!isOpen || !client) return;
    const isEmpty =
      !catalog ||
      (catalog.stickers.length === 0 &&
        catalog.custom_emojis.length === 0 &&
        catalog.gifs.length === 0);
    if (isEmpty) {
      void fetchCatalog(Boolean(telegramConnected));
    }
  }, [isOpen, client, telegramConnected, catalog, fetchCatalog]);

  // Live @gif inline search + trending GIFs fallback
  useEffect(() => {
    if (!isOpen || !client || tab !== 'gifs') {
      setSearchingGifs(false);
      return;
    }
    const q = query.trim();
    const savedGifsCount = catalog?.gifs?.length ?? 0;
    if (!q && savedGifsCount > 0) {
      setSearchedGifs(null);
      setSearchingGifs(false);
      return;
    }
    if (!q && !telegramConnected) {
      return;
    }

    const ac = new AbortController();
    setSearchingGifs(true);
    const timer = window.setTimeout(
      () => {
        client
          .searchGifs(q, 30, ac.signal)
          .then((items) => {
            if (!ac.signal.aborted) {
              setSearchedGifs(items);
              if (!q && items.length > 0) {
                setCatalog((prev) =>
                  prev && prev.gifs.length === 0 ? { ...prev, gifs: items } : prev
                );
              }
            }
          })
          .catch(() => {})
          .finally(() => {
            if (!ac.signal.aborted) setSearchingGifs(false);
          });
      },
      q ? 260 : 40
    );

    return () => {
      window.clearTimeout(timer);
      ac.abort();
    };
  }, [isOpen, client, tab, query, catalog?.gifs?.length, telegramConnected]);

  // Light-dismiss: click anywhere outside the picker (only in floating popover mode) or press Escape closes it
  useEffect(() => {
    if (!isOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (docked) return;
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (popoverRef.current?.contains(target)) return;
      if (target.closest('[data-picker-toggle="true"]')) return;
      onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('mousedown', onPointerDown, true);
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('mousedown', onPointerDown, true);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [isOpen, docked, onClose]);

  const groupedStickers = useMemo(() => {
    const list = catalog?.stickers ?? [];
    const q = query.trim().toLowerCase();
    const filtered = q
      ? list.filter((st) => st.emoji.includes(q) || st.pack_title.toLowerCase().includes(q))
      : list;
    const map = new Map<string, StickerItem[]>();
    filtered.forEach((st) => {
      const key = st.pack_title?.trim() || 'Стикеры Telegram';
      const arr = map.get(key) || [];
      arr.push(st);
      map.set(key, arr);
    });
    return Array.from(map.entries());
  }, [catalog, query]);

  const groupedCustomEmojis = useMemo(() => {
    const list = catalog?.custom_emojis ?? [];
    const q = query.trim().toLowerCase();
    const filtered = q
      ? list.filter((ce) => ce.emoji.includes(q) || ce.pack_title.toLowerCase().includes(q))
      : list;
    const map = new Map<string, StickerItem[]>();
    filtered.forEach((ce) => {
      const key = ce.pack_title?.trim() || 'Премиум эмодзи';
      const arr = map.get(key) || [];
      arr.push(ce);
      map.set(key, arr);
    });
    return Array.from(map.entries());
  }, [catalog, query]);

  const activeGifs = useMemo(() => {
    if (query.trim() && searchedGifs !== null) {
      return searchedGifs;
    }
    const saved = catalog?.gifs ?? [];
    if (saved.length > 0) return saved;
    return searchedGifs ?? [];
  }, [catalog?.gifs, query, searchedGifs]);

  const effectiveIsPremium = Boolean(isSelfPremium);

  const handleCustomEmojiClick = useCallback(
    (item: StickerItem) => {
      if (item.is_premium && !effectiveIsPremium) {
        onRequirePremium?.('Премиум-эмодзи доступны только с Telegram Premium');
        return;
      }
      onSelectEmoji(`[${item.emoji}](tg://emoji?id=${item.document_id_str || item.document_id})`);
    },
    [effectiveIsPremium, onRequirePremium, onSelectEmoji]
  );

  const handleStickerClick = useCallback(
    (item: StickerItem) => {
      if (item.is_premium && !effectiveIsPremium) {
        onRequirePremium?.('Премиум-стикеры с эффектами доступны только с Telegram Premium');
        return;
      }
      onSelectSticker(item);
    },
    [effectiveIsPremium, onRequirePremium, onSelectSticker]
  );

  if (!isOpen) return null;

  const pushRecentEmoji = (em: string) => {
    const next = [em, ...recentEmojis.filter((x) => x !== em)].slice(0, 28);
    setRecentEmojis(next);
    try {
      localStorage.setItem(RECENT_EMOJIS_KEY, JSON.stringify(next));
    } catch {
      // ignore
    }
  };

  const handleUnicodeEmojiClick = (em: string) => {
    pushRecentEmoji(em);
    onSelectEmoji(em);
  };

  const scrollToSection = (sectionId: string) => {
    const root = scrollRef.current;
    if (!root) return;
    const el = root.querySelector<HTMLElement>(`[data-picker-sec="${CSS.escape(sectionId)}"]`);
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
  };

  return (
    <div
      ref={popoverRef}
      className={`ios-picker-popover td-picker-v2 ${docked ? 'is-docked' : ''}`}
      role={docked ? 'region' : 'dialog'}
      aria-modal={docked ? undefined : true}
      aria-label="Палитра эмодзи, стикеров и GIF"
      onClick={(e) => e.stopPropagation()}
    >
      {/* 1. Official tdesktop Top Underline Tab Bar: Эмодзи | Стикеры | GIF */}
      <div className="td-picker-top-tabs">
        {(
          [
            { id: 'emojis', label: 'Эмодзи' },
            { id: 'stickers', label: 'Стикеры' },
            { id: 'gifs', label: 'GIF' },
          ] as const
        ).map((t) => (
          <button
            key={t.id}
            type="button"
            className={`td-picker-top-tab ${tab === t.id ? 'active' : ''}`}
            onClick={() => {
              setTab(t.id);
              setQuery('');
              setSearchedGifs(null);
              scrollRef.current?.scrollTo({ top: 0 });
            }}
          >
            <span>{t.label}</span>
          </button>
        ))}
      </div>

      {/* 2. Search + Quick Reaction/Emotion Filters */}
      <div className="td-picker-top-search">
        <div className="td-search-box" style={{ height: 30, flex: 1 }}>
          <IconSearch size={14} />
          <input
            type="text"
            aria-label="Поиск в палитре"
            placeholder={tab === 'gifs' ? 'Поиск GIF в Telegram...' : 'Поиск'}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          {query && (
            <button type="button" className="ios-search-clear" onClick={() => setQuery('')}>
              <IconClose size={10} />
            </button>
          )}
        </div>
        {tab !== 'gifs' && (
          <div className="td-picker-quick-filters">
            {QUICK_FILTER_EMOTIONS.map((em) => (
              <button
                key={em}
                type="button"
                className={`td-picker-quick-btn ${query === em ? 'active' : ''}`}
                onClick={() => setQuery((cur) => (cur === em ? '' : em))}
                title={`Фильтр: ${em}`}
              >
                <AppleEmoji emoji={em} size={17} />
              </button>
            ))}
          </div>
        )}
      </div>

      {/* 3. Main Scrollable Content Area */}
      <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0 }}>
        <PickerScrollRootContext.Provider value={scrollRootEl}>
        <div
          ref={(el) => {
            scrollRef.current = el;
            setScrollRootEl((prev) => (prev === el ? prev : el));
          }}
          className="ios-scroll"
          style={{ flex: 1, padding: '8px 10px 10px' }}
          onScroll={() => {
            markScrollActivity();
          }}
        >
          {tab === 'emojis' ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              {/* 1. Premium Custom Emoji Packs first when searching, or right below Recent! */}
              {!query.trim() && recentEmojis.length > 0 && (
                <div data-picker-sec="recent">
                  <div className="td-picker-pack-title">Недавние</div>
                  <div className="td-emoji-grid td-emoji-grid-7">
                    {recentEmojis.map((em, idx) => (
                      <button
                        key={`rec_${idx}`}
                        type="button"
                        className="ios-emoji-cell"
                        onClick={() => handleUnicodeEmojiClick(em)}
                      >
                        <AppleEmoji emoji={em} size={26} />
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {/* 2. Real Telegram Premium Custom Emoji Packs (pack-level virtualization -> 0 DOM bloat) */}
              {groupedCustomEmojis.length > 0 &&
                groupedCustomEmojis.map(([packTitle, packItems]) => (
                  <VirtualPackSection
                    key={packTitle}
                    sectionKey={`ce_${packTitle}`}
                    itemCount={packItems.length}
                    cols={7}
                    rowHeight={40}
                    gridClassName="td-emoji-grid td-emoji-grid-7"
                    header={
                      <div className="td-picker-pack-title" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                        <IconSparkles size={12} />
                        <span>{packTitle}</span>
                      </div>
                    }
                    renderItems={() =>
                      packItems.map((ce) => {
                        const docKey = String(ce.document_id_str || ce.document_id);
                        return (
                          <PickerMediaCell
                            key={docKey}
                            item={ce}
                            packTitle={packTitle}
                            client={client}
                            size={28}
                            placeholderHeight={36}
                            className="ios-emoji-cell"
                            telegramConnected={telegramConnected}
                            retryTick={mediaRetryTick}
                            lockedPremium={Boolean(ce.is_premium && !effectiveIsPremium)}
                            onSelect={handleCustomEmojiClick}
                          />
                        );
                      })
                    }
                  />
                ))}

              {/* 3. Standard Apple iOS Emoji Categories */}
              {!query.trim() &&
                EMOJI_CATEGORIES.map((cat) => (
                  <div
                    key={cat.id}
                    data-picker-sec={`cat_${cat.id}`}
                    style={{ contentVisibility: 'auto', containIntrinsicSize: 'auto 240px' }}
                  >
                    <div className="td-picker-pack-title">{cat.title}</div>
                    <div className="td-emoji-grid td-emoji-grid-7">
                      {cat.items.map((em, i) => (
                        <button
                          key={`${cat.id}_${i}`}
                          type="button"
                          className="ios-emoji-cell"
                          onClick={() => handleUnicodeEmojiClick(em)}
                        >
                          <AppleEmoji emoji={em} size={26} />
                        </button>
                      ))}
                    </div>
                  </div>
                ))}
            </div>
          ) : tab === 'stickers' ? (
            groupedStickers.length === 0 ? (
              <div style={{ padding: 32, textAlign: 'center', fontSize: 13, color: 'var(--text-secondary)' }}>
                {loading ? (
                  'Синхронизация ваших наборов стикеров Telegram...'
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 10 }}>
                    <span>{query.trim() ? 'Стикеры по запросу не найдены' : 'Наборы стикеров загружаются...'}</span>
                    {!query.trim() && (
                      <button
                        type="button"
                        className="ios-btn-ghost"
                        style={{ height: 28, fontSize: 12 }}
                        onClick={() => void fetchCatalog(true)}
                      >
                        Обновить из Telegram
                      </button>
                    )}
                  </div>
                )}
              </div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
                {groupedStickers.map(([packTitle, packItems]) => (
                  <VirtualPackSection
                    key={packTitle}
                    sectionKey={`st_${packTitle}`}
                    itemCount={packItems.length}
                    cols={4}
                    rowHeight={80}
                    gridClassName="td-sticker-grid-4"
                    header={<div className="td-picker-pack-title">{packTitle}</div>}
                    renderItems={() =>
                      packItems.map((st) => {
                        const docKey = String(st.document_id_str || st.document_id);
                        return (
                          <PickerMediaCell
                            key={`${packTitle}_${docKey}`}
                            item={st}
                            packTitle={packTitle}
                            client={client}
                            size={68}
                            placeholderHeight={74}
                            className="ios-sticker-cell"
                            telegramConnected={telegramConnected}
                            retryTick={mediaRetryTick}
                            lockedPremium={Boolean(st.is_premium && !effectiveIsPremium)}
                            onSelect={handleStickerClick}
                          />
                        );
                      })
                    }
                  />
                ))}
              </div>
            )
          ) : activeGifs.length === 0 ? (
            <div style={{ padding: 32, textAlign: 'center', fontSize: 13, color: 'var(--text-secondary)' }}>
              {searchingGifs || loading ? 'Загрузка GIF из Telegram...' : 'Введите запрос для поиска GIF'}
            </div>
          ) : (
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 4 }}>
              {activeGifs.map((gif) => {
                const docRef = String(gif.document_id_str || gif.document_id);
                return (
                  <PickerGifCell
                    key={docRef}
                    gif={gif}
                    client={client}
                    onSelect={onSelectGif}
                  />
                );
              })}
            </div>
          )}
        </div>
        </PickerScrollRootContext.Provider>
        <CustomScrollbar
          scrollRef={scrollRef}
          variant="list"
          contentVersion={`${tab}_${groupedStickers.length}_${groupedCustomEmojis.length}_${activeGifs.length}`}
        />
      </div>

      {/* 4. Bottom Horizontal Pack Strip (wheel + LMB drag scrollable!) */}
      {tab === 'emojis' && (
        <div
          ref={emojiStripRef}
          className="td-sticker-pack-strip td-picker-bottom-strip td-drag-scroll-strip"
          role="region"
          aria-label="Наборы эмодзи"
        >
          <button
            type="button"
            className="td-pack-strip-btn"
            onClick={() => scrollToSection('recent')}
            title="Недавние"
          >
            <IconClock size={16} />
          </button>
          {groupedCustomEmojis.map(([packTitle, packItems]) => {
            const cover = packItems[0];
            const { thumbSrc } = resolveItemSources(client, cover);
            return (
              <button
                key={`strip_ce_${packTitle}`}
                type="button"
                className="td-pack-strip-btn"
                onClick={() => scrollToSection(`ce_${packTitle}`)}
                title={packTitle}
              >
                <LazyStripThumb
                  src={thumbSrc}
                  emoji={cover.emoji}
                  size={22}
                  failed={Boolean(failedThumbKeys[`strip_ce_${packTitle}`])}
                  onError={() =>
                    setFailedThumbKeys((prev) =>
                      prev[`strip_ce_${packTitle}`]
                        ? prev
                        : { ...prev, [`strip_ce_${packTitle}`]: true }
                    )
                  }
                />
              </button>
            );
          })}
          <button
            type="button"
            className="td-pack-strip-btn"
            onClick={() => scrollToSection('cat_smileys')}
            title="Смайлы и люди"
          >
            <IconSmile size={16} />
          </button>
        </div>
      )}

      {tab === 'stickers' && groupedStickers.length > 0 && (
        <div
          ref={stickerStripRef}
          className="td-sticker-pack-strip td-picker-bottom-strip td-drag-scroll-strip"
          role="region"
          aria-label="Наборы стикеров"
        >
          {groupedStickers.map(([packTitle, packItems]) => {
            const cover = packItems[0];
            const { thumbSrc } = resolveItemSources(client, cover);
            return (
              <button
                key={`strip_st_${packTitle}`}
                type="button"
                className="td-pack-strip-btn"
                onClick={() => scrollToSection(`st_${packTitle}`)}
                title={packTitle}
              >
                {packTitle === 'Недавние' ? (
                  <IconClock size={16} />
                ) : (
                  <LazyStripThumb
                    src={thumbSrc}
                    emoji={cover.emoji}
                    size={24}
                    failed={Boolean(failedThumbKeys[`strip_st_${packTitle}`])}
                    onError={() =>
                      setFailedThumbKeys((prev) =>
                        prev[`strip_st_${packTitle}`]
                          ? prev
                          : { ...prev, [`strip_st_${packTitle}`]: true }
                      )
                    }
                  />
                )}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
};

export const StickerGifPicker = React.memo(StickerGifPickerInner);
