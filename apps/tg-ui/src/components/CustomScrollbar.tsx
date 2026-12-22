import React, { useCallback, useEffect, useRef, useState } from 'react';
import { isFastScrolling } from '../utils/scrollActivity';

export interface CustomScrollbarProps {
  scrollRef: React.RefObject<HTMLElement | null>;
  variant?: 'list' | 'chat';
  contentVersion?: unknown;
  className?: string;
  onUserScrollStart?: () => void;
}

interface ThumbGeometry {
  visible: boolean;
  thumbHeight: number;
  thumbTop: number;
  maxScroll: number;
  trackHeight: number;
}

const MIN_THUMB_HEIGHT = 20;
const TRACK_PADDING_PX = 3;

const CustomScrollbarInner: React.FC<CustomScrollbarProps> = ({
  scrollRef,
  variant = 'list',
  contentVersion,
  className = '',
  onUserScrollStart,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const thumbRef = useRef<HTMLDivElement | null>(null);
  const hideTimerRef = useRef<number | null>(null);
  const geomRef = useRef<ThumbGeometry>({
    visible: false,
    thumbHeight: MIN_THUMB_HEIGHT,
    thumbTop: 0,
    maxScroll: 0,
    trackHeight: 0,
  });
  const dragStateRef = useRef<{
    pointerId: number;
    startY: number;
    startScrollTop: number;
    maxScroll: number;
    maxThumbTravel: number;
  } | null>(null);

  const [visible, setVisible] = useState(false);
  const [active, setActive] = useState(false);
  const [hovered, setHovered] = useState(false);
  const [dragging, setDragging] = useState(false);

  const hoveredRef = useRef(false);
  const draggingRef = useRef(false);
  const visibleRef = useRef(false);
  hoveredRef.current = hovered;
  draggingRef.current = dragging;
  visibleRef.current = visible;

  const scheduleHide = useCallback(() => {
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current);
      hideTimerRef.current = null;
    }
    if (hoveredRef.current || draggingRef.current) {
      return;
    }
    hideTimerRef.current = window.setTimeout(() => {
      if (!hoveredRef.current && !draggingRef.current) {
        setActive(false);
      }
      hideTimerRef.current = null;
    }, 1000);
  }, []);

  const recompute = useCallback((showBriefly: boolean) => {
    const el = scrollRef.current;
    if (!el) {
      if (visibleRef.current) {
        geomRef.current = { ...geomRef.current, visible: false };
        setVisible(false);
      }
      return;
    }
    const { scrollTop, scrollHeight, clientHeight } = el;
    const maxScroll = Math.max(0, scrollHeight - clientHeight);
    if (maxScroll <= 1 || clientHeight <= 24) {
      if (visibleRef.current) {
        geomRef.current = { ...geomRef.current, visible: false, maxScroll: 0 };
        setVisible(false);
      }
      return;
    }

    const trackHeight = Math.max(MIN_THUMB_HEIGHT, clientHeight - TRACK_PADDING_PX * 2);
    const thumbHeight = Math.max(
      MIN_THUMB_HEIGHT,
      Math.min(trackHeight, Math.round((clientHeight / scrollHeight) * trackHeight)),
    );
    const maxThumbTravel = Math.max(0, trackHeight - thumbHeight);
    const ratio = maxScroll > 0 ? Math.min(1, Math.max(0, scrollTop / maxScroll)) : 0;
    const thumbTop = Math.round(ratio * maxThumbTravel);

    geomRef.current = {
      visible: true,
      thumbHeight,
      thumbTop,
      maxScroll,
      trackHeight,
    };
    if (!visibleRef.current) {
      setVisible(true);
    }

    const thumbEl = thumbRef.current;
    if (thumbEl) {
      thumbEl.style.height = `${thumbHeight}px`;
      thumbEl.style.transform = `translate3d(0, ${thumbTop}px, 0)`;
    }

    if (showBriefly) {
      setActive((prev) => (prev ? prev : true));
      scheduleHide();
    }
  }, [scheduleHide, scrollRef]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;

    recompute(false);

    let scrollRafId: number | null = null;
    const onScroll = () => {
      if (scrollRafId !== null) return;
      scrollRafId = window.requestAnimationFrame(() => {
        scrollRafId = null;
        recompute(true);
      });
    };
    el.addEventListener('scroll', onScroll, { passive: true });

    let rafId: number | null = null;
    const scheduleRecompute = () => {
      if (isFastScrolling()) return;
      if (rafId !== null) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        if (!isFastScrolling()) {
          recompute(false);
        }
      });
    };

    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver(scheduleRecompute);
      ro.observe(el);
      const firstChild = el.firstElementChild;
      if (firstChild) {
        ro.observe(firstChild);
      }
    }

    return () => {
      el.removeEventListener('scroll', onScroll);
      if (scrollRafId !== null) window.cancelAnimationFrame(scrollRafId);
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      ro?.disconnect();
    };
  }, [recompute, scrollRef]);

  useEffect(() => {
    recompute(false);
  }, [contentVersion, recompute]);

  useEffect(() => {
    if (visible && thumbRef.current) {
      thumbRef.current.style.height = `${geomRef.current.thumbHeight}px`;
      thumbRef.current.style.transform = `translate3d(0, ${geomRef.current.thumbTop}px, 0)`;
    }
  }, [visible]);

  useEffect(() => {
    return () => {
      if (hideTimerRef.current !== null) {
        window.clearTimeout(hideTimerRef.current);
      }
    };
  }, []);

  const handleThumbPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      e.preventDefault();
      e.stopPropagation();
      const el = scrollRef.current;
      if (!el) return;
      const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight);
      const g = geomRef.current;
      const maxThumbTravel = Math.max(1, g.trackHeight - g.thumbHeight);
      dragStateRef.current = {
        pointerId: e.pointerId,
        startY: e.clientY,
        startScrollTop: el.scrollTop,
        maxScroll,
        maxThumbTravel,
      };
      onUserScrollStart?.();
      setDragging(true);
      setActive(true);
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Synthetic events or unsupported pointer capture
      }
    },
    [onUserScrollStart, scrollRef],
  );

  const handleThumbPointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const drag = dragStateRef.current;
      const el = scrollRef.current;
      if (!drag || !el || drag.pointerId !== e.pointerId) return;
      const deltaY = e.clientY - drag.startY;
      const scrollDelta = (deltaY / drag.maxThumbTravel) * drag.maxScroll;
      el.scrollTop = Math.max(0, Math.min(drag.maxScroll, drag.startScrollTop + scrollDelta));
    },
    [scrollRef],
  );

  const handleThumbPointerUp = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (dragStateRef.current && dragStateRef.current.pointerId === e.pointerId) {
        dragStateRef.current = null;
        setDragging(false);
        try {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            e.currentTarget.releasePointerCapture(e.pointerId);
          }
        } catch {
          // Ignore release failures
        }
        window.setTimeout(() => scheduleHide(), 0);
      }
    },
    [scheduleHide],
  );

  const handleTrackMouseDown = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (e.target !== trackRef.current) return;
      const el = scrollRef.current;
      const track = trackRef.current;
      if (!el || !track) return;
      const rect = track.getBoundingClientRect();
      const clickY = e.clientY - rect.top;
      const g = geomRef.current;
      const maxThumbTravel = Math.max(1, g.trackHeight - g.thumbHeight);
      const targetThumbTop = Math.max(0, Math.min(maxThumbTravel, clickY - g.thumbHeight / 2));
      const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight);
      const nextScrollTop = (targetThumbTop / maxThumbTravel) * maxScroll;
      onUserScrollStart?.();
      el.scrollTo({ top: nextScrollTop, behavior: 'smooth' });
      setActive(true);
      scheduleHide();
    },
    [onUserScrollStart, scheduleHide, scrollRef],
  );

  if (!visible) {
    return null;
  }

  const shown = active || hovered || dragging;

  return (
    <div
      ref={trackRef}
      className={`tg-custom-scrollbar tg-custom-scrollbar-${variant} ${shown ? 'is-visible' : ''} ${
        hovered || dragging ? 'is-active' : ''
      } ${className}`}
      onMouseEnter={() => {
        setHovered(true);
        setActive(true);
        if (hideTimerRef.current !== null) {
          window.clearTimeout(hideTimerRef.current);
          hideTimerRef.current = null;
        }
      }}
      onMouseLeave={() => {
        setHovered(false);
        window.setTimeout(() => scheduleHide(), 0);
      }}
      onMouseDown={handleTrackMouseDown}
      aria-hidden="true"
    >
      <div
        ref={thumbRef}
        className="tg-custom-scrollbar-thumb"
        style={{
          height: `${geomRef.current.thumbHeight}px`,
          transform: `translate3d(0, ${geomRef.current.thumbTop}px, 0)`,
        }}
        onPointerDown={handleThumbPointerDown}
        onPointerMove={handleThumbPointerMove}
        onPointerUp={handleThumbPointerUp}
        onPointerCancel={handleThumbPointerUp}
      />
    </div>
  );
};

export const CustomScrollbar = React.memo(CustomScrollbarInner);
