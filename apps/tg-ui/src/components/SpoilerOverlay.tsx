import React, { useEffect, useRef, useState } from 'react';
import { isWindowActive, subscribeWindowActivity } from '../utils/windowActivity';

export interface SpoilerOverlayProps {
  width?: number;
  height?: number;
  powerSaving?: boolean;
  onReveal?: () => void;
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  alpha: number;
}

const spoilerVisibilityCallbacks = new Map<Element, (visible: boolean) => void>();
let sharedSpoilerObserver: IntersectionObserver | null = null;

function observeSpoilerVisibility(el: Element, cb: (visible: boolean) => void): () => void {
  spoilerVisibilityCallbacks.set(el, cb);
  if (!sharedSpoilerObserver && typeof IntersectionObserver !== 'undefined') {
    sharedSpoilerObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const fn = spoilerVisibilityCallbacks.get(entry.target);
          if (fn) fn(entry.isIntersecting);
        }
      },
      { threshold: 0.01 }
    );
  }
  sharedSpoilerObserver?.observe(el);
  return () => {
    spoilerVisibilityCallbacks.delete(el);
    sharedSpoilerObserver?.unobserve(el);
  };
}

const spoilerTickerSubs = new Set<(now: number) => void>();
let spoilerTickerTimer: number | null = null;

function subscribeSpoilerTicker(cb: (now: number) => void): () => void {
  spoilerTickerSubs.add(cb);
  if (spoilerTickerTimer === null && typeof window !== 'undefined') {
    spoilerTickerTimer = window.setInterval(() => {
      if (!isWindowActive()) return;
      const now = performance.now();
      spoilerTickerSubs.forEach((fn) => fn(now));
    }, 42);
  }
  return () => {
    spoilerTickerSubs.delete(cb);
    if (spoilerTickerSubs.size === 0 && spoilerTickerTimer !== null) {
      window.clearInterval(spoilerTickerTimer);
      spoilerTickerTimer = null;
    }
  };
}

export const SpoilerOverlay: React.FC<SpoilerOverlayProps> = ({
  powerSaving = false,
  onReveal,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const revealTimerRef = useRef<number | null>(null);
  const [dispersing, setDispersing] = useState(false);

  useEffect(() => {
    return () => {
      if (revealTimerRef.current !== null) {
        window.clearTimeout(revealTimerRef.current);
        revealTimerRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const w = 180;
    const h = 140;
    canvas.width = w;
    canvas.height = h;

    const particles: Particle[] = Array.from({ length: 48 }, (_, idx) => {
      const seed = (idx * 7919) % 1000;
      return {
        x: ((seed * 37) % w),
        y: ((seed * 53) % h),
        vx: (((seed % 11) - 5) / 11) * (dispersing ? 4.2 : 0.45),
        vy: ((((seed * 3) % 11) - 5) / 11) * (dispersing ? 4.2 : 0.45),
        r: idx % 3 === 0 ? 2 : 1.5,
        alpha: 0.45 + ((idx % 5) * 0.1),
      };
    });

    const drawFrame = (decay: number) => {
      ctx.clearRect(0, 0, w, h);
      ctx.fillStyle = '#12161c';
      ctx.globalAlpha = 0.58 * decay;
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = '#ffffff';
      for (const p of particles) {
        p.x = (p.x + p.vx + w) % w;
        p.y = (p.y + p.vy + h) % h;
        ctx.globalAlpha = p.alpha * decay;
        ctx.fillRect(p.x, p.y, p.r, p.r);
      }
      ctx.globalAlpha = 1;
    };

    const reducedMotion =
      powerSaving ||
      (typeof window !== 'undefined' &&
        window.matchMedia?.('(prefers-reduced-motion: reduce)').matches);

    if (reducedMotion && !dispersing) {
      drawFrame(1);
      const unobserveReduced = observeSpoilerVisibility(canvas, (vis) => {
        if (!vis) {
          canvas.width = 0;
          canvas.height = 0;
        } else {
          canvas.width = w;
          canvas.height = h;
          drawFrame(1);
        }
      });
      return () => {
        unobserveReduced();
        canvas.width = 0;
        canvas.height = 0;
      };
    }

    const startedAt = performance.now();
    let inView = true;

    const unobserve = observeSpoilerVisibility(canvas, (vis) => {
      inView = vis;
      if (!vis) {
        canvas.width = 0;
        canvas.height = 0;
      } else if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
        drawFrame(1);
      }
    });

    const unsubTick = subscribeSpoilerTicker((now) => {
      if (!inView && !dispersing) return;
      if (dispersing) {
        const t = Math.min(1, (now - startedAt) / 250);
        drawFrame(1 - t);
        return;
      }
      drawFrame(1);
    });

    const unsubActivity = subscribeWindowActivity((active) => {
      if (active && inView) {
        drawFrame(1);
      }
    });
    drawFrame(1);
    return () => {
      unobserve();
      unsubTick();
      unsubActivity();
      canvas.width = 0;
      canvas.height = 0;
    };
  }, [dispersing, powerSaving]);

  const handleClick = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.preventDefault();
    e.stopPropagation();
    if (dispersing) return;
    setDispersing(true);
    revealTimerRef.current = window.setTimeout(() => {
      revealTimerRef.current = null;
      onReveal?.();
    }, 250);
  };

  return (
    <button
      type="button"
      className={`tg-spoiler-overlay ${dispersing ? 'is-dispersing' : ''}`}
      onClick={handleClick}
      aria-label="Показать скрытое медиа"
      title="Нажмите, чтобы показать"
    >
      <canvas ref={canvasRef} className="tg-spoiler-canvas" />
      <span className="tg-spoiler-hint">Спойлер</span>
    </button>
  );
};
