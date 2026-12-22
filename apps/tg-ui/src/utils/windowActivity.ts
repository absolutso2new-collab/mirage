const listeners = new Set<(active: boolean) => void>();
let initialized = false;
let currentActive =
  typeof document !== 'undefined' ? !document.hidden && document.hasFocus() : true;

function recomputeWindowActivity(): void {
  if (typeof document === 'undefined') return;
  const next = !document.hidden && document.hasFocus();
  document.documentElement.classList.toggle('mirage-bg-idle', !next);
  if (next !== currentActive) {
    currentActive = next;
    for (const fn of Array.from(listeners)) {
      try {
        fn(next);
      } catch {
        // ignore listener failure
      }
    }
  }
}

function ensureInitialized(): void {
  if (initialized || typeof window === 'undefined' || typeof document === 'undefined') return;
  initialized = true;
  recomputeWindowActivity();
  document.addEventListener('visibilitychange', recomputeWindowActivity);
  window.addEventListener('focus', recomputeWindowActivity);
  window.addEventListener('blur', recomputeWindowActivity);
}

export function isWindowActive(): boolean {
  ensureInitialized();
  return currentActive;
}

export function subscribeWindowActivity(cb: (active: boolean) => void): () => void {
  ensureInitialized();
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}
