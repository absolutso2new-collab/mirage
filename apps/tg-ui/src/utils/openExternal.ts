import { acquireMediaBytes, getMediaAuth } from '../api/mediaCache';

export function normalizeExternalUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim();
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed)) {
    return trimmed;
  }
  return `https://${trimmed}`;
}

export function isAllowedExternalUrl(url: string): boolean {
  const low = url.trim().toLowerCase();
  return (
    low.startsWith('https://') ||
    low.startsWith('http://') ||
    low.startsWith('tg://') ||
    low.startsWith('mailto:')
  );
}

export async function openExternalUrl(rawUrl: string): Promise<void> {
  const safe = normalizeExternalUrl(rawUrl);
  if (!isAllowedExternalUrl(safe)) return;

  const isTauri =
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

  if (isTauri) {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('open_external_url', { url: safe });
      return;
    } catch (err) {
      console.warn('Tauri open_external_url failed:', err);
      return;
    }
  }

  window.open(safe, '_blank', 'noopener,noreferrer');
}

/**
 * Downloads any local daemon media/document URL via an in-memory Blob URL so
 * Chromium WebView2 NEVER navigates the main Mirage window to a raw file/image URL!
 */
export async function downloadMediaFileSafe(rawUrl: string, fileName?: string): Promise<boolean> {
  if (!rawUrl) return false;
  const cleanName = (fileName || '').trim() || `mirage_file_${Date.now()}`;
  try {
    const cached = await acquireMediaBytes(rawUrl);
    let blob: Blob | null = null;
    if (cached && cached.bytes.byteLength > 0) {
      blob = new Blob([new Uint8Array(cached.bytes)], {
        type: cached.mime || 'application/octet-stream',
      });
    } else {
      const { baseUrl, token } = getMediaAuth();
      const fullUrl =
        rawUrl.startsWith('http://') || rawUrl.startsWith('https://') || rawUrl.startsWith('blob:')
          ? rawUrl
          : `${baseUrl}${rawUrl}`;
      const headers: Record<string, string> = {};
      if (token && baseUrl && !fullUrl.startsWith('blob:')) {
        try {
          if (new URL(fullUrl).origin === new URL(baseUrl).origin) {
            headers['X-Mirage-Token'] = token;
          }
        } catch {
          // ignore
        }
      }
      const res = await fetch(fullUrl, { headers });
      if (!res.ok) return false;
      blob = await res.blob();
    }

    const blobUrl = window.URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = blobUrl;
    a.download = cleanName;
    a.setAttribute('data-mirage-blob-download', 'true');
    a.style.display = 'none';
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    window.setTimeout(() => {
      window.URL.revokeObjectURL(blobUrl);
    }, 2000);
    return true;
  } catch (err) {
    console.warn('downloadMediaFileSafe failed:', err);
    return false;
  }
}

export async function revealPathInExplorer(targetPath: string): Promise<boolean> {
  if (!targetPath.trim()) return false;
  const isTauri =
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
  if (!isTauri) return false;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('reveal_path_in_explorer', { path: targetPath });
    return true;
  } catch (err) {
    console.warn('reveal_path_in_explorer failed:', err);
    return false;
  }
}
