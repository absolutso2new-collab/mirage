import React, { useEffect, useRef, useState } from 'react';
import { getCachedPatternMask } from './GiftBackdropPattern';

let GLYPH_IO: IntersectionObserver | null = null;
const GLYPH_IO_CBS = new WeakMap<Element, (visible: boolean) => void>();

function observeGlyphVisibility(el: Element, cb: (visible: boolean) => void): () => void {
  if (typeof IntersectionObserver === 'undefined') {
    cb(true);
    return () => {};
  }
  if (!GLYPH_IO) {
    GLYPH_IO = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const fn = GLYPH_IO_CBS.get(entry.target);
          if (fn) fn(entry.isIntersecting);
        }
      },
      { rootMargin: '120px' }
    );
  }
  GLYPH_IO_CBS.set(el, cb);
  GLYPH_IO.observe(el);
  return () => {
    GLYPH_IO_CBS.delete(el);
    GLYPH_IO?.unobserve(el);
  };
}

export interface AdaptiveEmojiGlyphProps {
  url?: string | null;
  thumbUrl?: string | null;
  color: string;
  size?: number;
  fallbackEmoji?: string;
  className?: string;
}

const AdaptiveEmojiGlyphInner: React.FC<AdaptiveEmojiGlyphProps> = ({
  url,
  thumbUrl = null,
  color,
  size = 24,
  fallbackEmoji = '✨',
  className = '',
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
    const canvas = canvasRef.current;
    if (!canvas || !url) return;
    let cancelled = false;
    let isVisible = false;

    const paint = async () => {
      if (cancelled || !isVisible) return;
      const mask = await getCachedPatternMask(url, thumbUrl);
      if (cancelled || !canvasRef.current) return;
      if (!mask) {
        setFailed(true);
        return;
      }
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const targetPx = Math.max(12, Math.round(size * dpr));
      canvas.width = targetPx;
      canvas.height = targetPx;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.clearRect(0, 0, targetPx, targetPx);
      ctx.globalCompositeOperation = 'source-over';
      ctx.drawImage(mask, 0, 0, targetPx, targetPx);
      ctx.globalCompositeOperation = 'source-in';
      ctx.fillStyle = color || '#ffffff';
      ctx.fillRect(0, 0, targetPx, targetPx);
      ctx.globalCompositeOperation = 'source-over';
    };

    const stopObs = observeGlyphVisibility(canvas, (visible) => {
      isVisible = visible;
      if (visible) {
        void paint();
      }
    });

    return () => {
      cancelled = true;
      stopObs();
      canvas.width = 0;
      canvas.height = 0;
    };
  }, [url, thumbUrl, color, size]);

  if (!url || failed) {
    return (
      <span
        className={`td-adaptive-emoji-fallback ${className}`}
        style={{
          width: size,
          height: size,
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontSize: Math.round(size * 0.72),
          color,
        }}
      >
        {fallbackEmoji}
      </span>
    );
  }

  return (
    <canvas
      ref={canvasRef}
      className={className}
      style={{ width: size, height: size, display: 'block', flexShrink: 0 }}
      aria-hidden="true"
    />
  );
};

export const AdaptiveEmojiGlyph = React.memo(AdaptiveEmojiGlyphInner);
