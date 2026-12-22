const IS_TAURI =
  typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

const DIAG_STORAGE_KEY = 'mirage_scroll_diag';

let cachedDiagEnabled: boolean | null = null;

export function isScrollDiagEnabled(): boolean {
  if (cachedDiagEnabled !== null) return cachedDiagEnabled;
  try {
    cachedDiagEnabled =
      typeof localStorage !== 'undefined' && localStorage.getItem(DIAG_STORAGE_KEY) === '1';
  } catch {
    cachedDiagEnabled = false;
  }
  return cachedDiagEnabled;
}

const pendingLines: string[] = [];
let flushTimer: number | null = null;
let tauriInvokePromise: Promise<((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null> | null =
  null;

function getInvoke() {
  if (!IS_TAURI) return Promise.resolve(null);
  if (!tauriInvokePromise) {
    tauriInvokePromise = import('@tauri-apps/api/core')
      .then((m) => m.invoke)
      .catch(() => null);
  }
  return tauriInvokePromise;
}

export function flushScrollDiagNow(): void {
  if (flushTimer !== null) {
    globalThis.clearTimeout(flushTimer);
    flushTimer = null;
  }
  if (pendingLines.length === 0) return;
  const batch = pendingLines.splice(0, pendingLines.length);
  void getInvoke().then((inv) => {
    if (inv) {
      void inv('append_scroll_diag', { lines: batch }).catch(() => {});
    }
  });
}

export function logScrollDiag(tag: string, data: Record<string, unknown>, urgent = false): void {
  if (!isScrollDiagEnabled()) return;
  const ts = new Date().toISOString().slice(11, 23);
  const perf = Math.round(performance.now());
  let body = '';
  try {
    body = JSON.stringify(data);
  } catch {
    body = String(data);
  }
  const line = `[${ts} +${perf}ms] ${tag} ${body}`;
  pendingLines.push(line);
  if (pendingLines.length > 250) {
    pendingLines.splice(0, pendingLines.length - 250);
  }
  if (urgent || pendingLines.length >= 25) {
    flushScrollDiagNow();
  } else if (flushTimer === null) {
    flushTimer = globalThis.setTimeout(() => {
      flushTimer = null;
      flushScrollDiagNow();
    }, 100) as unknown as number;
  }
}

export function compactStack(skip = 2, maxFrames = 6): string {
  const raw = new Error().stack || '';
  return raw
    .split('\n')
    .slice(skip, skip + maxFrames)
    .map((s) => s.trim().replace(/http:\/\/[^/]+/g, '').replace(/https?:\/\/[^/]+/g, ''))
    .join(' <- ');
}
