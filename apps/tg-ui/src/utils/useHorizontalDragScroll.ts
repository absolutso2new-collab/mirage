import { useEffect, type RefObject } from 'react';

/**
 * Enables smooth horizontal scrolling on strip containers via:
 * 1) Mouse wheel vertical delta -> horizontal scrollLeft (non-passive preventDefault)
 * 2) Left mouse button (LMB) click-and-drag panning with 5px threshold (preserves normal clicks)
 */
export function useHorizontalDragScroll(
  ref: RefObject<HTMLElement | null>,
  enabled = true
): void {
  useEffect(() => {
    if (!enabled) return;
    const el = ref.current;
    if (!el) return;

    let dragging = false;
    let moved = false;
    let pointerId: number | null = null;
    let startX = 0;
    let startScrollLeft = 0;
    let suppressClickUntil = 0;

    const onWheel = (e: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth + 1) return;
      const delta = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
      if (delta === 0) return;
      e.preventDefault();
      e.stopPropagation();
      el.scrollLeft += delta;
    };

    const onPointerDown = (e: PointerEvent) => {
      if (e.button !== 0 || e.pointerType === 'touch') return;
      if (el.scrollWidth <= el.clientWidth + 1) return;
      dragging = true;
      moved = false;
      pointerId = e.pointerId;
      startX = e.clientX;
      startScrollLeft = el.scrollLeft;
      window.addEventListener('pointermove', onPointerMove, { passive: false });
      window.addEventListener('pointerup', endDrag);
      window.addEventListener('pointercancel', endDrag);
    };

    const detachWindowListeners = () => {
      window.removeEventListener('pointermove', onPointerMove);
      window.removeEventListener('pointerup', endDrag);
      window.removeEventListener('pointercancel', endDrag);
    };

    const onPointerMove = (e: PointerEvent) => {
      if (!dragging || (pointerId !== null && e.pointerId !== pointerId)) return;
      const dx = e.clientX - startX;
      if (!moved && Math.abs(dx) >= 5) {
        moved = true;
        el.classList.add('is-drag-scrolling');
        try {
          el.setPointerCapture(e.pointerId);
        } catch {
          // ignore
        }
      }
      if (moved) {
        e.preventDefault();
        el.scrollLeft = startScrollLeft - dx;
      }
    };

    const endDrag = (e: PointerEvent) => {
      if (!dragging) return;
      if (pointerId !== null && e.pointerId !== pointerId) return;
      if (moved) {
        suppressClickUntil = performance.now() + 180;
      }
      dragging = false;
      moved = false;
      pointerId = null;
      el.classList.remove('is-drag-scrolling');
      detachWindowListeners();
      try {
        if (el.hasPointerCapture(e.pointerId)) {
          el.releasePointerCapture(e.pointerId);
        }
      } catch {
        // ignore
      }
    };

    const onClickCapture = (e: MouseEvent) => {
      if (performance.now() < suppressClickUntil) {
        e.preventDefault();
        e.stopPropagation();
      }
    };

    el.addEventListener('wheel', onWheel, { passive: false });
    el.addEventListener('pointerdown', onPointerDown);
    el.addEventListener('click', onClickCapture, true);

    return () => {
      el.classList.remove('is-drag-scrolling');
      el.removeEventListener('wheel', onWheel);
      el.removeEventListener('pointerdown', onPointerDown);
      detachWindowListeners();
      el.removeEventListener('click', onClickCapture, true);
    };
  }, [ref, enabled]);
}
