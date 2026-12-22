export type SoundPreviewListener = (activeKey: string | null) => void;

export interface WebAudioFallbackResult {
  stop: () => void;
  durationMs: number;
}

export interface SoundPreviewSpec {
  tauriFileName?: string | null;
  volumePct?: number;
  audioUrl?: string | null;
  maxDurationMs?: number;
  playWebAudio?: (
    ctx: AudioContext,
    volume: number,
    isCurrent: () => boolean
  ) => WebAudioFallbackResult | void;
}

function isTauriEnvironment(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

class SoundPreviewManagerImpl {
  private activeKey: string | null = null;
  private generation = 0;
  private activeAudio: HTMLAudioElement | null = null;
  private activeCtx: AudioContext | null = null;
  private activeCustomStop: (() => void) | null = null;
  private activeTimer: number | null = null;
  private listeners = new Set<SoundPreviewListener>();

  getActiveKey(): string | null {
    return this.activeKey;
  }

  subscribe(listener: SoundPreviewListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private notify(): void {
    for (const fn of Array.from(this.listeners)) {
      try {
        fn(this.activeKey);
      } catch {
        // ignore listener failure
      }
    }
  }

  private cleanupMediaResources(): void {
    if (this.activeTimer !== null) {
      window.clearTimeout(this.activeTimer);
      this.activeTimer = null;
    }
    if (this.activeCustomStop) {
      try {
        this.activeCustomStop();
      } catch {
        // ignore
      }
      this.activeCustomStop = null;
    }
    if (this.activeAudio) {
      const a = this.activeAudio;
      this.activeAudio = null;
      a.onended = null;
      a.onerror = null;
      try {
        a.pause();
        a.currentTime = 0;
        a.removeAttribute('src');
        a.load();
      } catch {
        // ignore
      }
    }
    if (this.activeCtx) {
      const ctx = this.activeCtx;
      this.activeCtx = null;
      try {
        void ctx.close().catch(() => {});
      } catch {
        // ignore
      }
    }
  }

  stop(): void {
    this.generation += 1;
    this.cleanupMediaResources();
    const hadKey = this.activeKey !== null;
    this.activeKey = null;

    if (isTauriEnvironment()) {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) =>
          Promise.allSettled([invoke('stop_sound_preview'), invoke('stop_call_ringtone')])
        )
        .catch(() => {});
    }

    if (hadKey) {
      this.notify();
    }
  }

  async play(key: string, spec: SoundPreviewSpec): Promise<boolean> {
    if (this.activeKey === key) {
      this.stop();
      return false;
    }

    this.stop();
    const gen = ++this.generation;
    this.activeKey = key;
    this.notify();

    const maxDurationMs = Math.min(Math.max(spec.maxDurationMs ?? 6000, 300), 20000);
    const volumePct = Math.min(Math.max(Math.round(spec.volumePct ?? 80), 0), 100);
    const volume = volumePct / 100;

    // 1. Native WinMM MCI path in Tauri (runs on dedicated single MCI thread)
    if (spec.tauriFileName && isTauriEnvironment()) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        if (this.generation !== gen) {
          void invoke('stop_sound_preview').catch(() => {});
          return false;
        }
        const ok = await invoke<boolean>('preview_sound_file', {
          fileName: spec.tauriFileName,
          volumePct,
          maxDurationMs,
        });
        if (this.generation !== gen) {
          void invoke('stop_sound_preview').catch(() => {});
          return false;
        }
        if (ok) {
          this.activeTimer = window.setTimeout(() => {
            if (this.generation === gen) {
              this.stop();
            }
          }, maxDurationMs);
          return true;
        }
      } catch {
        if (this.generation !== gen) return false;
      }
    }

    // 2. HTMLAudioElement path (no loop, synchronous stop on previous)
    if (spec.audioUrl) {
      const audio = new Audio(spec.audioUrl);
      audio.loop = false;
      audio.volume = volume;
      this.activeAudio = audio;
      audio.onended = () => {
        if (this.generation === gen) {
          this.stop();
        }
      };
      audio.onerror = () => {
        if (this.generation === gen && !spec.playWebAudio) {
          this.stop();
        }
      };
      try {
        await audio.play();
        if (this.generation !== gen) {
          audio.pause();
          audio.removeAttribute('src');
          audio.load();
          return false;
        }
        this.activeTimer = window.setTimeout(() => {
          if (this.generation === gen) {
            this.stop();
          }
        }, maxDurationMs);
        return true;
      } catch {
        if (this.activeAudio === audio) {
          this.activeAudio = null;
        }
        audio.onended = null;
        audio.onerror = null;
        try {
          audio.pause();
          audio.removeAttribute('src');
          audio.load();
        } catch {
          // ignore
        }
        if (this.generation !== gen) return false;
      }
    }

    // 3. WebAudio synthesis fallback
    if (spec.playWebAudio) {
      const AudioCtx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (AudioCtx) {
        const ctx = new AudioCtx();
        this.activeCtx = ctx;
        try {
          if (ctx.state === 'suspended') {
            await ctx.resume();
          }
          if (this.generation !== gen) {
            void ctx.close().catch(() => {});
            return false;
          }
          const res = spec.playWebAudio(ctx, volume, () => this.generation === gen);
          if (res && typeof res.stop === 'function') {
            this.activeCustomStop = res.stop;
          }
          const dur = res && res.durationMs > 0 ? Math.min(res.durationMs, maxDurationMs) : maxDurationMs;
          this.activeTimer = window.setTimeout(() => {
            if (this.generation === gen) {
              this.stop();
            }
          }, dur);
          return true;
        } catch {
          if (this.activeCtx === ctx) {
            this.activeCtx = null;
          }
          void ctx.close().catch(() => {});
          if (this.generation === gen) {
            this.stop();
          }
          return false;
        }
      }
    }

    if (this.generation === gen) {
      this.stop();
    }
    return false;
  }
}

export const soundPreviewManager = new SoundPreviewManagerImpl();
