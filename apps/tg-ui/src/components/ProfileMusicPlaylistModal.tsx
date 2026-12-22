import React, { useEffect, useId, useRef, useState } from 'react';
import type { MusicTrack } from '../types/mirage';
import { CachedImg } from './CachedImg';
import { CustomScrollbar } from './CustomScrollbar';
import { IconClose, IconMusic, IconPause, IconPlay } from './Icons';
import { lookupFallbackAlbumArt } from '../utils/presenceStatus';

interface ProfileMusicPlaylistModalProps {
  open: boolean;
  title: string;
  tracks: MusicTrack[];
  loading: boolean;
  currentTrackId: string | null;
  isPlaying: boolean;
  onPlayTrack: (track: MusicTrack, playlist: MusicTrack[]) => void;
  onClose: () => void;
}

function formatDuration(secs: number): string {
  const s = Math.max(0, Math.floor(secs || 0));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

function formatSize(bytes?: number | null): string | null {
  if (!bytes || bytes <= 0) return null;
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${(bytes / 1024).toFixed(1)} KB`;
}

const PlaylistTrackRow: React.FC<{
  track: MusicTrack;
  isActive: boolean;
  isPlaying: boolean;
  onSelect: () => void;
}> = ({ track, isActive, isPlaying, onSelect }) => {
  const [fallbackCover, setFallbackCover] = useState<string | null>(null);
  const [tgCoverFailed, setTgCoverFailed] = useState(false);

  useEffect(() => {
    setTgCoverFailed(false);
    setFallbackCover(null);
  }, [track.id, track.cover_url]);

  useEffect(() => {
    if (track.cover_url && !tgCoverFailed) return;
    let cancelled = false;
    void lookupFallbackAlbumArt(track.artist, track.title).then((url) => {
      if (!cancelled && url) setFallbackCover(url);
    });
    return () => {
      cancelled = true;
    };
  }, [track.artist, track.title, track.cover_url, tgCoverFailed]);

  const sizeLabel = formatSize(track.size_bytes);
  const subtitle = sizeLabel
    ? `${formatDuration(track.duration_secs)}, ${sizeLabel}`
    : formatDuration(track.duration_secs);

  return (
    <button
      type="button"
      className={`td-playlist-row ${isActive ? 'active' : ''}`}
      onClick={onSelect}
    >
      <div className="td-playlist-cover">
        {track.cover_url && !tgCoverFailed ? (
          <CachedImg
            src={track.cover_url}
            alt=""
            className="td-playlist-cover-img"
            onError={() => setTgCoverFailed(true)}
          />
        ) : fallbackCover ? (
          <img src={fallbackCover} alt="" className="td-playlist-cover-img" decoding="async" />
        ) : (
          <div className="td-playlist-cover-fallback">
            <IconMusic size={18} />
          </div>
        )}
        <span className="td-playlist-play-badge" aria-hidden="true">
          {isActive && isPlaying ? <IconPause size={15} /> : <IconPlay size={15} />}
        </span>
      </div>

      <div className="td-playlist-meta">
        <div className="td-playlist-title-line">
          <strong className="td-playlist-artist">{track.artist || 'Неизвестный'}</strong>
          <span className="td-playlist-dash"> — </span>
          <span className="td-playlist-song">{track.title || 'Аудиозапись'}</span>
        </div>
        <div className="td-playlist-sub">{subtitle}</div>
      </div>

      <span className="td-playlist-bars" aria-hidden="true">
        <svg width="18" height="14" viewBox="0 0 18 14" fill="none">
          <path
            d="M1 2h16M1 6h16M1 10h16M1 13.5h16"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </svg>
      </span>
    </button>
  );
};

export const ProfileMusicPlaylistModal: React.FC<ProfileMusicPlaylistModalProps> = ({
  open,
  title,
  tracks,
  loading,
  currentTrackId,
  isPlaying,
  onPlayTrack,
  onClose,
}) => {
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      if (!dialog.open) {
        try {
          dialog.showModal();
        } catch {
          dialog.setAttribute('open', 'true');
        }
      }
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Fallback light-dismiss when native closedby="any" is unavailable
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog || !open) return;

    const handleClose = () => onClose();
    dialog.addEventListener('close', handleClose);

    const hasNativeClosedBy =
      typeof HTMLDialogElement !== 'undefined' && 'closedBy' in HTMLDialogElement.prototype;
    const handleBackdropClick = (event: MouseEvent) => {
      if (event.target !== dialog) return;
      const rect = dialog.getBoundingClientRect();
      const inside =
        rect.top <= event.clientY &&
        event.clientY <= rect.top + rect.height &&
        rect.left <= event.clientX &&
        event.clientX <= rect.left + rect.width;
      if (!inside) {
        dialog.close();
      }
    };
    if (!hasNativeClosedBy) {
      dialog.addEventListener('click', handleBackdropClick);
    }

    return () => {
      dialog.removeEventListener('close', handleClose);
      if (!hasNativeClosedBy) {
        dialog.removeEventListener('click', handleBackdropClick);
      }
    };
  }, [open, onClose]);

  if (!open) return null;

  return (
    <dialog
      ref={dialogRef}
      {...({ closedby: 'any' } as Record<string, unknown>)}
      aria-labelledby={titleId}
      className="td-playlist-dialog"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <div className="td-playlist-card">
        <div className="td-playlist-header">
          <button
            type="button"
            className="td-playlist-icon-btn"
            onClick={onClose}
            aria-label="Назад"
            title="Назад (Esc)"
          >
            <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M19 12H5" />
              <path d="m12 19-7-7 7-7" />
            </svg>
          </button>
          <h3 id={titleId} className="td-playlist-heading">
            {title}
          </h3>
          <button
            type="button"
            className="td-playlist-icon-btn"
            onClick={onClose}
            aria-label="Закрыть"
            title="Закрыть (Esc)"
          >
            <IconClose size={18} />
          </button>
        </div>

        <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0, position: 'relative', display: 'flex', flexDirection: 'column' }}>
          <div ref={bodyRef} className="td-playlist-body ios-scroll">
            {loading && tracks.length === 0 ? (
              <div className="td-playlist-empty">Загрузка плейлиста...</div>
            ) : tracks.length === 0 ? (
              <div className="td-playlist-empty">В профиле пока нет сохранённых треков</div>
            ) : (
              tracks.map((track) => (
                <PlaylistTrackRow
                  key={track.id}
                  track={track}
                  isActive={currentTrackId === track.id}
                  isPlaying={isPlaying}
                  onSelect={() => onPlayTrack(track, tracks)}
                />
              ))
            )}
          </div>
          <CustomScrollbar scrollRef={bodyRef} variant="list" contentVersion={tracks.length} />
        </div>
      </div>
    </dialog>
  );
};
