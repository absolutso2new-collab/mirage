import React, { useEffect, useMemo, useRef, useState } from 'react';
import { IconChevronUp, IconPause, IconPlay, IconTranscribe } from './Icons';
import { globalAudioStore, GlobalAudioSnapshot } from '../audio/globalAudioStore';

export interface VoiceTranscriptionViewState {
  text: string;
  pending: boolean;
  expanded: boolean;
  loading: boolean;
  error?: string | null;
}

export interface VoiceNotePlayerProps {
  src: string;
  seedId: number;
  trackId?: string;
  outgoing?: boolean;
  label?: string;
  durationSecs?: number | null;
  sizeBytes?: number | null;
  waveform?: number[] | null;
  onPlayGlobal?: () => void;
  transcription?: VoiceTranscriptionViewState | null;
  onToggleTranscribe?: () => void;
  inlineMeta?: React.ReactNode;
  mediaUnread?: boolean;
}

const BARS_COUNT = 46;

function resampleWaveformBars(waveform: number[], count: number): number[] {
  if (count <= 0) return [];
  const n = waveform.length;
  if (n === 0) return Array(count).fill(4);
  const out: number[] = [];
  if (n >= count) {
    for (let b = 0; b < count; b++) {
      const start = Math.floor((b * n) / count);
      const end = Math.min(n, Math.max(start + 1, Math.floor(((b + 1) * n) / count)));
      let peak = 0;
      for (let i = start; i < end; i++) {
        if (waveform[i] > peak) peak = waveform[i];
      }
      const clamped = Math.max(0, Math.min(31, peak));
      out.push(2 + Math.round((clamped / 31) * 16));
    }
  } else {
    for (let b = 0; b < count; b++) {
      const idx = Math.min(n - 1, Math.floor((b * n) / count));
      const clamped = Math.max(0, Math.min(31, waveform[idx] ?? 0));
      out.push(2 + Math.round((clamped / 31) * 16));
    }
  }
  return out;
}

function formatSecs(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return '00:00';
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m < 10 ? '0' : ''}${m}:${s < 10 ? '0' : ''}${s}`;
}

function formatByteSize(bytes?: number | null): string {
  if (!bytes || bytes <= 0) return '';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const VoiceNotePlayerInner: React.FC<VoiceNotePlayerProps> = ({
  src,
  seedId,
  trackId,
  outgoing = false,
  durationSecs,
  sizeBytes,
  waveform,
  onPlayGlobal,
  transcription,
  onToggleTranscribe,
  inlineMeta,
  mediaUnread = false,
}) => {
  const usesGlobal = Boolean(trackId && onPlayGlobal);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const barsRef = useRef<HTMLDivElement | null>(null);

  const [localPlaying, setLocalPlaying] = useState(false);
  const [localDuration, setLocalDuration] = useState(
    durationSecs && durationSecs > 0 ? durationSecs : 0
  );
  const [localTime, setLocalTime] = useState(0);
  const [localScrubTime, setLocalScrubTime] = useState<number | null>(null);
  const isScrubbingLocalRef = useRef(false);
  const wasPlayingBeforeScrubRef = useRef(false);
  const audioListenersCleanupRef = useRef<(() => void) | null>(null);
  const scrubStartTimerRef = useRef<number | null>(null);
  const volRestoreTimerRef = useRef<number | null>(null);
  const [errored, setErrored] = useState(false);

  const [globalSnap, setGlobalSnap] = useState<GlobalAudioSnapshot>(() =>
    globalAudioStore.getState()
  );

  useEffect(() => {
    if (!usesGlobal || !trackId) return;
    setGlobalSnap(globalAudioStore.getState());
    return globalAudioStore.subscribeTrack(trackId, (snap) => {
      setGlobalSnap(snap);
    });
  }, [usesGlobal, trackId]);

  const bars = useMemo(() => {
    if (waveform && waveform.length > 0) {
      return resampleWaveformBars(waveform, BARS_COUNT);
    }
    const arr: number[] = [];
    let x = Math.abs(seedId) || 17;
    for (let i = 0; i < BARS_COUNT; i++) {
      x = (x * 1664525 + 1013904223) >>> 0;
      arr.push(3 + (x % 15));
    }
    return arr;
  }, [seedId, waveform]);

  useEffect(() => {
    return () => {
      if (scrubStartTimerRef.current !== null) {
        window.clearTimeout(scrubStartTimerRef.current);
        scrubStartTimerRef.current = null;
      }
      if (volRestoreTimerRef.current !== null) {
        window.clearTimeout(volRestoreTimerRef.current);
        volRestoreTimerRef.current = null;
      }
    };
  }, []);

  // Local fallback cleanup (only when used without global player)
  useEffect(() => {
    if (usesGlobal) return;
    const onGlobalPlay = (e: Event) => {
      const detail = (e as CustomEvent<string>).detail;
      if (detail !== src && audioRef.current && !audioRef.current.paused) {
        audioRef.current.pause();
        setLocalPlaying(false);
      }
    };
    window.addEventListener('mirage:audio-play', onGlobalPlay);
    return () => {
      window.removeEventListener('mirage:audio-play', onGlobalPlay);
      audioListenersCleanupRef.current?.();
      audioListenersCleanupRef.current = null;
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.removeAttribute('src');
        audioRef.current.load();
        audioRef.current = null;
      }
    };
  }, [src, usesGlobal]);

  const ensureLocalAudio = () => {
    if (!audioRef.current) {
      const a = new Audio(src);
      a.playbackRate = globalAudioStore.getState().speed;
      a.volume = globalAudioStore.getState().isMuted ? 0 : globalAudioStore.getState().volume;
      const onLoadedMeta = () => {
        if (Number.isFinite(a.duration)) setLocalDuration(a.duration);
      };
      const onTimeUpdate = () => {
        setLocalTime(a.currentTime);
      };
      const onEnded = () => {
        setLocalPlaying(false);
        setLocalTime(0);
      };
      const onError = () => {
        setLocalPlaying(false);
        setErrored(true);
      };
      a.addEventListener('loadedmetadata', onLoadedMeta);
      a.addEventListener('timeupdate', onTimeUpdate);
      a.addEventListener('ended', onEnded);
      a.addEventListener('error', onError);
      audioListenersCleanupRef.current = () => {
        a.removeEventListener('loadedmetadata', onLoadedMeta);
        a.removeEventListener('timeupdate', onTimeUpdate);
        a.removeEventListener('ended', onEnded);
        a.removeEventListener('error', onError);
      };
      audioRef.current = a;
    }
    return audioRef.current;
  };

  const isGlobalActive = Boolean(usesGlobal && trackId && globalSnap.trackId === trackId);
  const playing = isGlobalActive ? globalSnap.isPlaying : usesGlobal ? false : localPlaying;
  const duration = isGlobalActive
    ? globalSnap.duration > 0
      ? globalSnap.duration
      : durationSecs && durationSecs > 0
        ? durationSecs
        : 0
    : usesGlobal
      ? durationSecs && durationSecs > 0
        ? durationSecs
        : 0
      : localDuration;
  const currentTime = isGlobalActive
    ? globalSnap.isScrubbing && globalSnap.scrubTime !== null
      ? globalSnap.scrubTime
      : globalSnap.currentTime
    : usesGlobal
      ? 0
      : localScrubTime !== null
        ? localScrubTime
        : localTime;

  const togglePlay = () => {
    setErrored(false);
    if (usesGlobal && onPlayGlobal) {
      if (isGlobalActive) {
        globalAudioStore.togglePlay();
      } else {
        onPlayGlobal();
      }
      return;
    }
    const audio = ensureLocalAudio();
    if (localPlaying) {
      audio.pause();
      setLocalPlaying(false);
    } else {
      window.dispatchEvent(new CustomEvent('mirage:audio-play', { detail: src }));
      audio.playbackRate = globalAudioStore.getState().speed;
      audio
        .play()
        .then(() => setLocalPlaying(true))
        .catch(() => setErrored(true));
    }
  };

  const barsRectRef = useRef<DOMRect | null>(null);

  const computeScrubSeconds = (clientX: number, refreshRect = false): number | null => {
    const rect = (!refreshRect && barsRectRef.current) || barsRef.current?.getBoundingClientRect() || null;
    if (!rect || rect.width <= 0) return null;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const targetDur = duration > 0 ? duration : (durationSecs ?? 0);
    if (!targetDur) return null;
    return ratio * targetDur;
  };

  const handleBarsPointerDown = (clientX: number) => {
    barsRectRef.current = barsRef.current?.getBoundingClientRect() ?? null;
    const sec = computeScrubSeconds(clientX);
    if (sec === null) return;
    isScrubbingLocalRef.current = true;
    if (usesGlobal && onPlayGlobal) {
      if (!isGlobalActive) {
        onPlayGlobal();
        if (scrubStartTimerRef.current !== null) {
          window.clearTimeout(scrubStartTimerRef.current);
        }
        scrubStartTimerRef.current = window.setTimeout(() => {
          scrubStartTimerRef.current = null;
          globalAudioStore.beginScrub(sec);
        }, 60);
      } else {
        globalAudioStore.beginScrub(sec);
      }
      return;
    }
    const audio = ensureLocalAudio();
    wasPlayingBeforeScrubRef.current = !audio.paused;
    if (!audio.paused) audio.pause();
    setLocalScrubTime(sec);
  };

  const handleBarsPointerMove = (clientX: number) => {
    if (!isScrubbingLocalRef.current) return;
    const sec = computeScrubSeconds(clientX);
    if (sec === null) return;
    if (usesGlobal && isGlobalActive) {
      globalAudioStore.updateScrub(sec);
    } else if (!usesGlobal) {
      setLocalScrubTime(sec);
    }
  };

  const handleBarsPointerUp = (clientX: number) => {
    if (scrubStartTimerRef.current !== null) {
      window.clearTimeout(scrubStartTimerRef.current);
      scrubStartTimerRef.current = null;
    }
    if (!isScrubbingLocalRef.current) return;
    isScrubbingLocalRef.current = false;
    const sec = computeScrubSeconds(clientX) ?? currentTime;
    barsRectRef.current = null;
    if (usesGlobal) {
      globalAudioStore.commitScrub(sec);
      return;
    }
    const audio = ensureLocalAudio();
    const shouldResume = wasPlayingBeforeScrubRef.current;
    wasPlayingBeforeScrubRef.current = false;
    audio.currentTime = sec;
    setLocalTime(sec);
    setLocalScrubTime(null);
    if (shouldResume) {
      audio.volume = 0;
      void audio
        .play()
        .then(() => {
          setLocalPlaying(true);
          const targetVol = globalAudioStore.getState().isMuted ? 0 : globalAudioStore.getState().volume;
          if (volRestoreTimerRef.current !== null) {
            window.clearTimeout(volRestoreTimerRef.current);
          }
          volRestoreTimerRef.current = window.setTimeout(() => {
            volRestoreTimerRef.current = null;
            audio.volume = targetVol;
          }, 50);
        })
        .catch(() => {});
    }
  };

  const handleBarsPointerCancel = () => {
    if (scrubStartTimerRef.current !== null) {
      window.clearTimeout(scrubStartTimerRef.current);
      scrubStartTimerRef.current = null;
    }
    barsRectRef.current = null;
    if (!isScrubbingLocalRef.current) return;
    isScrubbingLocalRef.current = false;
    if (usesGlobal) {
      globalAudioStore.cancelScrub();
      return;
    }
    setLocalScrubTime(null);
    if (wasPlayingBeforeScrubRef.current && audioRef.current) {
      wasPlayingBeforeScrubRef.current = false;
      void audioRef.current.play().then(() => setLocalPlaying(true)).catch(() => {});
    }
  };

  const progress = duration > 0 ? currentTime / duration : 0;
  const displayDuration = duration > 0 ? duration : (durationSecs ?? 0);
  const isExpanded = Boolean(transcription?.expanded);

  return (
    <div className={`voice-note-wrap ${outgoing ? 'outgoing' : 'incoming'}`}>
      <div className={`voice-player ${outgoing ? 'outgoing' : 'incoming'}`}>
        <button
          type="button"
          className="voice-play-circle"
          onClick={togglePlay}
          aria-label={playing ? 'Пауза' : 'Воспроизвести голосовое'}
        >
          <span className={`td-play-morph ${playing ? 'is-playing' : 'is-paused'}`}>
            {playing ? <IconPause size={15} /> : <IconPlay size={15} />}
          </span>
        </button>

        <div className="voice-wave-col">
          <div className="voice-wave-top">
            <div
              ref={barsRef}
              className="voice-bars"
              onPointerDown={(e) => {
                e.stopPropagation();
                e.currentTarget.setPointerCapture(e.pointerId);
                handleBarsPointerDown(e.clientX);
              }}
              onPointerMove={(e) => {
                if (e.buttons !== 1 && !isScrubbingLocalRef.current) return;
                handleBarsPointerMove(e.clientX);
              }}
              onPointerUp={(e) => {
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
                handleBarsPointerUp(e.clientX);
              }}
              onPointerCancel={handleBarsPointerCancel}
              role="slider"
              aria-label="Перемотка голосового"
              aria-valuemin={0}
              aria-valuemax={Math.round(displayDuration)}
              aria-valuenow={Math.round(currentTime)}
            >
              {bars.map((heightPx, idx) => {
                const threshold = idx / BARS_COUNT;
                const active = progress > threshold;
                return (
                  <span
                    key={idx}
                    className={`voice-bar ${active ? 'active' : ''}`}
                    style={{ height: `${heightPx}px` }}
                  />
                );
              })}
            </div>

            {onToggleTranscribe && (
              <button
                type="button"
                className={`voice-transcribe-btn ${isExpanded ? 'is-expanded' : ''}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleTranscribe();
                }}
                title={isExpanded ? 'Свернуть расшифровку' : 'Расшифровать голосовое (Telegram)'}
                aria-label={isExpanded ? 'Свернуть расшифровку' : 'Расшифровать голосовое'}
              >
                {transcription?.loading ? (
                  <span className="td-mini-spinner" aria-hidden="true" />
                ) : isExpanded ? (
                  <IconChevronUp size={13} />
                ) : (
                  <IconTranscribe size={14} />
                )}
              </button>
            )}
          </div>

          <div className="voice-meta-row">
            {mediaUnread && !outgoing && (
              <span
                className="voice-unread-dot"
                title="Непрослушанное голосовое сообщение"
                aria-label="Непрослушанное"
              />
            )}
            <span className="voice-duration-text">
              {errored
                ? 'Формат недоступен'
                : playing || currentTime > 0
                  ? `${formatSecs(currentTime)} / ${formatSecs(displayDuration)}`
                  : displayDuration > 0
                    ? `${formatSecs(displayDuration)}${sizeBytes && sizeBytes > 0 ? `, ${formatByteSize(sizeBytes)}` : ''}`
                    : sizeBytes && sizeBytes > 0
                      ? `Голосовое · ${formatByteSize(sizeBytes)}`
                      : 'Голосовое'}
            </span>
            {inlineMeta && <span className="msg-meta is-voice-inline">{inlineMeta}</span>}
          </div>
        </div>
      </div>

      {isExpanded && transcription && (
        <div className={`voice-transcription-box ${transcription.error ? 'is-error' : ''}`}>
          {transcription.error
            ? transcription.error
            : transcription.text
              ? (
                  <>
                    <span>{transcription.text}</span>
                    {transcription.pending && (
                      <span className="voice-transcribe-pending"> ...</span>
                    )}
                  </>
                )
              : transcription.loading || transcription.pending
                ? 'Расшифровка аудио...'
                : 'Текст не распознан'}
        </div>
      )}
    </div>
  );
};

export const VoiceNotePlayer = React.memo(VoiceNotePlayerInner);
