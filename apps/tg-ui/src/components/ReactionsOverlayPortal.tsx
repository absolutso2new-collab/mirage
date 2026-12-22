import React, { useEffect, useRef } from 'react';
import { StickerPlayer } from './StickerPlayer';

export interface ActiveReactionEffect {
  id: string;
  docUrl: string;
  x: number;
  y: number;
  initialScrollTop: number;
}

export interface ReactionsOverlayPortalProps {
  effects: ActiveReactionEffect[];
  scrollRef: React.RefObject<HTMLElement | null>;
  onEffectComplete: (id: string) => void;
}

export const ReactionsOverlayPortal: React.FC<ReactionsOverlayPortalProps> = ({
  effects,
  scrollRef,
  onEffectComplete,
}) => {
  const layerRef = useRef<HTMLDivElement | null>(null);
  const initialRef = useRef<Map<string, { x: number; y: number; scrollTop: number }>>(new Map());

  useEffect(() => {
    const activeIds = new Set(effects.map((e) => e.id));
    for (const k of initialRef.current.keys()) {
      if (!activeIds.has(k)) {
        initialRef.current.delete(k);
      }
    }
    for (const eff of effects) {
      if (!initialRef.current.has(eff.id)) {
        initialRef.current.set(eff.id, {
          x: eff.x,
          y: eff.y,
          scrollTop: eff.initialScrollTop,
        });
      }
    }
  }, [effects]);

  useEffect(() => {
    const el = scrollRef.current;
    const layer = layerRef.current;
    if (!el || !layer || effects.length === 0) return;

    const syncPositions = () => {
      const currentScrollTop = el.scrollTop;
      const children = layer.querySelectorAll<HTMLElement>('[data-effect-id]');
      children.forEach((node) => {
        const effId = node.dataset.effectId;
        if (!effId) return;
        const origin = initialRef.current.get(effId);
        if (!origin) return;
        const dy = origin.y - (currentScrollTop - origin.scrollTop);
        node.style.transform = `translate3d(${origin.x}px, ${dy}px, 0)`;
      });
    };

    syncPositions();
    el.addEventListener('scroll', syncPositions, { passive: true });
    return () => {
      el.removeEventListener('scroll', syncPositions);
    };
  }, [effects.length, scrollRef]);

  useEffect(() => {
    if (effects.length === 0) return;
    const timers = effects.map((eff) =>
      window.setTimeout(() => {
        onEffectComplete(eff.id);
      }, 2800),
    );
    return () => {
      timers.forEach((t) => window.clearTimeout(t));
    };
  }, [effects, onEffectComplete]);

  if (effects.length === 0) {
    return null;
  }

  return (
    <div ref={layerRef} className="reactions-overlay-portal" aria-hidden="true">
      {effects.map((eff) => (
        <div
          key={eff.id}
          data-effect-id={eff.id}
          className="reaction-effect-anchor"
          style={{
            transform: `translate3d(${eff.x}px, ${eff.y}px, 0)`,
          }}
        >
          <StickerPlayer
            src={eff.docUrl}
            format="tgs"
            size={128}
            playMode="once"
            fallbackEmoji=""
            hideLoadingPlaceholder
            onComplete={() => onEffectComplete(eff.id)}
          />
        </div>
      ))}
    </div>
  );
};
