import React, { useEffect, useRef } from 'react';
import { ungzip } from 'pako';
import lottie from 'lottie-web';
import { acquireMediaBytes, toCacheKey } from '../api/mediaCache';

/**
 * Official normalized pattern coordinates matching tdesktop's
 * `PatternBgPointsSmall` / `PatternBgPoints` (ui/top_background_gradient.cpp).
 */
const PATTERN_POINTS: ReadonlyArray<{ x: number; y: number; scale: number; alpha: number }> = [
  { x: 0.5, y: 0.066, scale: 0.52, alpha: 0.2 },
  { x: 0.177, y: 0.168, scale: 0.58, alpha: 0.24 },
  { x: 0.822, y: 0.168, scale: 0.58, alpha: 0.24 },
  { x: 0.37, y: 0.168, scale: 0.72, alpha: 0.3 },
  { x: 0.63, y: 0.168, scale: 0.72, alpha: 0.3 },
  { x: 0.277, y: 0.308, scale: 0.8, alpha: 0.32 },
  { x: 0.723, y: 0.308, scale: 0.8, alpha: 0.32 },
  { x: 0.13, y: 0.42, scale: 0.56, alpha: 0.22 },
  { x: 0.87, y: 0.42, scale: 0.56, alpha: 0.22 },
  { x: 0.27, y: 0.533, scale: 0.76, alpha: 0.3 },
  { x: 0.73, y: 0.533, scale: 0.76, alpha: 0.3 },
  { x: 0.2, y: 0.73, scale: 0.72, alpha: 0.28 },
  { x: 0.8, y: 0.73, scale: 0.72, alpha: 0.28 },
  { x: 0.302, y: 0.825, scale: 0.54, alpha: 0.22 },
  { x: 0.698, y: 0.825, scale: 0.54, alpha: 0.22 },
  { x: 0.5, y: 0.876, scale: 0.64, alpha: 0.25 },
  { x: 0.144, y: 0.936, scale: 0.5, alpha: 0.2 },
  { x: 0.856, y: 0.936, scale: 0.5, alpha: 0.2 },
];

const MAX_PATTERN_MASKS = 48;
const PATTERN_MASK_PROMISES = new Map<string, Promise<HTMLCanvasElement | null>>();
const PATTERN_VISIBILITY_CBS = new WeakMap<Element, (visible: boolean) => void>();
let PATTERN_IO: IntersectionObserver | null = null;

function observePatternVisibility(el: Element, cb: (visible: boolean) => void): () => void {
  if (typeof IntersectionObserver === 'undefined') {
    cb(true);
    return () => {};
  }
  if (!PATTERN_IO) {
    PATTERN_IO = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const fn = PATTERN_VISIBILITY_CBS.get(entry.target);
          if (fn) fn(entry.isIntersecting);
        }
      },
      { rootMargin: '220px' }
    );
  }
  PATTERN_VISIBILITY_CBS.set(el, cb);
  PATTERN_IO.observe(el);
  return () => {
    PATTERN_VISIBILITY_CBS.delete(el);
    PATTERN_IO?.unobserve(el);
  };
}

let activeSvgExtracts = 0;
const svgExtractWaiters: Array<() => void> = [];

async function withSvgExtractSlot<T>(task: () => T): Promise<T> {
  if (activeSvgExtracts >= 2) {
    await new Promise<void>((resolve) => svgExtractWaiters.push(resolve));
  }
  activeSvgExtracts++;
  try {
    await new Promise<void>((resolve) => window.setTimeout(resolve, 0));
    return task();
  } finally {
    activeSvgExtracts = Math.max(0, activeSvgExtracts - 1);
    const next = svgExtractWaiters.shift();
    if (next) next();
  }
}

async function gunzipTextOffMain(bytes: Uint8Array): Promise<string> {
  if (typeof DecompressionStream !== 'undefined') {
    try {
      const ds = new DecompressionStream('gzip');
      const copy = new Uint8Array(bytes.byteLength);
      copy.set(bytes);
      const stream = new Blob([copy]).stream().pipeThrough(ds);
      return await new Response(stream).text();
    } catch {
      // fallback below
    }
  }
  return new TextDecoder().decode(ungzip(bytes));
}

export function trimPatternMaskCache(): void {
  for (const promise of PATTERN_MASK_PROMISES.values()) {
    void promise.then((c) => {
      if (c) {
        c.width = 0;
        c.height = 0;
      }
    });
  }
  PATTERN_MASK_PROMISES.clear();
}

async function extractLottieFirstFrameCanvas(animationData: unknown): Promise<HTMLCanvasElement | null> {
  if (typeof document === 'undefined') return null;
  const canvas = document.createElement('canvas');
  canvas.width = 72;
  canvas.height = 72;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return null;
  let anim: ReturnType<typeof lottie.loadAnimation<'canvas'>> | null = null;
  try {
    const options = {
      renderer: 'canvas',
      loop: false,
      autoplay: false,
      animationData,
      rendererSettings: {
        context: ctx,
        dpr: 1,
        clearCanvas: true,
        preserveAspectRatio: 'xMidYMid meet',
        progressiveLoad: false,
      },
    } as unknown as Parameters<typeof lottie.loadAnimation<'canvas'>>[0];
    anim = lottie.loadAnimation<'canvas'>(options);
    anim.setSubframe(false);
    await new Promise<void>((resolve) => {
      let doneFlag = false;
      let tid = 0;
      const done = () => {
        if (doneFlag) return;
        doneFlag = true;
        if (tid) window.clearTimeout(tid);
        resolve();
      };
      anim?.addEventListener('DOMLoaded', done);
      tid = window.setTimeout(done, 120);
    });
    const total = Math.max(1, Math.floor(anim.totalFrames || 1));
    for (const f of [0, Math.round(total * 0.25), Math.round(total * 0.5)]) {
      ctx.clearRect(0, 0, 72, 72);
      anim.goToAndStop(Math.min(f, total - 1), true);
      const data = ctx.getImageData(0, 0, 72, 72).data;
      let nonEmpty = false;
      for (let i = 3; i < data.length; i += 16) {
        if (data[i] !== 0) {
          nonEmpty = true;
          break;
        }
      }
      if (nonEmpty) break;
    }
    return canvas;
  } catch {
    canvas.width = 0;
    canvas.height = 0;
    return null;
  } finally {
    anim?.destroy();
  }
}

function loadImageFromBlob(blob: Blob): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const url = URL.createObjectURL(blob);
    const img = new Image();
    img.onload = () => {
      URL.revokeObjectURL(url);
      resolve(img);
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      resolve(null);
    };
    img.src = url;
  });
}

async function fetchPatternMask(url: string, fallbackUrl?: string | null): Promise<HTMLCanvasElement | null> {
  const tryUrl = async (target: string): Promise<HTMLCanvasElement | null> => {
    const payload = await acquireMediaBytes(target);
    if (!payload || payload.bytes.byteLength === 0) return null;
    const { bytes, mime } = payload;

    if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
      try {
        const json = JSON.parse(await gunzipTextOffMain(bytes));
        return await withSvgExtractSlot(() => extractLottieFirstFrameCanvas(json));
      } catch {
        return null;
      }
    }
    if (bytes.length >= 2 && (bytes[0] === 0x7b || bytes[0] === 0x5b)) {
      try {
        const json = JSON.parse(new TextDecoder().decode(bytes));
        return await withSvgExtractSlot(() => extractLottieFirstFrameCanvas(json));
      } catch {
        return null;
      }
    }

    const imgBlob = new Blob([new Uint8Array(bytes)], { type: mime || 'image/webp' });
    const img = await loadImageFromBlob(imgBlob);
    if (!img) return null;

    const canvas = document.createElement('canvas');
    canvas.width = 72;
    canvas.height = 72;
    const ctx = canvas.getContext('2d');
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, 72, 72);
    return canvas;
  };

  try {
    const primary = await tryUrl(url);
    if (primary) return primary;
  } catch {
    // fallback below
  }
  if (fallbackUrl && fallbackUrl !== url) {
    try {
      return await tryUrl(fallbackUrl);
    } catch {
      return null;
    }
  }
  return null;
}

export function getCachedPatternMask(url: string, fallbackUrl?: string | null): Promise<HTMLCanvasElement | null> {
  const key = toCacheKey(url);
  let pending = PATTERN_MASK_PROMISES.get(key);
  if (!pending) {
    pending = fetchPatternMask(url, fallbackUrl).then((mask) => {
      if (!mask) PATTERN_MASK_PROMISES.delete(key);
      return mask;
    });
    if (PATTERN_MASK_PROMISES.size > MAX_PATTERN_MASKS) {
      const first = PATTERN_MASK_PROMISES.keys().next().value;
      if (first !== undefined) {
        const evicted = PATTERN_MASK_PROMISES.get(first);
        PATTERN_MASK_PROMISES.delete(first);
        if (evicted) {
          void evicted.then((c) => {
            if (c) {
              c.width = 0;
              c.height = 0;
            }
          });
        }
      }
    }
    PATTERN_MASK_PROMISES.set(key, pending);
  }
  return pending;
}

export interface GiftBackdropPatternProps {
  patternUrl?: string | null;
  patternThumbUrl?: string | null;
  patternColor?: string | null;
  variant?: 'card' | 'hero';
}

const GiftBackdropPatternInner: React.FC<GiftBackdropPatternProps> = ({
  patternUrl,
  patternThumbUrl = null,
  patternColor,
  variant = 'card',
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !patternUrl) return;
    let cancelled = false;
    let rendered = false;

    const render = async () => {
      if (rendered || cancelled) return;
      rendered = true;
      const mask = await getCachedPatternMask(patternUrl, patternThumbUrl);
      if (cancelled || !mask || !canvasRef.current) return;

      const parent = canvas.parentElement;
      const w = parent?.clientWidth || (variant === 'hero' ? 360 : 120);
      const h = parent?.clientHeight || (variant === 'hero' ? 220 : 120);
      const dpr = variant === 'card' ? 1 : Math.min(window.devicePixelRatio || 1, 2);

      canvas.width = Math.max(1, Math.round(w * dpr));
      canvas.height = Math.max(1, Math.round(h * dpr));

      const tint = document.createElement('canvas');
      tint.width = mask.width;
      tint.height = mask.height;
      const tCtx = tint.getContext('2d');
      if (!tCtx) return;
      tCtx.drawImage(mask, 0, 0);
      tCtx.globalCompositeOperation = 'source-in';
      tCtx.fillStyle = patternColor || 'rgba(255, 255, 255, 0.72)';
      tCtx.fillRect(0, 0, tint.width, tint.height);

      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, w, h);

      const baseSize = Math.max(14, Math.min(w, h) * (variant === 'hero' ? 0.14 : 0.175));
      for (const pt of PATTERN_POINTS) {
        const iconSize = baseSize * pt.scale;
        const cx = pt.x * w;
        const cy = pt.y * h;
        ctx.globalAlpha = pt.alpha;
        ctx.drawImage(tint, cx - iconSize / 2, cy - iconSize / 2, iconSize, iconSize);
      }
      ctx.restore();
      tint.width = 0;
      tint.height = 0;
    };

    const stopObs = observePatternVisibility(canvas, (visible) => {
      if (visible) {
        void render();
      } else if (rendered) {
        rendered = false;
        canvas.width = 0;
        canvas.height = 0;
      }
    });

    return () => {
      cancelled = true;
      stopObs();
      canvas.width = 0;
      canvas.height = 0;
    };
  }, [patternUrl, patternThumbUrl, patternColor, variant]);

  if (!patternUrl) return null;

  return <canvas ref={canvasRef} className="ios-gift-pattern-canvas" aria-hidden="true" />;
};

export const GiftBackdropPattern = React.memo(GiftBackdropPatternInner);
