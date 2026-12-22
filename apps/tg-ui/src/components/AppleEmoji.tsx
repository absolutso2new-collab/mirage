import React from 'react';
import rawEmojiData from '../utils/appleEmojiMap.json';

interface AppleEmojiSheetData {
  cols: number;
  rows: number;
  map: Record<string, [number, number]>;
}

const SHEET_DATA = rawEmojiData as unknown as AppleEmojiSheetData;
const SHEET_MAP = SHEET_DATA.map;
const SHEET_COLS = SHEET_DATA.cols || 62;
const SHEET_ROWS = SHEET_DATA.rows || 62;
// emoji-datasource-apple 64px sheet: 64px glyph + 1px padding on each side = 66px stride
const CELL_PX = 64;
const PAD_PX = 1;
const STRIDE_PX = CELL_PX + PAD_PX * 2;
const SHEET_W_PX = SHEET_COLS * STRIDE_PX;
const SHEET_H_PX = SHEET_ROWS * STRIDE_PX;
const BG_SIZE_X = ((SHEET_W_PX / CELL_PX) * 100).toFixed(4);
const BG_SIZE_Y = ((SHEET_H_PX / CELL_PX) * 100).toFixed(4);

interface IntlSegmenterLike {
  segment(input: string): Iterable<{ segment: string }>;
}

const SegmenterCtor =
  typeof Intl !== 'undefined'
    ? (Intl as unknown as { Segmenter?: new (locale?: string, opts?: { granularity: string }) => IntlSegmenterLike }).Segmenter
    : undefined;

const GRAPHEME_SEGMENTER: IntlSegmenterLike | null =
  typeof SegmenterCtor === 'function' ? new SegmenterCtor(undefined, { granularity: 'grapheme' }) : null;

function graphemeToKey(grapheme: string, stripFe0f: boolean): string {
  const parts: string[] = [];
  for (const ch of grapheme) {
    const cp = ch.codePointAt(0);
    if (cp === undefined) continue;
    if (stripFe0f && cp === 0xfe0f) continue;
    parts.push(cp.toString(16).padStart(4, '0'));
  }
  return parts.join('-');
}

export function lookupAppleEmoji(grapheme: string): [number, number] | null {
  if (!grapheme) return null;
  // Fast skip for plain ASCII / Cyrillic / Latin text
  const firstCp = grapheme.codePointAt(0);
  if (firstCp === undefined) return null;
  if (firstCp < 0x2000 && firstCp !== 0x00a9 && firstCp !== 0x00ae && !grapheme.includes('\u20e3')) {
    return null;
  }
  if (firstCp >= 0x0400 && firstCp <= 0x052f) {
    return null;
  }

  const exact = graphemeToKey(grapheme, false);
  const directHit = SHEET_MAP[exact];
  if (directHit) return directHit;

  const stripped = graphemeToKey(grapheme, true);
  if (stripped !== exact && SHEET_MAP[stripped]) {
    return SHEET_MAP[stripped];
  }

  // Some single-codepoint emojis are indexed with -fe0f in datasource
  const withFe0f = `${stripped}-fe0f`;
  if (SHEET_MAP[withFe0f]) {
    return SHEET_MAP[withFe0f];
  }

  return null;
}

export function getAppleEmojiStyle(
  coords: [number, number],
  sizePx?: number
): React.CSSProperties {
  const [sx, sy] = coords;
  const xPct = (((sx * STRIDE_PX + PAD_PX) / (SHEET_W_PX - CELL_PX)) * 100).toFixed(5);
  const yPct = (((sy * STRIDE_PX + PAD_PX) / (SHEET_H_PX - CELL_PX)) * 100).toFixed(5);
  return {
    width: sizePx ? `${sizePx}px` : '1.22em',
    height: sizePx ? `${sizePx}px` : '1.22em',
    backgroundPosition: `${xPct}% ${yPct}%`,
    backgroundSize: `${BG_SIZE_X}% ${BG_SIZE_Y}%`,
  };
}

export interface AppleEmojiProps {
  emoji: string;
  size?: number;
  className?: string;
}

export const AppleEmoji: React.FC<AppleEmojiProps> = React.memo(({ emoji, size, className = '' }) => {
  const trimmed = emoji.trim();
  const coords = lookupAppleEmoji(trimmed);
  if (!coords) {
    return (
      <span
        className={`apple-emoji-fallback ${className}`}
        style={size ? { fontSize: size, lineHeight: 1 } : undefined}
      >
        {trimmed}
      </span>
    );
  }
  return (
    <span
      className={`apple-emoji ${className}`}
      role="img"
      aria-label={trimmed}
      style={getAppleEmojiStyle(coords, size)}
    >
      {trimmed}
    </span>
  );
});

const EMOJI_CANDIDATE_RE = /[\u{00A9}\u{00AE}\u{203C}-\u{3299}\u{1F000}-\u{1FAFF}\u{20E3}]/u;
const MAX_EMOJI_RENDER_CACHE = 500;
const EMOJI_RENDER_CACHE = new Map<string, React.ReactNode>();

export function renderTextWithAppleEmojis(
  text: string,
  sizePx?: number,
  keyPrefix = 'ae'
): React.ReactNode {
  if (!text || !EMOJI_CANDIDATE_RE.test(text)) {
    return text;
  }

  const cacheKey = `${sizePx ?? 'em'}:${text}`;
  const cachedHit = EMOJI_RENDER_CACHE.get(cacheKey);
  if (cachedHit !== undefined) {
    return cachedHit;
  }

  const graphemes: string[] = GRAPHEME_SEGMENTER
    ? Array.from(GRAPHEME_SEGMENTER.segment(text), (s) => s.segment)
    : Array.from(text);

  const nodes: React.ReactNode[] = [];
  let textBuf = '';
  let idx = 0;

  for (const g of graphemes) {
    const coords = lookupAppleEmoji(g);
    if (coords) {
      if (textBuf) {
        nodes.push(textBuf);
        textBuf = '';
      }
      nodes.push(
        <span
          key={`${keyPrefix}_${idx++}`}
          className="apple-emoji"
          role="img"
          aria-label={g}
          style={getAppleEmojiStyle(coords, sizePx)}
        >
          {g}
        </span>
      );
    } else {
      textBuf += g;
    }
  }

  const result: React.ReactNode = nodes.length === 0 ? text : (textBuf ? [...nodes, textBuf] : nodes);
  if (EMOJI_RENDER_CACHE.size >= MAX_EMOJI_RENDER_CACHE) {
    const oldest = EMOJI_RENDER_CACHE.keys().next().value;
    if (oldest !== undefined) EMOJI_RENDER_CACHE.delete(oldest);
  }
  EMOJI_RENDER_CACHE.set(cacheKey, result);
  return result;
}
