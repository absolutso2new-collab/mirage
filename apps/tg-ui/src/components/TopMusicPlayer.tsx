import React, { useCallback, useEffect, useRef, useState } from 'react';
import { MusicTrack } from '../types/mirage';
import { CachedImg } from './CachedImg';
import { pauseOtherMediaElements } from '../utils/presenceStatus';
import { globalAudioStore } from '../audio/globalAudioStore';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import {
  IconChevronLeft,
  IconChevronRight,
  IconClose,
  IconMusic,
  IconPause,
  IconPlay,
  IconVolumeOff,
  IconVolumeOn,
} from './Icons';

export interface PlaybackStateSnapshot {
  trackId: string | null;
  isPlaying: boolean;
  isBuffering: boolean;
}

interface TopMusicPlayerProps {
  track: MusicTrack | null;
  toggleTick?: number;
  onClose: () => void;
  onNext?: () => void;
  onPrev?: () => void;
  onJumpToTrack?: (track: MusicTrack) => void;
  onPlaybackStateChange?: (state: PlaybackStateSnapshot) => void;
}

const SPEED_PRESETS: Array<{ rate: number; badge: string; label: string }> = [
  { rate: 0.5, badge: '0.5x', label: 'Медленно' },
  { rate: 1.0, badge: '1.0x', label: 'По умолчанию' },
  { rate: 1.2, badge: '1.2x', label: 'Ускоренно' },
  { rate: 1.5, badge: '1.5x', label: 'Быстро' },
  { rate: 1.7, badge: '1.7x', label: 'Очень быстро' },
  { rate: 2.0, badge: '2x', label: 'Сверхбыстро' },
];

function fmtAudioClock(secs: number, padMinutes = false): string {
  if (!Number.isFinite(secs) || secs < 0) return padMinutes ? '00:00' : '0:00';
  const total = Math.floor(secs);
  const m = Math.floor(total / 60);
  const s = total % 60;
  const mStr = padMinutes && m < 10 ? `0${m}` : String(m);
  return `${mStr}:${s < 10 ? '0' : ''}${s}`;
}

function fmtSpeedBadge(rate: number): string {
  const clean = Math.round(rate * 10) / 10;
  return Number.isInteger(clean) ? `${clean}X` : `${clean.toFixed(1)}X`;
}

const TopMusicPlayerInner: React.FC<TopMusicPlayerProps> = ({
  track,
  toggleTick = 0,
  onClose,
  onNext,
  onPrev,
  onJumpToTrack,
  onPlaybackStateChange,
}) => {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const pausingOthersRef = useRef<boolean>(false);
  const lastToggleTickRef = useRef<number>(toggleTick);
  const lastNonOneSpeedRef = useRef<number>(2.0);
  const progressHitRef = useRef<HTMLDivElement | null>(null);
  const progressRectRef = useRef<DOMRect | null>(null);
  const volCloseTimerRef = useRef<number | null>(null);
  const speedCloseTimerRef = useRef<number | null>(null);

  const initialGlobal = globalAudioStore.getState();
  const [isPlaying, setIsPlaying] = useState(false);
  const [isBuffering, setIsBuffering] = useState(false);
  const [isMuted, setIsMuted] = useState(initialGlobal.isMuted);
  const [volume, setVolume] = useState(initialGlobal.volume);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(track?.duration_secs || 0);
  const [speed, setSpeed] = useState<number>(initialGlobal.speed);
  const [coverFailed, setCoverFailed] = useState(false);

  const [volOpen, setVolOpen] = useState(false);
  const [speedOpen, setSpeedOpen] = useState(false);
  const [scrubbing, setScrubbing] = useState(false);
  const [scrubTime, setScrubTime] = useState<number | null>(null);
  const scrubbingRef = useRef(false);
  const wasPlayingBeforeScrubRef = useRef(false);
  const rampRafRef = useRef<number | null>(null);
  const playSeqRef = useRef(0);

  const volumeRef = useRef(volume);
  volumeRef.current = volume;
  const isMutedRef = useRef(isMuted);
  isMutedRef.current = isMuted;
  const speedRef = useRef(speed);
  speedRef.current = speed;
  const durationRef = useRef(duration);
  durationRef.current = duration;

  useEffect(() => {
    onPlaybackStateChange?.({
      trackId: track?.id ?? null,
      isPlaying,
      isBuffering,
    });
  }, [track?.id, isPlaying, isBuffering, onPlaybackStateChange]);

  const applyVolumeToEl = useCallback((vol: number, muted: boolean) => {
    const el = audioRef.current;
    if (!el) return;
    const clamped = Math.min(1, Math.max(0, vol));
    el.volume = clamped;
    el.muted = muted || clamped <= 0.001;
  }, []);

  const applySpeedToEl = useCallback((rate: number) => {
    const el = audioRef.current;
    if (!el) return;
    el.playbackRate = Math.min(2.5, Math.max(0.5, rate));
  }, []);

  const handleSetVolume = useCallback(
    (nextVol: number) => {
      const clamped = Math.min(1, Math.max(0, nextVol));
      const nextMuted = clamped <= 0.001;
      setVolume(clamped);
      setIsMuted(nextMuted);
      applyVolumeToEl(clamped, nextMuted);
      globalAudioStore.patchState({ volume: clamped, isMuted: nextMuted });
      try {
        localStorage.setItem('mirage_player_volume_v1', String(clamped));
      } catch {
        // ignore
      }
    },
    [applyVolumeToEl]
  );

  const handleToggleMute = useCallback(() => {
    const nextMuted = !isMutedRef.current;
    let targetVol = volumeRef.current;
    if (!nextMuted && targetVol <= 0.01) {
      targetVol = 0.6;
      setVolume(targetVol);
    }
    setIsMuted(nextMuted);
    applyVolumeToEl(targetVol, nextMuted);
    globalAudioStore.patchState({ volume: targetVol, isMuted: nextMuted });
  }, [applyVolumeToEl]);

  const handleSetSpeed = useCallback(
    (nextRate: number) => {
      const clamped = Math.round(Math.min(2.5, Math.max(0.5, nextRate)) * 10) / 10;
      if (Math.abs(clamped - 1) > 0.05) {
        lastNonOneSpeedRef.current = clamped;
      }
      setSpeed(clamped);
      applySpeedToEl(clamped);
      globalAudioStore.patchState({ speed: clamped });
      try {
        localStorage.setItem('mirage_player_speed_v1', String(clamped));
      } catch {
        // ignore
      }
    },
    [applySpeedToEl]
  );

  const handleSeekTo = useCallback((seconds: number) => {
    const el = audioRef.current;
    const maxDur = el && Number.isFinite(el.duration) && el.duration > 0 ? el.duration : durationRef.current;
    const clamped = maxDur > 0 ? Math.min(maxDur, Math.max(0, seconds)) : Math.max(0, seconds);
    if (el) {
      try {
        el.currentTime = clamped;
      } catch {
        // ignore seek before metadata
      }
    }
    setCurrentTime(clamped);
    globalAudioStore.patchState({ currentTime: clamped });
  }, []);

  const rampVolumeAfterSeek = useCallback(() => {
    const el = audioRef.current;
    if (!el) return;
    if (rampRafRef.current !== null) {
      window.cancelAnimationFrame(rampRafRef.current);
      rampRafRef.current = null;
    }
    const targetVol = isMutedRef.current ? 0 : Math.min(1, Math.max(0, volumeRef.current));
    if (targetVol <= 0.001) {
      el.volume = 0;
      el.muted = true;
      return;
    }
    el.muted = false;
    el.volume = 0;
    const t0 = performance.now();
    const step = (now: number) => {
      const ratio = Math.min(1, (now - t0) / 60);
      el.volume = targetVol * ratio;
      if (ratio < 1) {
        rampRafRef.current = window.requestAnimationFrame(step);
      } else {
        rampRafRef.current = null;
      }
    };
    rampRafRef.current = window.requestAnimationFrame(step);
  }, []);

  const clampSeek = useCallback((seconds: number): number => {
    const el = audioRef.current;
    const maxDur = el && Number.isFinite(el.duration) && el.duration > 0 ? el.duration : durationRef.current;
    return maxDur > 0 ? Math.min(maxDur, Math.max(0, seconds)) : Math.max(0, seconds);
  }, []);

  const handleBeginScrub = useCallback(
    (seconds: number) => {
      const clamped = clampSeek(seconds);
      const el = audioRef.current;
      if (!scrubbingRef.current) {
        wasPlayingBeforeScrubRef.current = Boolean(el && !el.paused);
        if (el && !el.paused) {
          el.pause();
        }
      }
      scrubbingRef.current = true;
      setScrubbing(true);
      setScrubTime(clamped);
      globalAudioStore.patchState({ isScrubbing: true, scrubTime: clamped });
    },
    [clampSeek]
  );

  const handleUpdateScrub = useCallback(
    (seconds: number) => {
      const clamped = clampSeek(seconds);
      scrubbingRef.current = true;
      setScrubbing(true);
      setScrubTime(clamped);
      globalAudioStore.patchState({ isScrubbing: true, scrubTime: clamped });
    },
    [clampSeek]
  );

  const handleCommitScrub = useCallback(
    (seconds: number) => {
      const clamped = clampSeek(seconds);
      const shouldResume = wasPlayingBeforeScrubRef.current;
      scrubbingRef.current = false;
      wasPlayingBeforeScrubRef.current = false;
      setScrubbing(false);
      setScrubTime(null);
      const el = audioRef.current;
      if (el) {
        try {
          el.currentTime = clamped;
        } catch {
          // ignore
        }
      }
      setCurrentTime(clamped);
      globalAudioStore.patchState({
        isScrubbing: false,
        scrubTime: null,
        currentTime: clamped,
      });
      if (el && shouldResume) {
        applySpeedToEl(speedRef.current);
        const seq = ++playSeqRef.current;
        el.play()
          .then(() => {
            if (playSeqRef.current !== seq) return;
            rampVolumeAfterSeek();
            setIsPlaying(true);
            setIsBuffering(false);
            globalAudioStore.patchState({ isPlaying: true, isBuffering: false });
          })
          .catch(() => {
            if (playSeqRef.current !== seq) return;
            applyVolumeToEl(volumeRef.current, isMutedRef.current);
          });
      }
    },
    [applySpeedToEl, applyVolumeToEl, clampSeek, rampVolumeAfterSeek]
  );

  const handleCancelScrub = useCallback(() => {
    const shouldResume = wasPlayingBeforeScrubRef.current;
    scrubbingRef.current = false;
    wasPlayingBeforeScrubRef.current = false;
    setScrubbing(false);
    setScrubTime(null);
    globalAudioStore.patchState({ isScrubbing: false, scrubTime: null });
    const el = audioRef.current;
    if (el && shouldResume) {
      const seq = ++playSeqRef.current;
      el.play()
        .then(() => {
          if (playSeqRef.current !== seq) return;
          rampVolumeAfterSeek();
          setIsPlaying(true);
          globalAudioStore.patchState({ isPlaying: true });
        })
        .catch(() => {});
    }
  }, [rampVolumeAfterSeek]);

  const togglePlay = useCallback(() => {
    const el = audioRef.current;
    if (!el) return;
    if (!el.paused) {
      playSeqRef.current++;
      el.pause();
      setIsPlaying(false);
      setIsBuffering(false);
      globalAudioStore.patchState({ isPlaying: false, isBuffering: false });
    } else {
      setIsBuffering(el.readyState < 3);
      applyVolumeToEl(volumeRef.current, isMutedRef.current);
      applySpeedToEl(speedRef.current);
      const seq = ++playSeqRef.current;
      el.play()
        .then(() => {
          if (playSeqRef.current !== seq) return;
          setIsPlaying(true);
          setIsBuffering(false);
          globalAudioStore.patchState({ isPlaying: true, isBuffering: false });
        })
        .catch(() => {
          if (playSeqRef.current !== seq) return;
          setIsPlaying(false);
          setIsBuffering(false);
          globalAudioStore.patchState({ isPlaying: false, isBuffering: false });
        });
    }
  }, [applySpeedToEl, applyVolumeToEl]);

  useEffect(() => {
    globalAudioStore.registerControls({
      seekTo: handleSeekTo,
      beginScrub: handleBeginScrub,
      updateScrub: handleUpdateScrub,
      commitScrub: handleCommitScrub,
      cancelScrub: handleCancelScrub,
      togglePlay,
      setSpeed: handleSetSpeed,
      setVolume: handleSetVolume,
      toggleMute: handleToggleMute,
    });
    return () => {
      globalAudioStore.registerControls(null);
    };
  }, [
    handleSeekTo,
    handleBeginScrub,
    handleUpdateScrub,
    handleCommitScrub,
    handleCancelScrub,
    handleSetSpeed,
    handleSetVolume,
    handleToggleMute,
    togglePlay,
  ]);

  useEffect(() => {
    const onExternalAudioPlay = (ev: Event) => {
      if (pausingOthersRef.current) return;
      const detail = (ev as CustomEvent<string>).detail;
      const el = audioRef.current;
      if (
        detail &&
        track &&
        detail !== track.url &&
        detail !== el?.src &&
        detail !== el?.currentSrc &&
        el
      ) {
        playSeqRef.current += 1;
        el.pause();
        setIsPlaying(false);
        setIsBuffering(false);
        globalAudioStore.patchState({ isPlaying: false, isBuffering: false });
      }
    };
    window.addEventListener('mirage:audio-play', onExternalAudioPlay);
    return () => window.removeEventListener('mirage:audio-play', onExternalAudioPlay);
  }, [track]);

  useEffect(() => {
    setCoverFailed(false);
    setVolOpen(false);
    setSpeedOpen(false);
    scrubbingRef.current = false;
    wasPlayingBeforeScrubRef.current = false;
    setScrubbing(false);
    setScrubTime(null);
    if (!track) {
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.removeAttribute('src');
        audioRef.current.load();
      }
      setIsPlaying(false);
      setIsBuffering(false);
      setCurrentTime(0);
      setDuration(0);
      globalAudioStore.patchState({
        trackId: null,
        kind: 'music',
        isPlaying: false,
        isBuffering: false,
        currentTime: 0,
        duration: 0,
      });
      return;
    }

    const kind = track.kind === 'voice' || track.kind === 'round_video' ? 'voice' : 'music';
    const initialDur = track.duration_secs || 0;
    setCurrentTime(0);
    setDuration(initialDur);
    setIsBuffering(true);
    setIsPlaying(false);
    globalAudioStore.patchState({
      trackId: track.id,
      kind,
      isPlaying: false,
      isBuffering: true,
      currentTime: 0,
      duration: initialDur,
    });

    const el = audioRef.current;
    let cancelled = false;
    const seq = ++playSeqRef.current;
    if (el) {
      el.src = track.url;
      el.preload = 'auto';
      applySpeedToEl(speedRef.current);
      applyVolumeToEl(volumeRef.current, isMutedRef.current);
      el.load();
      pausingOthersRef.current = true;
      try {
        window.dispatchEvent(new CustomEvent('mirage:audio-play', { detail: track.url }));
      } finally {
        pausingOthersRef.current = false;
      }
      el.play()
        .then(() => {
          if (cancelled || playSeqRef.current !== seq) return;
          setIsPlaying(true);
          setIsBuffering(false);
          globalAudioStore.patchState({ isPlaying: true, isBuffering: false });
        })
        .catch(() => {
          if (cancelled || playSeqRef.current !== seq) return;
          setIsPlaying(false);
          setIsBuffering(false);
          globalAudioStore.patchState({ isPlaying: false, isBuffering: false });
        });
    }
    return () => {
      cancelled = true;
      playSeqRef.current++;
      if (el) {
        el.pause();
        el.removeAttribute('src');
        el.load();
      }
    };
  }, [track?.id, track?.url, applySpeedToEl, applyVolumeToEl]);

  useEffect(() => {
    if (toggleTick === lastToggleTickRef.current) return;
    lastToggleTickRef.current = toggleTick;
    if (!track) return;
    togglePlay();
  }, [toggleTick, track, togglePlay]);

  useEffect(() => {
    return () => {
      if (volCloseTimerRef.current !== null) window.clearTimeout(volCloseTimerRef.current);
      if (speedCloseTimerRef.current !== null) window.clearTimeout(speedCloseTimerRef.current);
      if (rampRafRef.current !== null) window.cancelAnimationFrame(rampRafRef.current);
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.src = '';
      }
    };
  }, []);

  if (!track) return null;

  const isVoice = track.kind === 'voice' || track.kind === 'round_video';
  const displayTime = scrubTime !== null ? scrubTime : currentTime;
  const effectiveDuration = duration > 0 ? duration : (track.duration_secs || 0);
  const progressPct =
    effectiveDuration > 0 ? Math.min(100, Math.max(0, (displayTime / effectiveDuration) * 100)) : 0;
  const volumePct = isMuted ? 0 : Math.round(volume * 100);

  const computeTimeFromPointer = (clientX: number, refreshRect = false): number => {
    const rect =
      (!refreshRect && progressRectRef.current) ||
      progressHitRef.current?.getBoundingClientRect() ||
      null;
    if (!rect || rect.width <= 0 || effectiveDuration <= 0) return 0;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return ratio * effectiveDuration;
  };

  const openVolMenu = () => {
    if (volCloseTimerRef.current !== null) {
      window.clearTimeout(volCloseTimerRef.current);
      volCloseTimerRef.current = null;
    }
    setSpeedOpen(false);
    setVolOpen(true);
  };
  const scheduleCloseVolMenu = () => {
    if (volCloseTimerRef.current !== null) window.clearTimeout(volCloseTimerRef.current);
    volCloseTimerRef.current = window.setTimeout(() => setVolOpen(false), 160);
  };

  const openSpeedMenu = () => {
    if (speedCloseTimerRef.current !== null) {
      window.clearTimeout(speedCloseTimerRef.current);
      speedCloseTimerRef.current = null;
    }
    setVolOpen(false);
    setSpeedOpen(true);
  };
  const scheduleCloseSpeedMenu = () => {
    if (speedCloseTimerRef.current !== null) window.clearTimeout(speedCloseTimerRef.current);
    speedCloseTimerRef.current = window.setTimeout(() => setSpeedOpen(false), 160);
  };

  return (
    <div
      className={`td-top-media-bar ${isVoice ? 'is-voice' : 'is-music'} ${isPlaying ? 'is-playing' : ''} ${isBuffering ? 'is-buffering' : ''} ${scrubbing ? 'is-scrubbing' : ''}`}
      role="region"
      aria-label={isVoice ? 'Плеер голосовых сообщений' : 'Аудиоплеер'}
    >
      <audio
        ref={audioRef}
        onLoadStart={() => {
          setIsBuffering(true);
          globalAudioStore.patchState({ isBuffering: true });
        }}
        onWaiting={() => {
          setIsBuffering(true);
          globalAudioStore.patchState({ isBuffering: true });
        }}
        onCanPlay={() => {
          applySpeedToEl(speedRef.current);
          applyVolumeToEl(volumeRef.current, isMutedRef.current);
          setIsBuffering(false);
          globalAudioStore.patchState({ isBuffering: false });
        }}
        onLoadedMetadata={() => {
          const el = audioRef.current;
          if (!el) return;
          applySpeedToEl(speedRef.current);
          applyVolumeToEl(volumeRef.current, isMutedRef.current);
          if (Number.isFinite(el.duration) && el.duration > 0) {
            setDuration(el.duration);
            globalAudioStore.patchState({ duration: el.duration });
          }
        }}
        onPlaying={() => {
          applySpeedToEl(speedRef.current);
          applyVolumeToEl(volumeRef.current, isMutedRef.current);
          pausingOthersRef.current = true;
          try {
            pauseOtherMediaElements(audioRef.current);
          } finally {
            pausingOthersRef.current = false;
          }
          setIsPlaying(true);
          setIsBuffering(false);
          globalAudioStore.patchState({ isPlaying: true, isBuffering: false });
        }}
        onPause={() => {
          setIsPlaying(false);
          globalAudioStore.patchState({ isPlaying: false });
        }}
        onError={() => {
          setIsPlaying(false);
          setIsBuffering(false);
          globalAudioStore.patchState({ isPlaying: false, isBuffering: false });
        }}
        onTimeUpdate={() => {
          const el = audioRef.current;
          if (!el || scrubbing) return;
          const nextTime = el.currentTime;
          const nextDur =
            Number.isFinite(el.duration) && el.duration > 0 ? el.duration : durationRef.current;
          setCurrentTime(nextTime);
          if (nextDur !== durationRef.current) {
            setDuration(nextDur);
          }
          globalAudioStore.patchState({
            currentTime: nextTime,
            duration: nextDur,
          });
        }}
        onEnded={() => {
          if (onNext) {
            onNext();
          } else {
            setIsPlaying(false);
            setCurrentTime(0);
            globalAudioStore.patchState({ isPlaying: false, currentTime: 0 });
          }
        }}
      />

      <div className="td-top-media-controls">
        {onPrev && (
          <button
            type="button"
            className="td-top-media-btn"
            onClick={onPrev}
            title="Предыдущий"
            aria-label="Предыдущий"
          >
            <IconChevronLeft size={16} />
          </button>
        )}
        <button
          type="button"
          className="td-top-media-play"
          onClick={togglePlay}
          title={isBuffering ? 'Загрузка...' : isPlaying ? 'Пауза' : 'Воспроизвести'}
          aria-label={isPlaying ? 'Пауза' : 'Воспроизвести'}
        >
          {isBuffering ? (
            <span className="td-mini-spinner" aria-hidden="true" />
          ) : (
            <span className={`td-play-morph ${isPlaying ? 'is-playing' : 'is-paused'}`}>
              {isPlaying ? <IconPause size={14} /> : <IconPlay size={14} />}
            </span>
          )}
        </button>
        {onNext && (
          <button
            type="button"
            className="td-top-media-btn"
            onClick={onNext}
            title="Следующий"
            aria-label="Следующий"
          >
            <IconChevronRight size={16} />
          </button>
        )}
      </div>

      <button
        type="button"
        className={`td-top-media-meta ${track.chat_id && track.message_id ? 'is-clickable' : ''}`}
        onClick={() => {
          if (track.chat_id && track.message_id) {
            onJumpToTrack?.(track);
          }
        }}
        title={track.chat_id && track.message_id ? 'Перейти к сообщению в чате' : undefined}
      >
        {!isVoice && (
          <span className="td-top-media-cover">
            {track.cover_url && !coverFailed ? (
              <CachedImg
                src={track.cover_url}
                alt=""
                negativeOn404
                onResolveError={() => setCoverFailed(true)}
              />
            ) : (
              <IconMusic size={13} />
            )}
          </span>
        )}
        {!isVoice && isPlaying && (
          <span className="td-eq-bars" aria-hidden="true">
            <i />
            <i />
            <i />
          </span>
        )}
        <span className="td-top-media-title">
          {renderTextWithAppleEmojis(track.title, 14, `tmt_${track.id}`)}
        </span>
        {isVoice ? (
          track.subtitle && <span className="td-top-media-voice-date">{track.subtitle}</span>
        ) : (
          track.artist && (
            <>
              <span className="td-top-media-dash">—</span>
              <span className="td-top-media-artist">{track.artist}</span>
            </>
          )
        )}
        {isBuffering && <span className="td-top-media-status">Загрузка...</span>}
      </button>

      <div className="td-top-media-right">
        <span className="td-top-media-time">
          {isVoice
            ? fmtAudioClock(displayTime, true)
            : `${fmtAudioClock(displayTime)}${effectiveDuration > 0 ? ` / ${fmtAudioClock(effectiveDuration)}` : ''}`}
        </span>

        {/* Volume icon + vertical slider popover */}
        <div
          className="td-volume-wrap"
          onMouseEnter={openVolMenu}
          onMouseLeave={scheduleCloseVolMenu}
          onWheel={(e) => {
            e.preventDefault();
            const delta = e.deltaY < 0 ? 0.05 : -0.05;
            handleSetVolume((isMuted ? 0 : volume) + delta);
          }}
        >
          <button
            type="button"
            className="td-top-media-btn"
            onClick={handleToggleMute}
            onFocus={openVolMenu}
            title={`Громкость: ${volumePct}%`}
            aria-label={`Громкость: ${volumePct}%`}
          >
            {isMuted || volume <= 0.01 ? <IconVolumeOff size={15} /> : <IconVolumeOn size={15} />}
          </button>

          {volOpen && (
            <div
              className="td-volume-popover"
              onMouseEnter={openVolMenu}
              onMouseLeave={scheduleCloseVolMenu}
            >
              <span className="td-volume-pct">{volumePct}%</span>
              <div className="td-volume-slider-box">
                <input
                  type="range"
                  className="td-range-slider td-range-slider-vertical"
                  aria-label="Громкость воспроизведения"
                  aria-valuetext={`${volumePct}%`}
                  min={0}
                  max={100}
                  step={1}
                  value={volumePct}
                  style={
                    {
                      '--control-value': volumePct,
                      '--attr-min': 0,
                      '--attr-max': 100,
                    } as React.CSSProperties
                  }
                  onChange={(e) => handleSetVolume(Number(e.target.value) / 100)}
                />
              </div>
            </div>
          )}
        </div>

        {/* Speed button + Telegram Desktop speed dropdown */}
        <div
          className="td-speed-wrap"
          onMouseEnter={openSpeedMenu}
          onMouseLeave={scheduleCloseSpeedMenu}
        >
          <button
            type="button"
            className={`voice-rate-pill td-top-speed-btn ${Math.abs(speed - 1) > 0.05 ? 'is-boosted' : ''}`}
            onClick={() => {
              if (Math.abs(speed - 1) > 0.05) {
                handleSetSpeed(1.0);
              } else {
                handleSetSpeed(lastNonOneSpeedRef.current || 2.0);
              }
            }}
            onFocus={openSpeedMenu}
            title="Скорость воспроизведения"
            aria-label={`Скорость воспроизведения ${speed.toFixed(1)}x`}
          >
            {fmtSpeedBadge(speed)}
          </button>

          {speedOpen && (
            <div
              className="td-speed-popover"
              onMouseEnter={openSpeedMenu}
              onMouseLeave={scheduleCloseSpeedMenu}
            >
              <div className="td-speed-slider-head">
                <span className="td-speed-slider-val">{speed.toFixed(1)}x</span>
                <input
                  type="range"
                  className="td-range-slider"
                  aria-label="Скорость воспроизведения"
                  aria-valuetext={`${speed.toFixed(1)}x`}
                  min={0.5}
                  max={2.5}
                  step={0.1}
                  value={speed}
                  style={
                    {
                      '--control-value': speed,
                      '--attr-min': 0.5,
                      '--attr-max': 2.5,
                    } as React.CSSProperties
                  }
                  onChange={(e) => handleSetSpeed(Number(e.target.value))}
                />
              </div>
              <div className="td-speed-presets">
                {SPEED_PRESETS.map((preset) => {
                  const active = Math.abs(speed - preset.rate) < 0.05;
                  return (
                    <button
                      key={preset.badge}
                      type="button"
                      className={`td-speed-preset-row ${active ? 'active' : ''}`}
                      onClick={() => {
                        handleSetSpeed(preset.rate);
                        setSpeedOpen(false);
                      }}
                    >
                      <span className="td-speed-preset-badge">{preset.badge}</span>
                      <span className="td-speed-preset-label">{preset.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        <button
          type="button"
          className="td-top-media-btn"
          onClick={onClose}
          title="Закрыть плеер"
          aria-label="Закрыть плеер"
        >
          <IconClose size={15} />
        </button>
      </div>

      {/* Scrubbable progress track along bottom edge */}
      <div
        ref={progressHitRef}
        className="td-top-media-progress-hit"
        role="slider"
        aria-label="Перемотка"
        aria-valuemin={0}
        aria-valuemax={Math.round(effectiveDuration)}
        aria-valuenow={Math.round(displayTime)}
        onPointerDown={(e) => {
          if (!effectiveDuration) return;
          e.preventDefault();
          progressRectRef.current = progressHitRef.current?.getBoundingClientRect() ?? null;
          e.currentTarget.setPointerCapture(e.pointerId);
          const nextT = computeTimeFromPointer(e.clientX);
          handleBeginScrub(nextT);
        }}
        onPointerMove={(e) => {
          if (!scrubbingRef.current || !effectiveDuration) return;
          const nextT = computeTimeFromPointer(e.clientX);
          handleUpdateScrub(nextT);
        }}
        onPointerUp={(e) => {
          if (!scrubbingRef.current) return;
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            e.currentTarget.releasePointerCapture(e.pointerId);
          }
          const nextT = computeTimeFromPointer(e.clientX);
          progressRectRef.current = null;
          handleCommitScrub(nextT);
        }}
        onPointerCancel={() => {
          progressRectRef.current = null;
          if (scrubbingRef.current) {
            handleCancelScrub();
          }
        }}
      >
        <div className="td-top-media-progress-track">
          <div
            className="td-top-media-progress-fill"
            style={{ transform: `scaleX(${Math.min(1, Math.max(0, progressPct / 100))})` }}
          />
        </div>
        {scrubbing && scrubTime !== null && (
          <div
            className="td-top-media-scrub-tip"
            style={{ left: `${Math.min(96, Math.max(4, progressPct))}%` }}
          >
            {fmtAudioClock(scrubTime, isVoice)}
          </div>
        )}
      </div>
    </div>
  );
};

export const TopMusicPlayer = React.memo(TopMusicPlayerInner);
