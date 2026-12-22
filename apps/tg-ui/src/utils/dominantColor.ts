export interface ExtractedDominantTone {
  bg: string;
  bgHover: string;
  accent: string;
  rgb: [number, number, number];
}

const MAX_DOMINANT_CACHE = 128;
const DOMINANT_CACHE = new Map<string, ExtractedDominantTone>();

function normalizeDominantKey(url: string): string {
  try {
    const parsed = new URL(url, window.location.origin);
    parsed.searchParams.delete('token');
    return parsed.toString();
  } catch {
    return url.split('?')[0];
  }
}

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

function rgbToHex(r: number, g: number, b: number): string {
  const h = (n: number) => clamp(Math.round(n), 0, 255).toString(16).padStart(2, '0');
  return `#${h(r)}${h(g)}${h(b)}`;
}

export function extractDominantColorFromImage(img: HTMLImageElement): ExtractedDominantTone | null {
  try {
    const w = img.naturalWidth;
    const h = img.naturalHeight;
    if (!w || !h) return null;

    const canvas = document.createElement('canvas');
    const sample = 28;
    canvas.width = sample;
    canvas.height = sample;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;

    // Crop inward by 10% on each side so black letterboxing frames don't pollute dominant color
    const cropX = Math.floor(w * 0.1);
    const cropY = Math.floor(h * 0.1);
    const cropW = Math.max(1, w - cropX * 2);
    const cropH = Math.max(1, h - cropY * 2);
    ctx.drawImage(img, cropX, cropY, cropW, cropH, 0, 0, sample, sample);

    const data = ctx.getImageData(0, 0, sample, sample).data;
    let sumR = 0;
    let sumG = 0;
    let sumB = 0;
    let weightSum = 0;

    for (let i = 0; i < data.length; i += 4) {
      const a = data[i + 3];
      if (a < 180) continue;
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const maxC = Math.max(r, g, b);
      const minC = Math.min(r, g, b);
      const sat = maxC > 0 ? (maxC - minC) / maxC : 0;
      const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;

      // Skip near-pure black bars and blown-out white speculars
      if (luma < 0.06 || luma > 0.94) continue;
      // Weight vivid tones higher so album art tint matches Telegram's color extraction
      const weight = 0.35 + sat * 2.4;
      sumR += r * weight;
      sumG += g * weight;
      sumB += b * weight;
      weightSum += weight;
    }

    if (weightSum <= 0.01) return null;
    let r = sumR / weightSum;
    let g = sumG / weightSum;
    let b = sumB / weightSum;

    // Clamp relative luminance to dark band (~0.10..0.24) so white text always achieves >= 4.5:1 WCAG contrast
    const relLuma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
    if (relLuma > 0.28) {
      const scale = 0.24 / relLuma;
      r *= scale;
      g *= scale;
      b *= scale;
    } else if (relLuma < 0.09) {
      const boost = 0.12 / Math.max(relLuma, 0.03);
      r = clamp(r * boost, 22, 110);
      g = clamp(g * boost, 22, 110);
      b = clamp(b * boost, 26, 120);
    }

    // Slightly enrich saturation for crisp Telegram-style music band tint
    const avg = (r + g + b) / 3;
    r = clamp(avg + (r - avg) * 1.18, 18, 165);
    g = clamp(avg + (g - avg) * 1.18, 18, 165);
    b = clamp(avg + (b - avg) * 1.18, 22, 175);

    const bg = rgbToHex(r, g, b);
    const bgHover = rgbToHex(r * 1.14, g * 1.14, b * 1.14);
    const accent = rgbToHex(clamp(r * 1.7 + 36, 90, 240), clamp(g * 1.7 + 36, 90, 240), clamp(b * 1.7 + 36, 90, 245));
    return {
      bg,
      bgHover,
      accent,
      rgb: [Math.round(r), Math.round(g), Math.round(b)],
    };
  } catch {
    return null;
  }
}

export async function getDominantColorFromUrl(url: string): Promise<ExtractedDominantTone | null> {
  if (!url) return null;
  const key = normalizeDominantKey(url);
  const cached = DOMINANT_CACHE.get(key);
  if (cached) return cached;

  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      const tone = extractDominantColorFromImage(img);
      if (tone) {
        if (DOMINANT_CACHE.size >= MAX_DOMINANT_CACHE) {
          const oldest = DOMINANT_CACHE.keys().next().value;
          if (oldest !== undefined) DOMINANT_CACHE.delete(oldest);
        }
        DOMINANT_CACHE.set(key, tone);
      }
      resolve(tone);
    };
    img.onerror = () => resolve(null);
    img.src = url;
  });
}
