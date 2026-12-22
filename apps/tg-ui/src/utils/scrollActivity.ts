let lastScrollActivityAt = 0;
let settleTimerId: number | null = null;
const settleListeners = new Set<() => void>();

function flushScrollSettle(): void {
  settleTimerId = null;
  if (settleListeners.size === 0) return;
  const cbs = Array.from(settleListeners);
  settleListeners.clear();
  for (const cb of cbs) {
    try {
      cb();
    } catch {
      // ignore
    }
  }
}

export function markScrollActivity(): void {
  lastScrollActivityAt = typeof performance !== 'undefined' ? performance.now() : Date.now();
  if (typeof window === 'undefined') return;
  if (settleListeners.size === 0) return;
  if (settleTimerId !== null) {
    window.clearTimeout(settleTimerId);
  }
  settleTimerId = window.setTimeout(flushScrollSettle, 85);
}

export function isFastScrolling(windowMs = 95): boolean {
  if (lastScrollActivityAt <= 0) return false;
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
  return now - lastScrollActivityAt < windowMs;
}

export function subscribeScrollSettle(cb: () => void): () => void {
  settleListeners.add(cb);
  if (typeof window !== 'undefined' && settleTimerId === null) {
    settleTimerId = window.setTimeout(flushScrollSettle, 85);
  }
  return () => {
    settleListeners.delete(cb);
  };
}
