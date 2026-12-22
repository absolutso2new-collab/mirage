import { inflateRaw } from 'pako';

export interface CustomThemeDefinition {
  id: string;
  name: string;
  source: 'builtin' | 'imported';
  colorScheme: 'dark' | 'light';
  previewBg: string;
  previewChrome: string;
  previewInBubble: string;
  previewOutBubble: string;
  previewAccent: string;
  tokens: Record<string, string>;
  bundledWallpaperDataUrl?: string | null;
}

const CUSTOM_THEMES_STORAGE_KEY = 'mirage_custom_themes_v1';

export const BUILTIN_THEMES: CustomThemeDefinition[] = [
  {
    id: 'oled',
    name: 'OLED Pure Black',
    source: 'builtin',
    colorScheme: 'dark',
    previewBg: '#000000',
    previewChrome: '#0a0a0a',
    previewInBubble: '#161618',
    previewOutBubble: '#1e354d',
    previewAccent: '#4082bc',
    tokens: {
      '--bg-oled': '#000000',
      '--bg-chrome': '#0a0a0a',
      '--bg-list': '#0a0a0a',
      '--bg-chat-canvas': '#000000',
      '--bg-elevated': '#0f0f12',
      '--bg-elevated-2': '#17171b',
      '--hairline': '#1a1a1d',
      '--bubble-in-bg': '#161618',
      '--bubble-in-border': '1px solid #1f1f22',
      '--bubble-out-bg': '#1e354d',
      '--bubble-out-fg': '#f0f0f0',
      '--dialogs-bg-active': '#1a2c3d',
      '--text-primary': '#ededed',
      '--text-secondary': 'rgba(235, 235, 245, 0.65)',
      '--text-tertiary': 'rgba(235, 235, 245, 0.44)',
      '--td-wp-opacity': '0.045',
    },
  },
  {
    id: 'night',
    name: 'Night Blue (tdesktop)',
    source: 'builtin',
    colorScheme: 'dark',
    previewBg: '#0e1621',
    previewChrome: '#17212b',
    previewInBubble: '#182533',
    previewOutBubble: '#2b5278',
    previewAccent: '#5288c1',
    tokens: {
      '--bg-oled': '#0e1621',
      '--bg-chrome': '#17212b',
      '--bg-list': '#17212b',
      '--bg-chat-canvas': '#0e1621',
      '--bg-elevated': '#17212b',
      '--bg-elevated-2': '#1e2c3a',
      '--hairline': '#101921',
      '--bubble-in-bg': '#182533',
      '--bubble-in-border': '1px solid #101921',
      '--bubble-out-bg': '#2b5278',
      '--bubble-out-fg': '#f5f5f5',
      '--dialogs-bg-active': '#2b5278',
      '--text-primary': '#f5f5f5',
      '--text-secondary': '#8ea1b4',
      '--text-tertiary': '#6d7f91',
      '--td-wp-opacity': '0.10',
    },
  },
  {
    id: 'tinted',
    name: 'Tinted Dark',
    source: 'builtin',
    colorScheme: 'dark',
    previewBg: '#111923',
    previewChrome: '#18222d',
    previewInBubble: '#1e2c3a',
    previewOutBubble: '#2f5e8a',
    previewAccent: '#5eb5f7',
    tokens: {
      '--bg-oled': '#111923',
      '--bg-chrome': '#18222d',
      '--bg-list': '#16202a',
      '--bg-chat-canvas': '#111923',
      '--bg-elevated': '#1c2733',
      '--bg-elevated-2': '#23303e',
      '--hairline': '#131d27',
      '--bubble-in-bg': '#1e2c3a',
      '--bubble-in-border': '1px solid rgba(255,255,255,0.05)',
      '--bubble-out-bg': '#2f5e8a',
      '--bubble-out-fg': '#ffffff',
      '--dialogs-bg-active': '#264766',
      '--text-primary': '#f2f6fa',
      '--text-secondary': '#94a7ba',
      '--text-tertiary': '#6d8296',
      '--td-wp-opacity': '0.09',
    },
  },
  {
    id: 'graphite',
    name: 'Graphite Mono',
    source: 'builtin',
    colorScheme: 'dark',
    previewBg: '#121214',
    previewChrome: '#18181b',
    previewInBubble: '#222226',
    previewOutBubble: '#303036',
    previewAccent: '#a1a1aa',
    tokens: {
      '--bg-oled': '#121214',
      '--bg-chrome': '#18181b',
      '--bg-list': '#161619',
      '--bg-chat-canvas': '#121214',
      '--bg-elevated': '#1e1e22',
      '--bg-elevated-2': '#27272c',
      '--hairline': '#252529',
      '--bubble-in-bg': '#222226',
      '--bubble-in-border': '1px solid #2b2b30',
      '--bubble-out-bg': '#323238',
      '--bubble-out-fg': '#f4f4f5',
      '--dialogs-bg-active': '#2a2a30',
      '--text-primary': '#f4f4f5',
      '--text-secondary': '#a1a1aa',
      '--text-tertiary': '#71717a',
      '--td-wp-opacity': '0.05',
    },
  },
  {
    id: 'rose_noir',
    name: 'AyuGram Rose Noir',
    source: 'builtin',
    colorScheme: 'dark',
    previewBg: '#0c080b',
    previewChrome: '#140e12',
    previewInBubble: '#1f161c',
    previewOutBubble: '#542131',
    previewAccent: '#d94c6c',
    tokens: {
      '--bg-oled': '#0c080b',
      '--bg-chrome': '#140e12',
      '--bg-list': '#120c10',
      '--bg-chat-canvas': '#0c080b',
      '--bg-elevated': '#1a1217',
      '--bg-elevated-2': '#241820',
      '--hairline': '#261820',
      '--bubble-in-bg': '#1f161c',
      '--bubble-in-border': '1px solid #2d1d27',
      '--bubble-out-bg': '#542131',
      '--bubble-out-fg': '#fff5f7',
      '--dialogs-bg-active': '#4a1d2b',
      '--text-primary': '#f8eff2',
      '--text-secondary': '#b99ca6',
      '--text-tertiary': '#8a6d78',
      '--td-wp-opacity': '0.06',
    },
  },
  {
    id: 'day',
    name: 'Day Classic (Светлая)',
    source: 'builtin',
    colorScheme: 'light',
    previewBg: '#d8e3ec',
    previewChrome: '#ffffff',
    previewInBubble: '#ffffff',
    previewOutBubble: '#effdde',
    previewAccent: '#3390ec',
    tokens: {
      '--bg-oled': '#e6ebf0',
      '--bg-chrome': '#ffffff',
      '--bg-list': '#ffffff',
      '--bg-chat-canvas': '#d8e3ec',
      '--bg-elevated': '#ffffff',
      '--bg-elevated-2': '#f1f3f5',
      '--bg-hover': 'rgba(0, 0, 0, 0.045)',
      '--bg-active': 'rgba(0, 0, 0, 0.08)',
      '--hairline': '#e2e6ea',
      '--glass-border': '1px solid #e2e6ea',
      '--glass-border-subtle': '1px solid #e2e6ea',
      '--bubble-in-bg': '#ffffff',
      '--bubble-in-border': '1px solid rgba(0, 0, 0, 0.06)',
      '--bubble-out-bg': '#effdde',
      '--bubble-out-border': '1px solid rgba(76, 175, 80, 0.16)',
      '--bubble-out-fg': '#111111',
      '--dialogs-bg-active': '#3390ec',
      '--text-primary': '#111111',
      '--text-secondary': '#636d79',
      '--text-tertiary': '#8d96a0',
      '--td-wp-opacity': '0.08',
      '--glass-bg': 'rgba(255, 255, 255, 0.88)',
      '--glass-bg-strong': 'rgba(255, 255, 255, 0.96)',
      '--glass-bg-pill': 'rgba(255, 255, 255, 0.94)',
      '--glass-shadow': '0 12px 32px rgba(15, 23, 42, 0.14)',
    },
  },
];

export const ALL_MANAGED_THEME_VARS = [
  '--bg-oled',
  '--bg-chrome',
  '--bg-list',
  '--bg-chat-canvas',
  '--bg-elevated',
  '--bg-elevated-2',
  '--bg-hover',
  '--bg-active',
  '--hairline',
  '--glass-border',
  '--glass-border-subtle',
  '--glass-bg',
  '--glass-bg-strong',
  '--glass-bg-pill',
  '--glass-shadow',
  '--bubble-in-bg',
  '--bubble-in-border',
  '--bubble-out-bg',
  '--bubble-out-border',
  '--bubble-out-fg',
  '--dialogs-bg-active',
  '--text-primary',
  '--text-secondary',
  '--text-tertiary',
  '--td-wp-opacity',
  '--tg-accent',
  '--tg-accent-soft',
  '--badge-active-bg',
  '--badge-muted-bg',
];

export function loadImportedThemes(): CustomThemeDefinition[] {
  try {
    const raw = localStorage.getItem(CUSTOM_THEMES_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as CustomThemeDefinition[]) : [];
  } catch {
    return [];
  }
}

export function saveImportedThemes(list: CustomThemeDefinition[]): void {
  try {
    localStorage.setItem(CUSTOM_THEMES_STORAGE_KEY, JSON.stringify(list));
  } catch {
    // ignore quota issues
  }
}

export function getAllThemes(): CustomThemeDefinition[] {
  return [...BUILTIN_THEMES, ...loadImportedThemes()];
}

export function findThemeById(themeId?: string | null): CustomThemeDefinition {
  const id = (themeId || 'oled').trim();
  const all = getAllThemes();
  return all.find((t) => t.id === id) || BUILTIN_THEMES[0];
}

function normalizeHexColor(raw: string): string | null {
  const trimmed = raw.trim().replace(/;$/, '').trim();
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) return trimmed;
  if (/^#[0-9a-fA-F]{8}$/.test(trimmed)) {
    // tdesktop #rrggbbaa -> rgba()
    const r = parseInt(trimmed.slice(1, 3), 16);
    const g = parseInt(trimmed.slice(3, 5), 16);
    const b = parseInt(trimmed.slice(5, 7), 16);
    const a = parseInt(trimmed.slice(7, 9), 16) / 255;
    if (a >= 0.99) return `#${trimmed.slice(1, 7)}`;
    return `rgba(${r}, ${g}, ${b}, ${a.toFixed(2)})`;
  }
  if (/^-?\d+$/.test(trimmed)) {
    // Android .attheme signed 32-bit ARGB int
    const v = (parseInt(trimmed, 10) >>> 0);
    const a = ((v >>> 24) & 0xff) / 255;
    const r = (v >>> 16) & 0xff;
    const g = (v >>> 8) & 0xff;
    const b = v & 0xff;
    if (a >= 0.99 || a === 0) {
      return `#${[r, g, b].map((n) => n.toString(16).padStart(2, '0')).join('')}`;
    }
    return `rgba(${r}, ${g}, ${b}, ${a.toFixed(2)})`;
  }
  return null;
}

function hexLuminance(color: string): number {
  const m = color.match(/^#([0-9a-fA-F]{6})/);
  if (!m) return 0.1;
  const r = parseInt(m[1].slice(0, 2), 16) / 255;
  const g = parseInt(m[1].slice(2, 4), 16) / 255;
  const b = parseInt(m[1].slice(4, 6), 16) / 255;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function parsePaletteText(content: string): Record<string, string> {
  const map: Record<string, string> = {};
  const lines = content.split(/\r?\n/);
  for (const line of lines) {
    const clean = line.replace(/\/\/.*$/, '').trim();
    if (!clean || clean.startsWith('/*') || clean.startsWith('*')) continue;
    // Match `key: value;` (tdesktop) OR `key=value` (.attheme)
    const m = clean.match(/^([A-Za-z0-9_]+)\s*[:=]\s*([^;]+);?$/);
    if (!m) continue;
    const key = m[1].trim();
    const rawVal = m[2].trim();
    const hex = normalizeHexColor(rawVal);
    if (hex) {
      map[key] = hex;
    } else if (map[rawVal]) {
      // Alias reference like `dialogsBg: windowBg;`
      map[key] = map[rawVal];
    }
  }
  return map;
}

function extractZipEntries(bytes: Uint8Array): Map<string, Uint8Array> {
  const out = new Map<string, Uint8Array>();
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let offset = 0;
  while (offset + 30 <= bytes.length) {
    if (view.getUint32(offset, true) !== 0x04034b50) break;
    const flags = view.getUint16(offset + 6, true);
    const method = view.getUint16(offset + 8, true);
    let compSize = view.getUint32(offset + 18, true);
    const nameLen = view.getUint16(offset + 26, true);
    const extraLen = view.getUint16(offset + 28, true);
    const nameStart = offset + 30;
    const dataStart = nameStart + nameLen + extraLen;
    if (dataStart > bytes.length) break;
    const name = new TextDecoder().decode(bytes.subarray(nameStart, nameStart + nameLen));

    // Handle data descriptor (flag bit 3) by scanning for next local/central header if compSize == 0
    if ((flags & 0x08) !== 0 && compSize === 0) {
      let scan = dataStart;
      while (scan + 4 <= bytes.length) {
        const sig = view.getUint32(scan, true);
        if (sig === 0x04034b50 || sig === 0x02014b50 || sig === 0x08074b50) {
          compSize = scan - dataStart;
          break;
        }
        scan++;
      }
    }
    const dataEnd = Math.min(bytes.length, dataStart + compSize);
    const rawSlice = bytes.subarray(dataStart, dataEnd);
    try {
      if (method === 0) {
        out.set(name, new Uint8Array(rawSlice));
      } else if (method === 8) {
        out.set(name, inflateRaw(rawSlice));
      }
    } catch {
      // skip corrupt entry
    }
    offset = dataEnd;
    if ((flags & 0x08) !== 0 && offset + 16 <= bytes.length && view.getUint32(offset, true) === 0x08074b50) {
      offset += 16;
    }
  }
  return out;
}

export interface ParsedThemeImportResult {
  theme: CustomThemeDefinition;
  bundledWallpaperBlob?: Blob | null;
}

export async function parseTelegramThemeFile(file: File): Promise<ParsedThemeImportResult> {
  const buf = new Uint8Array(await file.arrayBuffer());
  const baseName = file.name.replace(/\.(tdesktop-theme|tdesktop-palette|attheme|json|txt)$/i, '').trim() || 'Custom Theme';

  let paletteText = '';
  let bundledWallpaperBlob: Blob | null = null;

  // Check if ZIP archive (PK\x03\x04) — standard .tdesktop-theme format!
  if (buf.length >= 4 && buf[0] === 0x50 && buf[1] === 0x4b && buf[2] === 0x03 && buf[3] === 0x04) {
    const entries = extractZipEntries(buf);
    for (const [entryName, entryBytes] of entries.entries()) {
      const low = entryName.toLowerCase();
      if (low.endsWith('colors.tdesktop-theme') || low.endsWith('.tdesktop-palette') || low.endsWith('.tdesktop-theme')) {
        paletteText = new TextDecoder().decode(entryBytes);
      } else if (
        !bundledWallpaperBlob &&
        (low.includes('background') || low.includes('tiled')) &&
        (low.endsWith('.jpg') || low.endsWith('.jpeg') || low.endsWith('.png') || low.endsWith('.webp'))
      ) {
        const mime = low.endsWith('.png')
          ? 'image/png'
          : low.endsWith('.webp')
            ? 'image/webp'
            : 'image/jpeg';
        const copy = new Uint8Array(entryBytes);
        bundledWallpaperBlob = new Blob([copy], { type: mime });
      }
    }
  } else {
    paletteText = new TextDecoder().decode(buf);
  }

  let palette: Record<string, string> = {};
  if (file.name.toLowerCase().endsWith('.json')) {
    const parsed = JSON.parse(paletteText) as Record<string, string>;
    for (const [k, v] of Object.entries(parsed)) {
      if (typeof v === 'string') {
        const norm = normalizeHexColor(v);
        if (norm) palette[k] = norm;
      }
    }
  } else {
    palette = parsePaletteText(paletteText);
  }

  const pick = (...keys: string[]): string | undefined => {
    for (const k of keys) {
      if (palette[k]) return palette[k];
    }
    return undefined;
  };

  const bgChrome = pick('windowBg', 'dialogsBg', 'titleBg', 'actionBarDefault', '--bg-chrome') || '#17212b';
  const bgCanvas = pick('historyComposeAreaBg', 'chat_wallpaper', 'windowBg', '--bg-chat-canvas') || bgChrome;
  const isLight = hexLuminance(bgChrome) > 0.55;

  const bgList = pick('dialogsBg', 'windowBg', '--bg-list') || bgChrome;
  const bgElevated = pick('windowBgOver', 'dialogsBgOver', 'boxBg', '--bg-elevated') || (isLight ? '#f4f6f8' : '#1e2c3a');
  const bgElevated2 = pick('windowBgRipple', 'menuBgOver', '--bg-elevated-2') || bgElevated;
  const hairline = pick('shadowFg', 'dialogsDividerFg', 'windowShadowFg', '--hairline') || (isLight ? '#dde2e7' : 'rgba(255,255,255,0.07)');
  const accent = pick('windowBgActive', 'activeButtonBg', 'windowActiveTextFg', 'dialogsUnreadBg', 'chats_unreadCounter', '--tg-accent') || '#4082bc';
  const activeDialog = pick('dialogsBgActive', 'windowBgActive', '--dialogs-bg-active') || accent;
  const bubbleIn = pick('msgInBg', 'chat_inBubble', '--bubble-in-bg') || (isLight ? '#ffffff' : '#182533');
  const bubbleOut = pick('msgOutBg', 'chat_outBubble', '--bubble-out-bg') || (isLight ? '#effdde' : '#2b5278');
  const textPrimary = pick('windowFg', 'historyTextInFg', 'dialogsNameFg', 'windowBackgroundWhiteBlackText', '--text-primary') || (isLight ? '#111111' : '#f2f2f4');
  const textSecondary = pick('windowSubTextFg', 'dialogsTextFg', 'msgInDateFg', '--text-secondary') || (isLight ? '#636d79' : '#96a6b5');
  const textTertiary = pick('dialogsDateFg', 'windowSubTextFgOver', '--text-tertiary') || (isLight ? '#8d96a0' : '#6c7c8c');
  const bubbleOutFg = pick('historyTextOutFg', 'windowFg', '--bubble-out-fg') || (hexLuminance(bubbleOut) > 0.55 ? '#111111' : '#ffffff');
  const badgeMuted = pick('dialogsUnreadBgMuted', 'chats_unreadCounterMuted', '--badge-muted-bg') || '#3e546a';

  const tokens: Record<string, string> = {
    '--bg-oled': bgCanvas,
    '--bg-chrome': bgChrome,
    '--bg-list': bgList,
    '--bg-chat-canvas': bgCanvas,
    '--bg-elevated': bgElevated,
    '--bg-elevated-2': bgElevated2,
    '--hairline': hairline,
    '--glass-border': `1px solid ${hairline}`,
    '--glass-border-subtle': `1px solid ${hairline}`,
    '--bubble-in-bg': bubbleIn,
    '--bubble-in-border': `1px solid ${hairline}`,
    '--bubble-out-bg': bubbleOut,
    '--bubble-out-fg': bubbleOutFg,
    '--dialogs-bg-active': activeDialog,
    '--tg-accent': accent,
    '--badge-active-bg': accent,
    '--badge-muted-bg': badgeMuted,
    '--text-primary': textPrimary,
    '--text-secondary': textSecondary,
    '--text-tertiary': textTertiary,
    '--td-wp-opacity': isLight ? '0.07' : '0.06',
    ...(isLight
      ? {
          '--glass-bg': 'rgba(255, 255, 255, 0.88)',
          '--glass-bg-strong': 'rgba(255, 255, 255, 0.96)',
          '--glass-bg-pill': 'rgba(255, 255, 255, 0.94)',
          '--glass-shadow': '0 12px 32px rgba(15, 23, 42, 0.14)',
        }
      : {}),
  };

  const theme: CustomThemeDefinition = {
    id: `imported_${Date.now().toString(36)}`,
    name: baseName,
    source: 'imported',
    colorScheme: isLight ? 'light' : 'dark',
    previewBg: bgCanvas,
    previewChrome: bgChrome,
    previewInBubble: bubbleIn,
    previewOutBubble: bubbleOut,
    previewAccent: accent,
    tokens,
  };

  return { theme, bundledWallpaperBlob };
}

const ACCENT_CONTROLLED_VARS = new Set([
  '--tg-accent',
  '--tg-accent-soft',
  '--badge-active-bg',
  '--dialogs-bg-active',
  '--bubble-out-bg',
]);

export function applyCustomThemeTokens(theme: CustomThemeDefinition): void {
  const root = document.documentElement;
  for (const key of ALL_MANAGED_THEME_VARS) {
    root.style.removeProperty(key);
  }
  root.setAttribute('data-theme', theme.id);
  root.setAttribute('data-color-scheme', theme.colorScheme);
  root.style.colorScheme = theme.colorScheme;
  const letAccentWin =
    theme.source === 'builtin' && theme.id !== 'day' && theme.id !== 'rose_noir' && theme.id !== 'graphite';
  for (const [k, v] of Object.entries(theme.tokens)) {
    if (letAccentWin && ACCENT_CONTROLLED_VARS.has(k)) {
      continue;
    }
    root.style.setProperty(k, v);
  }
}
