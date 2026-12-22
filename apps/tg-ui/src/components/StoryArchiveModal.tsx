import React, { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { acquireMediaUrl } from '../api/mediaCache';
import { MirageApiClient } from '../api/mirageClient';
import { StoryItemRecord } from '../types/mirage';
import { useI18n } from '../utils/i18n';
import { CachedImg } from './CachedImg';
import { IconClose, IconEyeOff } from './Icons';

export interface StoryArchiveModalProps {
  open: boolean;
  apiClient: MirageApiClient;
  onClose: () => void;
  onStoryPinChanged?: (story: StoryItemRecord, pinned: boolean) => void;
}

function formatDuration(secs?: number | null): string {
  if (!secs || secs <= 0) return '';
  const total = Math.round(secs);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${s < 10 ? '0' : ''}${s}`;
}

export const StoryArchiveModal: React.FC<StoryArchiveModalProps> = ({
  open,
  apiClient,
  onClose,
  onStoryPinChanged,
}) => {
  const { t, lang } = useI18n();
  const [stories, setStories] = useState<StoryItemRecord[]>([]);
  const [totalCount, setTotalCount] = useState(0);
  const totalCountRef = useRef(0);
  totalCountRef.current = totalCount;
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [selectedStory, setSelectedStory] = useState<StoryItemRecord | null>(null);
  const [viewerUrl, setViewerUrl] = useState<string | null>(null);
  const [togglingPin, setTogglingPin] = useState(false);

  const loadInitial = useCallback(async (signal?: AbortSignal) => {
    setLoading(true);
    try {
      const res = await apiClient.getStoriesArchive(0, 40, signal);
      if (signal?.aborted) return;
      const list = res.stories || [];
      setStories(list);
      const count = res.count || list.length;
      setTotalCount(count);
      setHasMore(Boolean(res.has_more ?? (list.length > 0 && list.length < count)));
    } catch {
      if (!signal?.aborted) {
        setStories([]);
      }
    } finally {
      if (!signal?.aborted) {
        setLoading(false);
      }
    }
  }, [apiClient]);

  useEffect(() => {
    if (!open) {
      setSelectedStory(null);
      setViewerUrl(null);
      return;
    }
    const ac = new AbortController();
    void loadInitial(ac.signal);
    return () => ac.abort();
  }, [open, loadInitial]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (selectedStory) {
          setSelectedStory(null);
        } else {
          onClose();
        }
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [open, selectedStory, onClose]);

  useEffect(() => {
    if (!selectedStory) {
      setViewerUrl(null);
      return;
    }
    let cancelled = false;
    const ac = new AbortController();
    const mediaPath = selectedStory.media_url || apiClient.getStoryMediaUrl(selectedStory.id);
    acquireMediaUrl(mediaPath, { signal: ac.signal })
      .then((url) => {
        if (!cancelled) setViewerUrl(url);
      })
      .catch(() => {
        if (!cancelled) setViewerUrl(null);
      });
    return () => {
      cancelled = true;
      ac.abort();
    };
  }, [selectedStory, apiClient]);

  const handleLoadMore = useCallback(async () => {
    if (loadingMore || !hasMore || stories.length === 0) return;
    setLoadingMore(true);
    try {
      const offsetId = stories[stories.length - 1].id;
      const res = await apiClient.getStoriesArchive(offsetId, 40);
      const incoming = res.stories || [];
      let nextTotal = stories.length;
      setStories((prev) => {
        const seen = new Set(prev.map((s) => s.id));
        const merged = [...prev];
        for (const item of incoming) {
          if (!seen.has(item.id)) {
            seen.add(item.id);
            merged.push(item);
          }
        }
        nextTotal = merged.length;
        return merged;
      });
      setHasMore(Boolean(res.has_more ?? (incoming.length > 0 && nextTotal < (res.count || totalCountRef.current))));
    } catch {
      // ignore pagination error
    } finally {
      setLoadingMore(false);
    }
  }, [apiClient, hasMore, loadingMore, stories]);

  const handleTogglePin = useCallback(async (story: StoryItemRecord) => {
    if (togglingPin) return;
    setTogglingPin(true);
    try {
      const nextPinned = !story.pinned;
      await apiClient.toggleStoryPinned(story.id, nextPinned);
      setStories((prev) => prev.map((s) => (s.id === story.id ? { ...s, pinned: nextPinned } : s)));
      setSelectedStory((prev) => (prev && prev.id === story.id ? { ...prev, pinned: nextPinned } : prev));
      onStoryPinChanged?.({ ...story, pinned: nextPinned }, nextPinned);
    } catch {
      // ignore error
    } finally {
      setTogglingPin(false);
    }
  }, [apiClient, onStoryPinChanged, togglingPin]);

  if (!open || typeof document === 'undefined') return null;

  const localeTag = lang === 'en' ? 'en-US' : lang === 'uk' ? 'uk-UA' : lang === 'de' ? 'de-DE' : 'ru-RU';

  return createPortal(
    <div
      className="ios-modal-backdrop"
      style={{ zIndex: 350 }}
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          if (selectedStory) setSelectedStory(null);
          else onClose();
        }
      }}
    >
      <div
        className="td-story-archive-modal"
        role="dialog"
        aria-modal="true"
        aria-label={t('prof_story_archive')}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="td-story-archive-header">
          <div>
            <div className="td-story-archive-title">{t('prof_story_archive')}</div>
            <div className="td-story-archive-count">
              {totalCount > 0 ? totalCount.toLocaleString(localeTag) : stories.length}
            </div>
          </div>
          <button
            type="button"
            className="ios-icon-btn"
            onClick={onClose}
            aria-label={t('close')}
          >
            <IconClose size={16} />
          </button>
        </div>

        <div className="td-story-archive-hint">{t('story_archive_hint')}</div>

        <div
          className="td-story-archive-body"
          onScroll={(e) => {
            const el = e.currentTarget;
            if (el.scrollHeight - el.scrollTop - el.clientHeight < 220 && hasMore && !loadingMore) {
              void handleLoadMore();
            }
          }}
        >
          {loading ? (
            <div className="td-profile-tab-empty">{t('stg_loading')}</div>
          ) : stories.length === 0 ? (
            <div className="td-profile-tab-empty">{t('story_empty_archive')}</div>
          ) : (
            <div className="td-story-archive-grid">
              {stories.map((story) => {
                const thumbSrc = story.thumb_url || apiClient.getStoryThumbUrl(story.id);
                return (
                  <button
                    key={story.id}
                    type="button"
                    className="td-story-tile"
                    onClick={() => setSelectedStory(story)}
                  >
                    <CachedImg src={thumbSrc} alt="" negativeOn404 className="td-story-tile-img" />
                    {!story.pinned && (
                      <span className="td-story-hidden-badge" title={t('gift_hidden_label')}>
                        <IconEyeOff size={13} />
                      </span>
                    )}
                    {story.media_kind === 'video' && story.duration_secs && (
                      <span className="td-story-duration">{formatDuration(story.duration_secs)}</span>
                    )}
                    <span className="td-story-date-badge">
                      {new Date(story.date * 1000).toLocaleDateString(localeTag, {
                        day: 'numeric',
                        month: 'short',
                      })}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {selectedStory && (
          <div className="td-story-viewer-backdrop" onClick={() => setSelectedStory(null)}>
            <div className="td-story-viewer-card" onClick={(e) => e.stopPropagation()}>
              <div className="td-story-viewer-top">
                <span className="td-story-viewer-date">
                  {new Date(selectedStory.date * 1000).toLocaleString(localeTag)}
                </span>
                <button
                  type="button"
                  className="ios-icon-btn"
                  onClick={() => setSelectedStory(null)}
                  aria-label={t('close')}
                >
                  <IconClose size={15} />
                </button>
              </div>
              <div className="td-story-viewer-stage">
                {selectedStory.media_kind === 'video' && viewerUrl ? (
                  <video
                    src={viewerUrl}
                    controls
                    autoPlay
                    playsInline
                    className="td-story-viewer-media"
                  />
                ) : viewerUrl ? (
                  <img src={viewerUrl} alt="" className="td-story-viewer-media" decoding="async" />
                ) : (
                  <CachedImg
                    src={selectedStory.thumb_url || apiClient.getStoryThumbUrl(selectedStory.id)}
                    alt=""
                    className="td-story-viewer-media"
                  />
                )}
              </div>
              {selectedStory.caption && (
                <div className="td-story-viewer-caption">{selectedStory.caption}</div>
              )}
              <div className="td-story-viewer-actions">
                <button
                  type="button"
                  className={`td-gift-visibility-btn ${!selectedStory.pinned ? 'is-accent' : ''}`}
                  disabled={togglingPin}
                  onClick={() => void handleTogglePin(selectedStory)}
                >
                  {selectedStory.pinned ? t('story_hide_from_profile') : t('story_publish_profile')}
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>,
    document.body
  );
};
