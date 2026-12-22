import React, { useEffect, useRef, useState } from 'react';
import { IconPlay, IconVolumeOff, IconVolumeOn } from './Icons';
import { isWindowActive, subscribeWindowActivity } from '../utils/windowActivity';
import { globalAudioStore, type GlobalAudioSnapshot } from '../audio/globalAudioStore';

export interface RoundVideoPlayerProps {
  src: string;
  poster?: string;
  durationSecs?: number | null;
  trackId?: string;
  onPlayGlobal?: (trackId: string) => void;
  outgoing?: boolean;
  mediaUnread?: boolean;
}

const roundVisibilityCallbacks = new Map<Element, (visible: boolean) => void>();
let sharedRoundObserver: IntersectionObserver | null = null;

function observeRoundVisibility(el: Element, cb: (visible: boolean) => void): () => void {
  roundVisibilityCallbacks.set(el, cb);
  if (!sharedRoundObserver && typeof IntersectionObserver !== 'undefined') {
    sharedRoundObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const fn = roundVisibilityCallbacks.get(entry.target);
          if (fn) fn(entry.isIntersecting);
        }
      },
      { threshold: 0.2 }
    );
  }
  sharedRoundObserver?.observe(el);
  return () => {
    roundVisibilityCallbacks.delete(el);
    sharedRoundObserver?.unobserve(el);
  };
}

export const RoundVideoPlayer: React.FC<RoundVideoPlayerProps> = ({
  src,
  poster,
  durationSecs,
  trackId,
  onPlayGlobal,
  outgoing = false,
  mediaUnread = false,
}) => {
  const shellRef = useRef<HTMLDivElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const silentCircleRef = useRef<SVGCircleElement | null>(null);
  const [muted, setMuted] = useState(true);
  const [userPaused, setUserPaused] = useState(false);
  const [isActiveAudio, setIsActiveAudio] = useState(false);
  const [playbackSnap, setPlaybackSnap] = useState<GlobalAudioSnapshot | null>(null);
  const [duration, setDuration] = useState(durationSecs && durationSecs > 0 ? durationSecs : 0);
  const [errored, setErrored] = useState(false);
  const effectiveTrackId = trackId || `round_${src}`;

  useEffect(() => {
    setErrored(false);
    setUserPaused(false);
    setDuration(durationSecs && durationSecs > 0 ? durationSecs : 0);
    if (silentCircleRef.current) {
      silentCircleRef.current.style.strokeDashoffset = String(2 * Math.PI * 118.5);
    }
  }, [src, durationSecs]);

  useEffect(() => {
    const syncInitial = () => {
      const cur = globalAudioStore.getState();
      if (cur.trackId === effectiveTrackId) {
        setIsActiveAudio(true);
        setPlaybackSnap(cur);
      } else {
        setIsActiveAudio(false);
        setPlaybackSnap(null);
      }
    };
    syncInitial();
    return globalAudioStore.subscribeTrack(effectiveTrackId, (snap) => {
      setIsActiveAudio(snap.trackId === effectiveTrackId);
      setPlaybackSnap(snap);
    });
  }, [effectiveTrackId]);

  useEffect(() => {
    const vid = videoRef.current;
    if (!vid) return;
    return () => {
      if (!vid.paused) vid.pause();
      vid.removeAttribute('src');
      vid.load();
    };
  }, []);

  useEffect(() => {
    const vid = videoRef.current;
    if (!vid) return;
    if (isActiveAudio && playbackSnap) {
      // Global player owns audio & top bar: keep round video muted and synced!
      vid.muted = true;
      setMuted(false);
      if (Number.isFinite(playbackSnap.speed) && vid.playbackRate !== playbackSnap.speed) {
        vid.playbackRate = playbackSnap.speed;
      }
      const syncTargetTime =
        playbackSnap.isScrubbing && playbackSnap.scrubTime !== null
          ? playbackSnap.scrubTime
          : playbackSnap.currentTime;
      if (
        Number.isFinite(syncTargetTime) &&
        syncTargetTime >= 0 &&
        Math.abs(vid.currentTime - syncTargetTime) > (playbackSnap.isScrubbing ? 0.08 : 0.35)
      ) {
        try {
          vid.currentTime = syncTargetTime;
        } catch {
          // ignore seek errors before metadata
        }
      }
      if (playbackSnap.isScrubbing) {
        if (!vid.paused) vid.pause();
      } else if (playbackSnap.isPlaying) {
        setUserPaused(false);
        if (vid.paused) void vid.play().catch(() => {});
      } else if (!playbackSnap.isBuffering) {
        setUserPaused(true);
        if (!vid.paused) vid.pause();
      }
    } else if (!isActiveAudio) {
      vid.muted = true;
      vid.playbackRate = 1;
      setMuted(true);
      setUserPaused(false);
    }
  }, [isActiveAudio, playbackSnap]);

  useEffect(() => {
    const shell = shellRef.current;
    const vid = videoRef.current;
    if (!shell || !vid) return;
    let inView = true;
    const syncPlayback = () => {
      if (isActiveAudio) {
        // Controlled strictly by global player when audio is active
        return;
      }
      if (!isWindowActive() || !inView || errored || userPaused) {
        if (!vid.paused) vid.pause();
      } else if (vid.paused) {
        void vid.play().catch(() => {});
      }
    };
    const stopObs = observeRoundVisibility(shell, (vis) => {
      inView = vis;
      syncPlayback();
    });
    const unsubActivity = subscribeWindowActivity(() => syncPlayback());
    syncPlayback();
    return () => {
      stopObs();
      unsubActivity();
    };
  }, [src, errored, userPaused, isActiveAudio]);

  const handleShellClick = () => {
    const v = videoRef.current;
    if (!v) return;
    if (onPlayGlobal) {
      if (!isActiveAudio) {
        setUserPaused(false);
        onPlayGlobal(effectiveTrackId);
      } else {
        globalAudioStore.togglePlay();
      }
      return;
    }
    if (muted) {
      v.muted = false;
      setMuted(false);
      setUserPaused(false);
      if (v.paused) void v.play().catch(() => {});
    } else if (!v.paused) {
      v.pause();
      setUserPaused(true);
    } else {
      setUserPaused(false);
      void v.play().catch(() => {});
    }
  };

  const size = 240;
  const stroke = 3;
  const r = (size - stroke) / 2;
  const circ = 2 * Math.PI * r;
  const effectiveDuration = duration > 0 ? duration : (durationSecs && durationSecs > 0 ? durationSecs : 0);
  const displayRemaining =
    isActiveAudio && playbackSnap && effectiveDuration > 0
      ? Math.max(0, effectiveDuration - playbackSnap.currentTime)
      : effectiveDuration;
  const videoSrc = src.includes('#') ? src : `${src}#t=0.1`;

  const fmt = (sec: number) => {
    const m = Math.floor(sec / 60);
    const s = Math.floor(sec % 60);
    return `${m < 10 ? '0' : ''}${m}:${s < 10 ? '0' : ''}${s}`;
  };

  if (errored) {
    return (
      <div className="round-video-fallback">
        <span>Видеосообщение недоступно</span>
      </div>
    );
  }

  return (
    <div ref={shellRef} className="round-video-root">
      <div
        className={`round-video-shell ${isActiveAudio ? 'is-active' : ''} ${userPaused ? 'is-paused' : ''}`}
        onClick={handleShellClick}
        title={isActiveAudio ? (userPaused ? 'Продолжить воспроизведение' : 'Поставить на паузу') : 'Нажмите для воспроизведения со звуком'}
      >
        <video
          ref={videoRef}
          src={videoSrc}
          poster={poster}
          preload="metadata"
          autoPlay
          loop={!isActiveAudio}
          muted
          playsInline
          data-round-active={isActiveAudio ? 'true' : undefined}
          className="round-video-el"
          onLoadedMetadata={(e) => {
            const d = e.currentTarget.duration;
            if (Number.isFinite(d) && d > 0) setDuration(d);
          }}
          onTimeUpdate={(e) => {
            if (isActiveAudio) return;
            const d = e.currentTarget.duration;
            if (Number.isFinite(d) && d > 0 && silentCircleRef.current) {
              const p = Math.min(1, Math.max(0, e.currentTarget.currentTime / d));
              silentCircleRef.current.style.strokeDashoffset = String(circ * (1 - p));
            }
          }}
          onError={() => setErrored(true)}
        />

        {isActiveAudio && playbackSnap && effectiveDuration > 0 && (() => {
          const audioProg = Math.min(1, Math.max(0, playbackSnap.currentTime / effectiveDuration));
          const audioDash = circ * (1 - audioProg);
          return (
            <svg className="round-video-ring" width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
              <circle
                cx={size / 2}
                cy={size / 2}
                r={r}
                fill="none"
                stroke="rgba(255,255,255,0.16)"
                strokeWidth={stroke}
              />
              <circle
                cx={size / 2}
                cy={size / 2}
                r={r}
                fill="none"
                stroke="var(--tg-accent)"
                strokeWidth={stroke}
                strokeDasharray={circ}
                strokeDashoffset={audioDash}
                strokeLinecap="round"
                transform={`rotate(-90 ${size / 2} ${size / 2})`}
              />
            </svg>
          );
        })()}

        {!isActiveAudio && (
          <svg className="round-video-ring" width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
            <circle
              cx={size / 2}
              cy={size / 2}
              r={r}
              fill="none"
              stroke="rgba(255,255,255,0.16)"
              strokeWidth={stroke}
            />
            <circle
              ref={silentCircleRef}
              cx={size / 2}
              cy={size / 2}
              r={r}
              fill="none"
              stroke="var(--tg-accent)"
              strokeWidth={stroke}
              strokeDasharray={circ}
              strokeDashoffset={circ}
              strokeLinecap="round"
              transform={`rotate(-90 ${size / 2} ${size / 2})`}
            />
          </svg>
        )}

        <div
          className={`round-pause-indicator ${userPaused && !(isActiveAudio && playbackSnap?.isScrubbing) ? 'is-visible' : 'is-hidden'}`}
          aria-hidden="true"
        >
          <IconPlay size={24} />
        </div>
      </div>

      <div className="round-video-badge">
        {muted ? <IconVolumeOff size={12} /> : <IconVolumeOn size={12} />}
        <span>{effectiveDuration > 0 ? fmt(displayRemaining) : 'Кружок'}</span>
        {mediaUnread && !outgoing && (
          <span
            className="round-unread-dot"
            title="Непросмотренное видеосообщение"
            aria-label="Непросмотрено"
          />
        )}
      </div>
    </div>
  );
};
