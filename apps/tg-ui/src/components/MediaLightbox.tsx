import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  IconChevronLeft,
  IconChevronRight,
  IconClose,
  IconDownload,
  IconForward,
  IconRotateCw,
  IconTrash,
} from './Icons';
import { acquireMediaBytes, getMediaAuth } from '../api/mediaCache';
import { CachedImg } from './CachedImg';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { downloadMediaFileSafe } from '../utils/openExternal';
import { pauseOtherMediaElements } from '../utils/presenceStatus';
import { getCurrentUiLocale } from '../utils/i18n';

export interface LightboxMediaItem {
  url: string;
  thumbUrl?: string;
  kind?: string;
  fileName?: string;
  caption?: string;
  date?: string | number;
  messageId?: number;
}

interface MediaLightboxProps {
  mediaUrl: string | null;
  mediaKind?: string;
  fileName?: string;
  caption?: string;
  date?: string | number;
  items?: LightboxMediaItem[];
  initialIndex?: number;
  onForward?: (item: LightboxMediaItem) => void;
  onDelete?: (item: LightboxMediaItem) => void;
  onClose: () => void;
}

export const MediaLightbox: React.FC<MediaLightboxProps> = ({
  mediaUrl,
  mediaKind = 'photo',
  fileName,
  caption,
  date,
  items,
  initialIndex = 0,
  onForward,
  onDelete,
  onClose,
}) => {
  const gallery = useMemo<LightboxMediaItem[]>(() => {
    if (!mediaUrl) return [];
    if (items && items.length > 0) {
      const idx = Math.max(0, Math.min(items.length - 1, initialIndex));
      const matched = items[idx];
      if (matched && matched.url === mediaUrl) {
        return items;
      }
      const exactIdx = items.findIndex((it) => it.url === mediaUrl);
      if (exactIdx >= 0) {
        return items;
      }
    }
    return [{ url: mediaUrl, kind: mediaKind, fileName, caption, date }];
  }, [items, initialIndex, mediaUrl, mediaKind, fileName, caption, date]);

  const [activeIndex, setActiveIndex] = useState(initialIndex);
  const [scale, setScale] = useState(1);
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [rotation, setRotation] = useState(0);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [isDragging, setIsDragging] = useState(false);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const mediaBoxRef = useRef<HTMLDivElement | null>(null);
  const lightboxVideoRef = useRef<HTMLVideoElement | null>(null);
  const idleTimerRef = useRef<number | null>(null);
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    originX: number;
    originY: number;
    moved: boolean;
  } | null>(null);
  const suppressBackdropClickRef = useRef(false);

  const isOpen = gallery.length > 0;
  const clampedIdx = Math.max(0, Math.min(gallery.length - 1, activeIndex));
  const current = gallery[clampedIdx] ?? null;

  useEffect(() => {
    setActiveIndex(initialIndex);
  }, [initialIndex, mediaUrl, items]);

  useEffect(() => {
    setScale(1);
    setPan({ x: 0, y: 0 });
    setRotation(0);
  }, [clampedIdx, mediaUrl]);

  // Pause all background media & heavy animations when video is active in lightbox
  const currentIsVideo =
    isOpen &&
    Boolean(
      current &&
        (current.kind === 'video' || current.kind === 'gif' || current.kind === 'round_video')
    );

  useEffect(() => {
    if (!currentIsVideo) return;
    const vid = lightboxVideoRef.current;
    pauseOtherMediaElements(vid);
    window.dispatchEvent(new CustomEvent('mirage:media-focus', { detail: { active: true } }));
    return () => {
      const v = vid || lightboxVideoRef.current;
      if (v) {
        try {
          v.pause();
          v.removeAttribute('src');
          v.load();
        } catch {
          // ignore
        }
      }
      window.dispatchEvent(new CustomEvent('mirage:media-focus', { detail: { active: false } }));
    };
  }, [currentIsVideo, current?.url]);

  const bumpControlsTimer = useCallback(() => {
    setControlsVisible(true);
    if (idleTimerRef.current !== null) {
      window.clearTimeout(idleTimerRef.current);
    }
    idleTimerRef.current = window.setTimeout(() => {
      setControlsVisible(false);
    }, 1500);
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    bumpControlsTimer();
    return () => {
      if (idleTimerRef.current !== null) {
        window.clearTimeout(idleTimerRef.current);
      }
    };
  }, [isOpen, bumpControlsTimer]);

  const goPrev = useCallback(() => {
    if (gallery.length <= 1) return;
    setActiveIndex((prev) => (prev > 0 ? prev - 1 : gallery.length - 1));
    bumpControlsTimer();
  }, [gallery.length, bumpControlsTimer]);

  const goNext = useCallback(() => {
    if (gallery.length <= 1) return;
    setActiveIndex((prev) => (prev < gallery.length - 1 ? prev + 1 : 0));
    bumpControlsTimer();
  }, [gallery.length, bumpControlsTimer]);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.key === 'Escape' ||
        e.key === 'Backspace' ||
        (e.altKey && e.key === 'ArrowLeft')
      ) {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        goPrev();
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        goNext();
      } else if (e.key === '+' || e.key === '=') {
        e.preventDefault();
        setScale((p) => Math.min(8, Number((p * 1.25).toFixed(3))));
      } else if (e.key === '-') {
        e.preventDefault();
        setScale((p) => {
          const next = Math.max(1, Number((p / 1.25).toFixed(3)));
          if (next <= 1) setPan({ x: 0, y: 0 });
          return next;
        });
      }
    };
    const onMouseBack = (e: MouseEvent) => {
      // Mouse button 3 = hardware "Back" thumb button on Windows mice
      if (e.button === 3) {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('mouseup', onMouseBack, true);
    return () => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('mouseup', onMouseBack, true);
    };
  }, [isOpen, onClose, goPrev, goNext]);

  const handleDownload = useCallback(
    async (e: React.MouseEvent) => {
      e.stopPropagation();
      if (!current?.url) return;
      const ok = await downloadMediaFileSafe(
        current.url,
        current.fileName || `mirage_media_${Date.now()}`
      );
      if (!ok) {
        try {
          const payload = await acquireMediaBytes(current.url);
          if (!payload) return;
          const url = window.URL.createObjectURL(
            new Blob([new Uint8Array(payload.bytes)], { type: payload.mime }),
          );
          const a = document.createElement('a');
          a.href = url;
          a.download = current.fileName || `mirage_media_${Date.now()}`;
          a.setAttribute('data-mirage-blob-download', 'true');
          document.body.appendChild(a);
          a.click();
          document.body.removeChild(a);
          window.setTimeout(() => window.URL.revokeObjectURL(url), 1000);
        } catch (err) {
          console.warn('Download failed:', err);
        }
      }
    },
    [current],
  );

  if (!isOpen || !current) return null;

  const kind = current.kind || 'photo';
  const isVideo = kind === 'video' || kind === 'gif' || kind === 'round_video';
  const { baseUrl, token } = getMediaAuth();
  const streamVideoUrl =
    current.url.startsWith('http://') ||
    current.url.startsWith('https://') ||
    current.url.startsWith('blob:')
      ? current.url
      : `${baseUrl}${current.url}${current.url.includes('?') ? '&' : '?'}token=${encodeURIComponent(token)}`;

  const formattedDate = current.date
    ? typeof current.date === 'number'
      ? new Date(current.date > 1e11 ? current.date : current.date * 1000).toLocaleString(getCurrentUiLocale(), {
          day: '2-digit',
          month: 'short',
          hour: '2-digit',
          minute: '2-digit',
        })
      : current.date
    : '';

  const applyZoomAtPoint = (nextScaleRaw: number, clientX: number, clientY: number) => {
    const nextScale = Math.max(1, Math.min(8, Number(nextScaleRaw.toFixed(4))));
    if (nextScale <= 1.001) {
      setScale(1);
      setPan({ x: 0, y: 0 });
      return;
    }
    const baseRect = stageRef.current?.getBoundingClientRect();
    if (baseRect) {
      // Center-origin (50% 50%) cursor-pinned zoom: stays dead-center when wheeling near center!
      const cx = baseRect.left + baseRect.width / 2;
      const cy = baseRect.top + baseRect.height / 2;
      const dx = clientX - cx;
      const dy = clientY - cy;
      const ratio = nextScale / scale;
      setScale(nextScale);
      setPan({
        x: dx - (dx - pan.x) * ratio,
        y: dy - (dy - pan.y) * ratio,
      });
      return;
    }
    setScale(nextScale);
  };

  return (
    <div
      className={`td-lightbox-overlay ${controlsVisible ? 'ui-visible' : 'ui-idle'}`}
      onMouseMove={bumpControlsTimer}
      onClick={() => {
        if (suppressBackdropClickRef.current) {
          suppressBackdropClickRef.current = false;
          return;
        }
        onClose();
      }}
      role="dialog"
      aria-modal="true"
      aria-label={current.fileName || 'Просмотр медиа'}
    >
      {/* Always-accessible Close X button (never hidden during idle!) */}
      <button
        type="button"
        className="td-lightbox-close-btn td-lightbox-pinned-close"
        onClick={(e) => {
          e.stopPropagation();
          onClose();
        }}
        title="Закрыть (Esc)"
        aria-label="Закрыть просмотр"
      >
        <IconClose size={19} />
      </button>

      {/* Top Floating Meta */}
      <div className="td-lightbox-topbar" onClick={(e) => e.stopPropagation()}>
        <div className="td-lightbox-title-col">
          <span className="td-lightbox-filename">
            {renderTextWithAppleEmojis(
              current.fileName || (isVideo ? 'Видеозапись' : 'Фотография'),
              15,
              'lb_fn'
            )}
            {gallery.length > 1 ? ` · ${clampedIdx + 1} / ${gallery.length}` : ''}
          </span>
          {formattedDate && <span className="td-lightbox-date">{formattedDate}</span>}
        </div>
        <span style={{ width: 40, flexShrink: 0 }} aria-hidden="true" />
      </div>

      {/* Main Viewport Stage */}
      <div
        ref={stageRef}
        className="td-lightbox-stage"
        onWheel={(e) => {
          if (isVideo) return;
          e.preventDefault();
          e.stopPropagation();
          bumpControlsTimer();
          const factor = e.deltaY < 0 ? 1.18 : 1 / 1.18;
          applyZoomAtPoint(scale * factor, e.clientX, e.clientY);
        }}
        onPointerDown={(e) => {
          if (isVideo || scale <= 1.001) return;
          e.preventDefault();
          e.stopPropagation();
          dragRef.current = {
            pointerId: e.pointerId,
            startX: e.clientX,
            startY: e.clientY,
            originX: pan.x,
            originY: pan.y,
            moved: false,
          };
          setIsDragging(true);
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch {
            // ignore
          }
        }}
        onPointerMove={(e) => {
          const d = dragRef.current;
          if (!d || d.pointerId !== e.pointerId) return;
          const dx = e.clientX - d.startX;
          const dy = e.clientY - d.startY;
          if (Math.abs(dx) > 3 || Math.abs(dy) > 3) {
            d.moved = true;
          }
          setPan({ x: d.originX + dx, y: d.originY + dy });
        }}
        onPointerUp={(e) => {
          const d = dragRef.current;
          if (d && d.pointerId === e.pointerId) {
            if (d.moved) {
              suppressBackdropClickRef.current = true;
            }
            dragRef.current = null;
            setIsDragging(false);
            try {
              if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                e.currentTarget.releasePointerCapture(e.pointerId);
              }
            } catch {
              // ignore
            }
          }
        }}
      >
        {/* Left/Right Navigation Arrows (auto-hide after 1500ms) */}
        {gallery.length > 1 && (
          <>
            <button
              type="button"
              className="td-lightbox-nav prev"
              onClick={(e) => {
                e.stopPropagation();
                goPrev();
              }}
              aria-label="Предыдущее"
            >
              <IconChevronLeft size={22} />
            </button>
            <button
              type="button"
              className="td-lightbox-nav next"
              onClick={(e) => {
                e.stopPropagation();
                goNext();
              }}
              aria-label="Следующее"
            >
              <IconChevronRight size={22} />
            </button>
          </>
        )}

        <div
          ref={mediaBoxRef}
          className="td-lightbox-media-anchor"
          style={{
            transform: isVideo
              ? undefined
              : `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${scale})`,
            transformOrigin: '50% 50%',
            cursor: !isVideo && scale > 1.001 ? (isDragging ? 'grabbing' : 'grab') : 'default',
          }}
        >
          {isVideo ? (
            <video
              ref={lightboxVideoRef}
              key={streamVideoUrl}
              src={streamVideoUrl}
              controls
              autoPlay
              playsInline
              preload="auto"
              loop={kind === 'gif'}
              onPlay={(e) => pauseOtherMediaElements(e.currentTarget)}
              onClick={(e) => e.stopPropagation()}
              className="td-lightbox-video"
            />
          ) : (
            <CachedImg
              key={current.url}
              src={current.url}
              alt={current.fileName || 'Просмотр'}
              className={`td-lightbox-img ${kind === 'avatar' ? 'is-avatar' : ''}`}
              onClick={(e) => e.stopPropagation()}
              onDoubleClick={(e) => {
                e.stopPropagation();
                bumpControlsTimer();
                if (scale > 1.05) {
                  setScale(1);
                  setPan({ x: 0, y: 0 });
                } else {
                  applyZoomAtPoint(2.5, e.clientX, e.clientY);
                }
              }}
              style={{
                transform: rotation ? `rotate(${rotation}deg)` : undefined,
              }}
            />
          )}
        </div>
      </div>

      {/* Bottom Floating Caption + Controls + Album Thumbnail Strip */}
      <div className="td-lightbox-bottom" onClick={(e) => e.stopPropagation()}>
        {current.caption && (
          <div className="td-lightbox-caption">{current.caption}</div>
        )}

        <div className="td-lightbox-controls-bar">
          {!isVideo && (
            <div className="td-lightbox-zoom-chip">
              <button
                type="button"
                className="td-lightbox-ctl-btn"
                onClick={() =>
                  setScale((p) => {
                    const next = Math.max(1, Number((p / 1.25).toFixed(3)));
                    if (next <= 1) setPan({ x: 0, y: 0 });
                    return next;
                  })
                }
                title="Уменьшить"
              >
                −
              </button>
              <button
                type="button"
                className="td-lightbox-ctl-btn"
                onClick={() => {
                  setScale(1);
                  setPan({ x: 0, y: 0 });
                }}
                title="Сбросить масштаб"
              >
                {Math.round(scale * 100)}%
              </button>
              <button
                type="button"
                className="td-lightbox-ctl-btn"
                onClick={() => setScale((p) => Math.min(8, Number((p * 1.25).toFixed(3))))}
                title="Увеличить"
              >
                +
              </button>
            </div>
          )}

          <div className="td-lightbox-actions">
            {!isVideo && (
              <button
                type="button"
                className="td-lightbox-ctl-btn"
                onClick={() => setRotation((r) => (r + 90) % 360)}
                title="Повернуть на 90°"
              >
                <IconRotateCw size={16} />
              </button>
            )}
            <button
              type="button"
              className="td-lightbox-ctl-btn"
              onClick={handleDownload}
              title="Скачать"
            >
              <IconDownload size={16} />
            </button>
            {onForward && (
              <button
                type="button"
                className="td-lightbox-ctl-btn"
                onClick={() => onForward(current)}
                title="Переслать"
              >
                <IconForward size={16} />
              </button>
            )}
            {onDelete && (
              <button
                type="button"
                className="td-lightbox-ctl-btn danger"
                onClick={() => onDelete(current)}
                title="Удалить"
              >
                <IconTrash size={16} />
              </button>
            )}
          </div>
        </div>

        {gallery.length > 1 && (
          <div className="td-lightbox-strip">
            {gallery.map((item, idx) => {
              const isAct = idx === clampedIdx;
              return (
                <button
                  key={`${item.url}_${idx}`}
                  type="button"
                  className={`td-lightbox-thumb-btn ${isAct ? 'active' : ''}`}
                  onClick={() => setActiveIndex(idx)}
                >
                  <CachedImg
                    src={item.thumbUrl || item.url}
                    alt=""
                    className="td-lightbox-thumb-img"
                  />
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};
