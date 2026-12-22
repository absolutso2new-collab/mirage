export type GlobalAudioKind = 'music' | 'voice';

export interface GlobalAudioSnapshot {
  trackId: string | null;
  kind: GlobalAudioKind;
  isPlaying: boolean;
  isBuffering: boolean;
  isScrubbing: boolean;
  scrubTime: number | null;
  currentTime: number;
  duration: number;
  speed: number;
  volume: number;
  isMuted: boolean;
}

export interface GlobalAudioControls {
  seekTo: (seconds: number) => void;
  beginScrub?: (seconds: number) => void;
  updateScrub?: (seconds: number) => void;
  commitScrub?: (seconds: number) => void;
  cancelScrub?: () => void;
  togglePlay: () => void;
  setSpeed: (rate: number) => void;
  setVolume: (vol: number) => void;
  toggleMute: () => void;
}

const VOLUME_STORAGE_KEY = 'mirage_player_volume_v1';
const SPEED_STORAGE_KEY = 'mirage_player_speed_v1';

function readStoredVolume(): number {
  try {
    const raw = localStorage.getItem(VOLUME_STORAGE_KEY);
    if (raw !== null) {
      const parsed = Number(raw);
      if (Number.isFinite(parsed)) return Math.min(1, Math.max(0, parsed));
    }
  } catch {
    // ignore storage errors
  }
  return 1;
}

function readStoredSpeed(): number {
  try {
    const raw = localStorage.getItem(SPEED_STORAGE_KEY);
    if (raw !== null) {
      const parsed = Number(raw);
      if (Number.isFinite(parsed)) return Math.min(2.5, Math.max(0.5, parsed));
    }
  } catch {
    // ignore storage errors
  }
  return 1;
}

let state: GlobalAudioSnapshot = {
  trackId: null,
  kind: 'music',
  isPlaying: false,
  isBuffering: false,
  isScrubbing: false,
  scrubTime: null,
  currentTime: 0,
  duration: 0,
  speed: typeof window !== 'undefined' ? readStoredSpeed() : 1,
  volume: typeof window !== 'undefined' ? readStoredVolume() : 1,
  isMuted: false,
};

let controls: GlobalAudioControls | null = null;
const globalListeners = new Set<(snap: GlobalAudioSnapshot) => void>();
const trackListeners = new Map<string, Set<(snap: GlobalAudioSnapshot) => void>>();

function notify(prevTrackId: string | null): void {
  for (const fn of globalListeners) {
    fn(state);
  }
  if (prevTrackId && prevTrackId !== state.trackId) {
    const prevSet = trackListeners.get(prevTrackId);
    if (prevSet) {
      for (const fn of prevSet) fn(state);
    }
  }
  if (state.trackId) {
    const curSet = trackListeners.get(state.trackId);
    if (curSet) {
      for (const fn of curSet) fn(state);
    }
  } else if (!prevTrackId) {
    // Volume/speed preference changed while idle: update listeners if any care
    for (const set of trackListeners.values()) {
      for (const fn of set) fn(state);
    }
  }
}

export const globalAudioStore = {
  getState(): GlobalAudioSnapshot {
    return state;
  },

  registerControls(nextControls: GlobalAudioControls | null): void {
    controls = nextControls;
  },

  patchState(partial: Partial<GlobalAudioSnapshot>): void {
    const prevTrackId = state.trackId;
    state = { ...state, ...partial };
    notify(prevTrackId);
  },

  subscribe(listener: (snap: GlobalAudioSnapshot) => void): () => void {
    globalListeners.add(listener);
    return () => {
      globalListeners.delete(listener);
    };
  },

  subscribeTrack(trackId: string, listener: (snap: GlobalAudioSnapshot) => void): () => void {
    let set = trackListeners.get(trackId);
    if (!set) {
      set = new Set();
      trackListeners.set(trackId, set);
    }
    set.add(listener);
    return () => {
      const s = trackListeners.get(trackId);
      if (!s) return;
      s.delete(listener);
      if (s.size === 0) {
        trackListeners.delete(trackId);
      }
    };
  },

  togglePlay(): void {
    controls?.togglePlay();
  },

  seekTo(seconds: number): void {
    const clamped = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
    if (controls) {
      controls.seekTo(clamped);
    } else {
      state = { ...state, currentTime: clamped };
      notify(state.trackId);
    }
  },

  beginScrub(seconds: number): void {
    const clamped = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
    if (controls?.beginScrub) {
      controls.beginScrub(clamped);
    } else {
      state = { ...state, isScrubbing: true, scrubTime: clamped };
      notify(state.trackId);
    }
  },

  updateScrub(seconds: number): void {
    const clamped = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
    if (controls?.updateScrub) {
      controls.updateScrub(clamped);
    } else {
      state = { ...state, isScrubbing: true, scrubTime: clamped };
      notify(state.trackId);
    }
  },

  commitScrub(seconds: number): void {
    const clamped = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
    if (controls?.commitScrub) {
      controls.commitScrub(clamped);
    } else if (controls) {
      state = { ...state, isScrubbing: false, scrubTime: null };
      controls.seekTo(clamped);
    } else {
      state = { ...state, isScrubbing: false, scrubTime: null, currentTime: clamped };
      notify(state.trackId);
    }
  },

  cancelScrub(): void {
    if (controls?.cancelScrub) {
      controls.cancelScrub();
    } else {
      state = { ...state, isScrubbing: false, scrubTime: null };
      notify(state.trackId);
    }
  },

  setSpeed(rate: number): void {
    const clamped = Math.round(Math.min(2.5, Math.max(0.5, rate)) * 10) / 10;
    try {
      localStorage.setItem(SPEED_STORAGE_KEY, String(clamped));
    } catch {
      // ignore
    }
    if (controls) {
      controls.setSpeed(clamped);
    } else {
      state = { ...state, speed: clamped };
      notify(state.trackId);
    }
  },

  setVolume(vol: number): void {
    const clamped = Math.min(1, Math.max(0, vol));
    try {
      localStorage.setItem(VOLUME_STORAGE_KEY, String(clamped));
    } catch {
      // ignore
    }
    if (controls) {
      controls.setVolume(clamped);
    } else {
      state = { ...state, volume: clamped, isMuted: clamped <= 0.001 };
      notify(state.trackId);
    }
  },

  toggleMute(): void {
    if (controls) {
      controls.toggleMute();
    } else {
      state = { ...state, isMuted: !state.isMuted };
      notify(state.trackId);
    }
  },
};
