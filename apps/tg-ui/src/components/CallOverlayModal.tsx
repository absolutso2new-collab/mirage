import React, { useEffect, useRef, useState } from 'react';
import { ActiveCallSession, NoiseSuppressionLevel } from '../types/mirage';
import { CallMediaDeviceOption, listCallMediaDevices } from '../calls/webrtcCallEngine';
import { Avatar } from './Avatar';
import { AppleEmoji } from './AppleEmoji';
import {
  IconCheck,
  IconClose,
  IconMaximize,
  IconMic,
  IconMicOff,
  IconMinimize,
  IconMonitor,
  IconPhone,
  IconPhoneHangup,
  IconSettings,
  IconShield,
  IconVideo,
  IconVideoOff,
} from './Icons';

function formatCallTimer(startedAtMs: number, nowMs: number): string {
  const totalSecs = Math.max(0, Math.floor((nowMs - startedAtMs) / 1000));
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${mins < 10 ? '0' : ''}${mins}:${secs < 10 ? '0' : ''}${secs}`;
}

export interface ActiveCallBarProps {
  call: ActiveCallSession | null;
  onRestore: () => void;
  onToggleMute: () => void;
  onToggleCamera?: () => void;
  onHangup: () => void;
}

export const ActiveCallBar: React.FC<ActiveCallBarProps> = ({
  call,
  onRestore,
  onToggleMute,
  onToggleCamera,
  onHangup,
}) => {
  const [nowMs, setNowMs] = useState(() => Date.now());

  const callIdForTimer = call?.callIdStr;
  const callStateForTimer = call?.state;
  const isMinimizedForTimer = call?.isMinimized;

  useEffect(() => {
    if (!callIdForTimer || !isMinimizedForTimer || callStateForTimer !== 'active') return;
    let id: number | null = null;
    const stop = () => {
      if (id !== null) {
        window.clearInterval(id);
        id = null;
      }
    };
    const start = () => {
      if (document.hidden || id !== null) return;
      setNowMs(Date.now());
      id = window.setInterval(() => {
        if (!document.hidden) setNowMs(Date.now());
      }, 1000);
    };
    const onVisibility = () => {
      if (document.hidden) stop();
      else start();
    };
    start();
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      stop();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [callIdForTimer, isMinimizedForTimer, callStateForTimer]);

  if (!call || !call.isMinimized) return null;

  const statusLabel =
    call.state === 'requesting'
      ? 'создание канала...'
      : call.state === 'waiting'
        ? 'ожидание ответа...'
        : call.state === 'ringing'
          ? 'идёт вызов...'
          : call.state === 'incoming'
            ? 'входящий звонок...'
            : call.state === 'connecting'
              ? 'защищённое соединение...'
              : formatCallTimer(call.startedAt, nowMs);

  return (
    <div className="td-active-call-bar" role="region" aria-label="Активный звонок">
      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
        <button
          type="button"
          className={`td-call-bar-btn ${call.isMuted ? 'is-muted' : ''}`}
          onClick={onToggleMute}
          title={call.isMuted ? 'Включить микрофон' : 'Выключить микрофон'}
        >
          {call.isMuted ? <IconMicOff size={15} /> : <IconMic size={15} />}
          <span>{call.isMuted ? 'Выкл.' : 'Микрофон'}</span>
        </button>

        {onToggleCamera && call.state === 'active' && (
          <button
            type="button"
            className={`td-call-bar-btn ${call.isCameraOn ? 'is-cam-on' : ''}`}
            onClick={onToggleCamera}
            title={call.isCameraOn ? 'Выключить видео' : 'Включить видео'}
          >
            {call.isCameraOn ? <IconVideo size={15} /> : <IconVideoOff size={15} />}
            <span>{call.isCameraOn ? 'Видео вкл.' : 'Видео'}</span>
          </button>
        )}
      </div>

      <button
        type="button"
        className="td-call-bar-center"
        onClick={onRestore}
        title="Развернуть окно звонка"
      >
        <span className="td-call-bar-live-dot" />
        <span className="td-call-bar-peer">{call.peerTitle}</span>
        <span className="td-call-bar-sep">·</span>
        <span className="td-call-bar-timer">{statusLabel}</span>
      </button>

      <button
        type="button"
        className="td-call-bar-hangup"
        onClick={onHangup}
        title="Завершить звонок"
      >
        <IconPhoneHangup size={15} />
        <span>Завершить</span>
      </button>
    </div>
  );
};

export interface CallOverlayModalProps {
  call: ActiveCallSession | null;
  localStream: MediaStream | null;
  remoteStream: MediaStream | null;
  audioLevel?: number;
  subscribeAudioLevel?: (fn: (level: number) => void) => () => void;
  onMeterActiveChange?: (active: boolean) => void;
  onMinimize: () => void;
  onHangup: () => void;
  onAcceptIncoming?: (withVideo: boolean) => void;
  onToggleMute: () => void;
  onToggleCamera: () => void;
  onToggleScreen: () => void;
  onCycleRnnoise: () => void;
  onSwitchAudioDevice?: (deviceId: string) => void;
  onSwitchVideoDevice?: (deviceId: string) => void;
  preferredMicId?: string | null;
  preferredSpeakerId?: string | null;
}

const RNNOISE_LABELS: Record<NoiseSuppressionLevel, string> = {
  off: 'Шумоподавление: Выкл',
  soft: 'RNNoise: Мягкий',
  max: 'RNNoise: Максимум',
};

export const CallOverlayModal: React.FC<CallOverlayModalProps> = ({
  call,
  localStream,
  remoteStream,
  audioLevel = 0,
  subscribeAudioLevel,
  onMeterActiveChange,
  onMinimize,
  onHangup,
  onAcceptIncoming,
  onToggleMute,
  onToggleCamera,
  onToggleScreen,
  onCycleRnnoise,
  onSwitchAudioDevice,
  onSwitchVideoDevice,
  preferredMicId,
  preferredSpeakerId,
}) => {
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [showKeyHint, setShowKeyHint] = useState(false);
  const [devicesOpen, setDevicesOpen] = useState(false);
  const [devices, setDevices] = useState<CallMediaDeviceOption[]>([]);
  const [selectedMicId, setSelectedMicId] = useState<string>(preferredMicId || '');
  const [selectedCamId, setSelectedCamId] = useState<string>('');
  const [selectedSpeakerId, setSelectedSpeakerId] = useState<string>(preferredSpeakerId || '');
  const [controlsVisible, setControlsVisible] = useState(true);
  const [isFullscreen, setIsFullscreen] = useState(false);

  const windowRef = useRef<HTMLDivElement | null>(null);
  const hideTimerRef = useRef<number | null>(null);
  const localVideoRef = useRef<HTMLVideoElement | null>(null);
  const remoteVideoRef = useRef<HTMLVideoElement | null>(null);
  const remoteAudioRef = useRef<HTMLAudioElement | null>(null);
  const outerRingRef = useRef<HTMLSpanElement | null>(null);
  const innerRingRef = useRef<HTMLSpanElement | null>(null);

  const callIdForTimer = call?.callIdStr;
  const callStateForTimer = call?.state;
  const isMinimizedForTimer = call?.isMinimized;
  const isCallMuted = Boolean(call?.isMuted);

  useEffect(() => {
    if (!callIdForTimer || isMinimizedForTimer || callStateForTimer !== 'active') return;
    let id: number | null = null;
    const stop = () => {
      if (id !== null) {
        window.clearInterval(id);
        id = null;
      }
    };
    const start = () => {
      if (document.hidden || id !== null) return;
      setNowMs(Date.now());
      id = window.setInterval(() => {
        if (!document.hidden) setNowMs(Date.now());
      }, 1000);
    };
    const onVisibility = () => {
      if (document.hidden) stop();
      else start();
    };
    start();
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      stop();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [callIdForTimer, isMinimizedForTimer, callStateForTimer]);

  useEffect(() => {
    const active =
      Boolean(callIdForTimer) &&
      !isMinimizedForTimer &&
      callStateForTimer === 'active' &&
      !isCallMuted;
    onMeterActiveChange?.(active);
    if (!subscribeAudioLevel) return;
    const applyScale = (lvl: number) => {
      const inner = active ? 1 + Math.min(0.18, lvl * 0.32) : 1;
      const outer = active ? 1 + Math.min(0.28, lvl * 0.48) : 1;
      if (innerRingRef.current) {
        innerRingRef.current.style.transform = `scale(${inner.toFixed(3)})`;
      }
      if (outerRingRef.current) {
        outerRingRef.current.style.transform = `scale(${outer.toFixed(3)})`;
      }
    };
    applyScale(0);
    const unsub = subscribeAudioLevel(applyScale);
    return () => {
      unsub();
      onMeterActiveChange?.(false);
    };
  }, [callIdForTimer, isMinimizedForTimer, callStateForTimer, isCallMuted, subscribeAudioLevel, onMeterActiveChange]);

  useEffect(() => {
    if (!devicesOpen) return;
    void listCallMediaDevices().then(setDevices);
  }, [devicesOpen]);

  useEffect(() => {
    if (!call || call.isMinimized) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (devicesOpen) {
          setDevicesOpen(false);
        } else if (showKeyHint) {
          setShowKeyHint(false);
        } else if (call.state !== 'incoming') {
          onMinimize();
        }
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [call, devicesOpen, showKeyHint, onMinimize]);

  useEffect(() => {
    const el = localVideoRef.current;
    if (!el) return;
    if (localStream && localStream.getVideoTracks().length > 0) {
      el.srcObject = localStream;
      void el.play().catch(() => {});
    } else {
      el.srcObject = null;
    }
    return () => {
      el.srcObject = null;
    };
  }, [localStream, call?.isCameraOn, call?.isScreenSharing, call?.isMinimized]);

  useEffect(() => {
    setSelectedMicId(preferredMicId || '');
  }, [preferredMicId]);

  useEffect(() => {
    setSelectedSpeakerId(preferredSpeakerId || '');
  }, [preferredSpeakerId]);

  useEffect(() => {
    const el = remoteAudioRef.current as (HTMLAudioElement & {
      setSinkId?: (id: string) => Promise<void>;
    }) | null;
    if (el?.setSinkId && selectedSpeakerId) {
      void el.setSinkId(selectedSpeakerId).catch(() => {});
    }
  }, [selectedSpeakerId, call?.callIdStr]);

  useEffect(() => {
    const aEl = remoteAudioRef.current;
    if (!aEl) return;
    if (remoteStream && remoteStream.getAudioTracks().length > 0) {
      if (aEl.srcObject !== remoteStream) {
        aEl.srcObject = remoteStream;
      }
      aEl.muted = false;
      aEl.volume = 1;
      void aEl.play().catch(() => {});
    } else {
      aEl.srcObject = null;
    }
    if (!remoteStream) return;
    const onAddOrUnmute = () => {
      if (remoteAudioRef.current && remoteStream.getAudioTracks().length > 0) {
        if (remoteAudioRef.current.srcObject !== remoteStream) {
          remoteAudioRef.current.srcObject = remoteStream;
        }
        void remoteAudioRef.current.play().catch(() => {});
      }
    };
    remoteStream.addEventListener('addtrack', onAddOrUnmute);
    return () => {
      remoteStream.removeEventListener('addtrack', onAddOrUnmute);
      if (aEl.srcObject === remoteStream) {
        aEl.srcObject = null;
      }
    };
  }, [remoteStream]);

  useEffect(() => {
    const vEl = remoteVideoRef.current;
    if (!vEl) return;
    if (remoteStream && remoteStream.getVideoTracks().length > 0) {
      vEl.srcObject = remoteStream;
      void vEl.play().catch(() => {});
    } else {
      vEl.srcObject = null;
    }
    return () => {
      vEl.srcObject = null;
    };
  }, [remoteStream, call?.remoteVideoActive, call?.isMinimized]);

  const hasLocalVideo = Boolean(
    (call?.isCameraOn || call?.isScreenSharing) &&
      localStream &&
      localStream.getVideoTracks().length > 0
  );
  const hasRemoteVideo = Boolean(
    call?.remoteVideoActive && remoteStream && remoteStream.getVideoTracks().length > 0
  );
  const isVideoStage = hasLocalVideo || hasRemoteVideo;
  const callStateVal = call?.state;
  const isCameraOnVal = Boolean(call?.isCameraOn);
  const isScreenSharingVal = Boolean(call?.isScreenSharing);

  useEffect(() => {
    const onFsChange = () => {
      const el = windowRef.current;
      setIsFullscreen(Boolean(el && document.fullscreenElement === el));
    };
    document.addEventListener('fullscreenchange', onFsChange);
    return () => document.removeEventListener('fullscreenchange', onFsChange);
  }, []);

  const clearHideTimer = () => {
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current);
      hideTimerRef.current = null;
    }
  };

  const scheduleControlsHide = () => {
    clearHideTimer();
    if (!isVideoStage || callStateVal === 'incoming' || devicesOpen || showKeyHint) return;
    hideTimerRef.current = window.setTimeout(() => {
      setControlsVisible(false);
    }, 3000);
  };

  const revealControls = () => {
    setControlsVisible(true);
    scheduleControlsHide();
  };

  useEffect(() => {
    if (!callIdForTimer || !isVideoStage || callStateVal === 'incoming') {
      clearHideTimer();
      setControlsVisible(true);
      return;
    }
    if (devicesOpen || showKeyHint) {
      clearHideTimer();
      setControlsVisible(true);
      return;
    }
    setControlsVisible(true);
    scheduleControlsHide();
    return () => clearHideTimer();
  }, [callIdForTimer, isVideoStage, callStateVal, devicesOpen, showKeyHint, isScreenSharingVal, isCameraOnVal]);

  if (!call) return null;

  const handleCloseToTray = async () => {
    if (call.state === 'ended') {
      onHangup();
      return;
    }
    try {
      const isTauri =
        typeof window !== 'undefined' &&
        ('__TAURI__' in window || '__TAURI_INTERNALS__' in window);
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('window_hide_to_tray');
        return;
      }
    } catch {
      // fallback to minimizing overlay
    }
    onMinimize();
  };

  const toggleFullscreen = () => {
    const el = windowRef.current;
    if (!el) return;
    if (document.fullscreenElement === el) {
      void document.exitFullscreen().catch(() => {});
    } else if (el.requestFullscreen) {
      void el.requestFullscreen().catch(() => {});
    }
  };

  const shouldAutoHide =
    isVideoStage && call.state !== 'incoming' && !devicesOpen && !showKeyHint && !controlsVisible;

  const statusText =
    call.state === 'requesting'
      ? 'создание ключей шифрования...'
      : call.state === 'waiting'
        ? 'ожидание ответа собеседника...'
        : call.state === 'ringing'
          ? 'вызов абонента...'
          : call.state === 'incoming'
            ? call.isVideo
              ? 'входящий видеозвонок'
              : 'входящий голосовой звонок'
            : call.state === 'connecting'
              ? 'защищённое подключение...'
              : call.state === 'ended'
                ? call.discardReason === 'busy'
                  ? 'абонент занят'
                  : call.discardReason === 'missed'
                    ? 'нет ответа'
                    : 'звонок завершён'
                : `${formatCallTimer(call.startedAt, nowMs)} · ${
                    call.mediaStateLabel || (isVideoStage ? 'HD Видео · E2EE' : 'HD Голос · E2EE')
                  }`;

  const isSpeaking = call.state === 'active' && !call.isMuted;
  const ringScaleInner = isSpeaking ? 1 + Math.min(0.18, audioLevel * 0.32) : 1;
  const ringScaleOuter = isSpeaking ? 1 + Math.min(0.28, audioLevel * 0.48) : 1;

  const micList = devices.filter((d) => d.kind === 'audioinput');
  const speakerList = devices.filter((d) => d.kind === 'audiooutput');
  const camList = devices.filter((d) => d.kind === 'videoinput');

  const applyAudioSink = (deviceId: string) => {
    setSelectedSpeakerId(deviceId);
    const el = remoteAudioRef.current as (HTMLAudioElement & {
      setSinkId?: (id: string) => Promise<void>;
    }) | null;
    if (el?.setSinkId) {
      void el.setSinkId(deviceId).catch(() => {});
    }
  };

  return (
    <>
      <audio ref={remoteAudioRef} data-call-media="true" autoPlay playsInline style={{ display: 'none' }} />
      {!call.isMinimized && (
      <div
        className="td-call-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget && call.state !== 'incoming') onMinimize();
        }}
      >

      <div
        ref={windowRef}
        className={`td-call-window td-call-window-v2 ${isVideoStage ? 'is-video-mode' : ''} ${
          shouldAutoHide ? 'is-controls-hidden' : ''
        } ${isFullscreen ? 'is-fullscreen' : ''}`}
        role="dialog"
        aria-modal="true"
        aria-label={`Звонок: ${call.peerTitle}`}
        onMouseMove={revealControls}
        onMouseDown={revealControls}
        onKeyDown={revealControls}
        onMouseLeave={() => {
          if (isVideoStage && call.state !== 'incoming' && !devicesOpen && !showKeyHint) {
            scheduleControlsHide();
          }
        }}
      >
        <div className="td-call-ambient-calm" aria-hidden="true" />

        {isVideoStage && (
          <div
            className="td-call-video-stage"
            onDoubleClick={toggleFullscreen}
            title="Двойной клик для полноэкранного режима"
          >
            {hasRemoteVideo ? (
              <video
                ref={remoteVideoRef}
                data-call-media="true"
                autoPlay
                muted
                playsInline
                className="td-call-video-main"
              />
            ) : (
              <video
                ref={localVideoRef}
                autoPlay
                muted
                playsInline
                className={`td-call-video-main ${call.isScreenSharing ? '' : 'is-mirrored'}`}
              />
            )}

            {hasRemoteVideo && hasLocalVideo && (
              <div className="td-call-pip-box">
                <video
                  ref={localVideoRef}
                  autoPlay
                  muted
                  playsInline
                  className={`td-call-pip-video ${call.isScreenSharing ? '' : 'is-mirrored'}`}
                />
              </div>
            )}

            <div className="td-call-video-scrim" aria-hidden="true" />
          </div>
        )}

        {/* Top Bar: Signal Quality, E2EE Key Emoji Fingerprint, Devices, Minimize & Close */}
        <div className="td-call-topbar">
          <div className="td-call-topbar-left">
            <span className={`td-call-signal-chip ${call.state === 'active' ? 'live' : ''}`}>
              <span className="td-call-signal-bars" aria-hidden="true">
                <i />
                <i />
                <i />
                <i />
              </span>
              <span>{call.state === 'active' ? 'Защищено E2EE' : 'Telegram VoIP'}</span>
            </span>
          </div>

          <div className="td-call-topbar-right">
            {call.keyEmojis && (
              <div style={{ position: 'relative' }}>
                <button
                  type="button"
                  className="td-call-e2ee-pill"
                  onClick={() => setShowKeyHint((v) => !v)}
                  title="Ключ шифрования звонка (DH-2048)"
                >
                  {call.keyEmojis.map((em, idx) => (
                    <AppleEmoji key={idx} emoji={em} size={16} />
                  ))}
                </button>
                {showKeyHint && (
                  <div className="td-call-e2ee-tooltip">
                    <div style={{ fontWeight: 600, marginBottom: 4, color: '#fff' }}>
                      Сквозное шифрование DH-2048
                    </div>
                    <div>
                      Если эти 4 эмодзи совпадают на экране {call.peerTitle}, звонок защищён на 100%.
                    </div>
                  </div>
                )}
              </div>
            )}

            <div style={{ position: 'relative' }}>
              <button
                type="button"
                className={`td-call-win-ctl ${devicesOpen ? 'active' : ''}`}
                onClick={() => setDevicesOpen((v) => !v)}
                title="Аудио и видео устройства"
                aria-label="Настройки устройств звонка"
              >
                <IconSettings size={14} />
              </button>

              {devicesOpen && (
                <div className="td-call-devices-popover" onClick={(e) => e.stopPropagation()}>
                  <div className="td-call-dev-sec">Микрофон</div>
                  {micList.length === 0 ? (
                    <div className="td-call-dev-empty">По умолчанию системы</div>
                  ) : (
                    micList.map((m) => (
                      <button
                        key={m.deviceId}
                        type="button"
                        className="td-call-dev-item"
                        onClick={() => {
                          setSelectedMicId(m.deviceId);
                          onSwitchAudioDevice?.(m.deviceId);
                          setDevicesOpen(false);
                        }}
                      >
                        <span>{m.label}</span>
                        {selectedMicId === m.deviceId && <IconCheck size={12} />}
                      </button>
                    ))
                  )}

                  {speakerList.length > 0 && (
                    <>
                      <div className="td-call-dev-sec">Динамики</div>
                      {speakerList.map((sp) => (
                        <button
                          key={sp.deviceId}
                          type="button"
                          className="td-call-dev-item"
                          onClick={() => {
                            applyAudioSink(sp.deviceId);
                            setDevicesOpen(false);
                          }}
                        >
                          <span>{sp.label}</span>
                          {selectedSpeakerId === sp.deviceId && <IconCheck size={12} />}
                        </button>
                      ))}
                    </>
                  )}

                  {camList.length > 0 && (
                    <>
                      <div className="td-call-dev-sec">Камера</div>
                      {camList.map((c) => (
                        <button
                          key={c.deviceId}
                          type="button"
                          className="td-call-dev-item"
                          onClick={() => {
                            setSelectedCamId(c.deviceId);
                            onSwitchVideoDevice?.(c.deviceId);
                            setDevicesOpen(false);
                          }}
                        >
                          <span>{c.label}</span>
                          {selectedCamId === c.deviceId && <IconCheck size={12} />}
                        </button>
                      ))}
                    </>
                  )}
                </div>
              )}
            </div>

            {isVideoStage && (
              <button
                type="button"
                className="td-call-win-ctl"
                onClick={toggleFullscreen}
                title={isFullscreen ? 'Выйти из полного экрана' : 'На весь экран'}
                aria-label={isFullscreen ? 'Выйти из полного экрана' : 'На весь экран'}
              >
                {isFullscreen ? <IconMinimize size={14} /> : <IconMaximize size={14} />}
              </button>
            )}

            {call.state !== 'incoming' && (
              <button
                type="button"
                className="td-call-win-ctl"
                onClick={onMinimize}
                title="Свернуть в верхнюю панель (Esc)"
                aria-label="Свернуть звонок"
              >
                <svg width="12" height="12" viewBox="0 0 12 12">
                  <rect x="1" y="6" width="10" height="1.5" rx="0.75" fill="currentColor" />
                </svg>
              </button>
            )}

            <button
              type="button"
              className="td-call-win-ctl close"
              onClick={() => void handleCloseToTray()}
              title={call.state === 'ended' ? 'Закрыть' : 'Свернуть Mirage и звонок в трей'}
              aria-label={call.state === 'ended' ? 'Закрыть' : 'Свернуть Mirage и звонок в трей'}
            >
              <IconClose size={14} />
            </button>
          </div>
        </div>

        {/* Center Stage */}
        <div className={`td-call-stage ${isVideoStage ? 'is-compact-overlay' : ''}`}>
          {!isVideoStage && (
            <div className={`td-call-avatar-ring-wrap ${isSpeaking ? 'is-speaking' : ''}`}>
              <span
                ref={outerRingRef}
                className="td-call-pulse-ring ring-outer"
                style={{ transform: `scale(${ringScaleOuter.toFixed(3)})` }}
                aria-hidden="true"
              />
              <span
                ref={innerRingRef}
                className="td-call-pulse-ring ring-inner"
                style={{ transform: `scale(${ringScaleInner.toFixed(3)})` }}
                aria-hidden="true"
              />
              <Avatar
                src={call.peerAvatarUrl}
                placeholderThumb={call.peerStrippedThumb}
                idSeed={call.peerId}
                title={call.peerTitle}
                size={126}
              />
            </div>
          )}

          <div className="td-call-peer-name">{call.peerTitle}</div>
          <div className="td-call-status-sub">{statusText}</div>

          {(call.isCameraOn || call.isScreenSharing) && (
            <div className="td-call-video-badges">
              {call.isCameraOn && (
                <span className="td-call-feature-chip">
                  <IconVideo size={13} />
                  <span>Камера включена</span>
                </span>
              )}
              {call.isScreenSharing && (
                <span className="td-call-feature-chip">
                  <IconMonitor size={13} />
                  <span>Демонстрация экрана</span>
                </span>
              )}
            </div>
          )}
        </div>

        {/* Bottom Controls Pill Dock */}
        {call.state === 'incoming' ? (
          <div className="td-call-controls td-call-dock">
            <button
              type="button"
              className="td-call-ctl-col is-hangup"
              onClick={onHangup}
            >
              <span className="td-call-ctl-circle hangup">
                <IconPhoneHangup size={22} />
              </span>
              <span className="td-call-ctl-label">Отклонить</span>
            </button>

            <button
              type="button"
              className="td-call-ctl-col is-accept"
              onClick={() => onAcceptIncoming?.(false)}
            >
              <span className="td-call-ctl-circle accept">
                <IconPhone size={21} />
              </span>
              <span className="td-call-ctl-label">Принять</span>
            </button>

            <button
              type="button"
              className="td-call-ctl-col is-accept-video"
              onClick={() => onAcceptIncoming?.(true)}
            >
              <span className="td-call-ctl-circle accept-video">
                <IconVideo size={21} />
              </span>
              <span className="td-call-ctl-label">С видео</span>
            </button>
          </div>
        ) : (
          <div className="td-call-controls td-call-dock">
            <button
              type="button"
              className={`td-call-ctl-col ${call.isCameraOn ? 'is-active' : ''}`}
              onClick={onToggleCamera}
              title={call.isCameraOn ? 'Выключить камеру' : 'Включить камеру'}
            >
              <span className="td-call-ctl-circle">
                {call.isCameraOn ? <IconVideo size={20} /> : <IconVideoOff size={20} />}
              </span>
              <span className="td-call-ctl-label">{call.isCameraOn ? 'Камера' : 'Видео'}</span>
            </button>

            <button
              type="button"
              className={`td-call-ctl-col ${call.isScreenSharing ? 'is-active' : ''}`}
              onClick={onToggleScreen}
            >
              <span className="td-call-ctl-circle">
                <IconMonitor size={20} />
              </span>
              <span className="td-call-ctl-label">Экран</span>
            </button>

            <button
              type="button"
              className={`td-call-ctl-col ${call.rnnoiseLevel !== 'off' ? 'is-active' : ''}`}
              onClick={onCycleRnnoise}
              title={RNNOISE_LABELS[call.rnnoiseLevel]}
            >
              <span className="td-call-ctl-circle">
                <IconShield size={20} />
              </span>
              <span className="td-call-ctl-label">
                {call.rnnoiseLevel === 'off'
                  ? 'Шумодав'
                  : call.rnnoiseLevel === 'max'
                    ? 'RNNoise+'
                    : 'RNNoise'}
              </span>
            </button>

            <button
              type="button"
              className={`td-call-ctl-col ${call.isMuted ? 'is-muted' : ''}`}
              onClick={onToggleMute}
            >
              <span className="td-call-ctl-circle">
                {call.isMuted ? <IconMicOff size={20} /> : <IconMic size={20} />}
              </span>
              <span className="td-call-ctl-label">{call.isMuted ? 'Вкл. звук' : 'Микрофон'}</span>
            </button>

            <button
              type="button"
              className="td-call-ctl-col is-hangup"
              onClick={onHangup}
            >
              <span className="td-call-ctl-circle hangup">
                <IconPhoneHangup size={21} />
              </span>
              <span className="td-call-ctl-label">Завершить</span>
            </button>
          </div>
        )}
      </div>
    </div>
      )}
    </>
  );
};
