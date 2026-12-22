import React, { useState } from 'react';
import { MessageRecord } from '../types/mirage';
import { IconPlay } from './Icons';
import { CachedImg } from './CachedImg';

export interface AlbumMediaItem {
  msg: MessageRecord;
  mediaUrl: string;
  thumbUrl?: string;
  isVideo: boolean;
  durationSecs?: number | null;
  width?: number | null;
  height?: number | null;
}

interface MediaAlbumGridProps {
  items: AlbumMediaItem[];
  hasCaption?: boolean;
  onOpenItem: (item: AlbumMediaItem) => void;
  onContextMenuItem?: (e: React.MouseEvent, msg: MessageRecord) => void;
}

interface BoxRect {
  x: number;
  y: number;
  width: number;
  height: number;
  top: boolean;
  bottom: boolean;
  left: boolean;
  right: boolean;
}

function formatDuration(secs?: number | null): string {
  if (!secs || secs < 0) return '0:00';
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s < 10 ? '0' : ''}${s}`;
}

/**
 * Port of tdesktop's `Ui::LayoutMediaGroup` (references/tdesktop/Telegram/SourceFiles/ui/grouped_layout.cpp).
 * Computes exact mosaic rectangles for 1..10 photos/videos without aspect distortion or layout shift.
 */
export function computeGroupedLayout(
  items: Array<Pick<AlbumMediaItem, 'width' | 'height'>>,
  maxWidth = 380,
  minWidth = 96,
  spacing = 2
): { rects: BoxRect[]; totalWidth: number; totalHeight: number } {
  const count = items.length;
  if (count === 0) {
    return { rects: [], totalWidth: maxWidth, totalHeight: maxWidth };
  }

  const ratios = items.map((it) => {
    const w = it.width && it.width > 0 ? it.width : 1200;
    const h = it.height && it.height > 0 ? it.height : 900;
    return Math.max(0.35, Math.min(3.5, w / h));
  });
  const proportions = ratios.map((r) => (r > 1.2 ? 'w' : r < 0.8 ? 'n' : 'q')).join('');
  const maxHeight = maxWidth;
  const averageRatio = ratios.reduce((acc, r) => acc + r, 1) / count;
  const maxSizeRatio = maxWidth / maxHeight;

  let rawRects: BoxRect[] = [];

  const complexLayout = () => {
    const cropped = ratios.map((r) =>
      averageRatio > 1.1 ? Math.max(1, Math.min(2.75, r)) : Math.max(0.6667, Math.min(1, r))
    );
    const complexMaxHeight = Math.round((maxWidth * 4) / 3);
    const multiHeight = (offset: number, len: number) => {
      let sum = 0;
      for (let i = 0; i < len; i++) sum += cropped[offset + i];
      return (maxWidth - (len - 1) * spacing) / Math.max(0.1, sum);
    };

    const attempts: { lineCounts: number[]; heights: number[] }[] = [];
    const pushAttempt = (lineCounts: number[]) => {
      const heights: number[] = [];
      let offset = 0;
      for (const c of lineCounts) {
        heights.push(multiHeight(offset, c));
        offset += c;
      }
      attempts.push({ lineCounts, heights });
    };

    for (let f = 1; f < count; f++) {
      const s = count - f;
      if (f <= 3 && s <= 3) pushAttempt([f, s]);
    }
    for (let f = 1; f < count - 1; f++) {
      for (let s = 1; s < count - f; s++) {
        const t = count - f - s;
        if (f <= 3 && s <= (averageRatio < 0.85 ? 4 : 3) && t <= 3) {
          pushAttempt([f, s, t]);
        }
      }
    }
    for (let f = 1; f < count - 1; f++) {
      for (let s = 1; s < count - f; s++) {
        for (let t = 1; t < count - f - s; t++) {
          const fo = count - f - s - t;
          if (f <= 3 && s <= 3 && t <= 3 && fo <= 3) {
            pushAttempt([f, s, t, fo]);
          }
        }
      }
    }

    if (attempts.length === 0) {
      const cols = Math.min(3, count);
      const rows = Math.ceil(count / cols);
      const lineCounts: number[] = [];
      for (let r = 0; r < rows; r++) {
        lineCounts.push(Math.min(cols, count - r * cols));
      }
      pushAttempt(lineCounts);
    }

    let best = attempts[0];
    let bestDiff = Infinity;
    for (const att of attempts) {
      const totalH =
        att.heights.reduce((acc, h) => acc + h, 0) + spacing * (att.lineCounts.length - 1);
      const minLineH = Math.min(...att.heights);
      const bad1 = minLineH < minWidth ? 1.5 : 1;
      let bad2 = 1;
      for (let line = 1; line < att.lineCounts.length; line++) {
        if (att.lineCounts[line - 1] > att.lineCounts[line]) {
          bad2 = 1.5;
          break;
        }
      }
      const diff = Math.abs(totalH - complexMaxHeight) * bad1 * bad2;
      if (diff < bestDiff) {
        bestDiff = diff;
        best = att;
      }
    }

    const rowCount = best.lineCounts.length;
    const out: BoxRect[] = [];
    let idx = 0;
    let y = 0;
    for (let row = 0; row < rowCount; row++) {
      const colCount = best.lineCounts[row];
      const lineH = best.heights[row];
      const h = Math.round(lineH);
      let x = 0;
      for (let col = 0; col < colCount; col++) {
        const w = col === colCount - 1 ? maxWidth - x : Math.round(cropped[idx] * lineH);
        out.push({
          x,
          y,
          width: w,
          height: h,
          top: row === 0,
          bottom: row === rowCount - 1,
          left: col === 0,
          right: col === colCount - 1,
        });
        x += w + spacing;
        idx++;
      }
      y += h + spacing;
    }
    return out;
  };

  if (count === 1) {
    const w = maxWidth;
    const h = Math.max(120, Math.min(Math.round(w / ratios[0]), Math.round(maxWidth * 1.25)));
    rawRects = [{ x: 0, y: 0, width: w, height: h, top: true, bottom: true, left: true, right: true }];
  } else if (count >= 5 || ratios.some((r) => r > 2)) {
    rawRects = complexLayout();
  } else if (count === 2) {
    if (proportions === 'ww' && averageRatio > 1.4 * maxSizeRatio && ratios[1] - ratios[0] < 0.2) {
      const w = maxWidth;
      const h = Math.round(Math.min(w / ratios[0], w / ratios[1], (maxHeight - spacing) / 2));
      rawRects = [
        { x: 0, y: 0, width: w, height: h, top: true, bottom: false, left: true, right: true },
        { x: 0, y: h + spacing, width: w, height: h, top: false, bottom: true, left: true, right: true },
      ];
    } else if (proportions === 'ww' || proportions === 'qq') {
      const w = Math.floor((maxWidth - spacing) / 2);
      const h = Math.round(Math.min(w / ratios[0], w / ratios[1], maxHeight));
      rawRects = [
        { x: 0, y: 0, width: w, height: h, top: true, bottom: true, left: true, right: false },
        { x: w + spacing, y: 0, width: maxWidth - w - spacing, height: h, top: true, bottom: true, left: false, right: true },
      ];
    } else {
      const minimalWidth = Math.round(minWidth * 1.5);
      const secondW = Math.min(
        Math.round(Math.max(0.4 * (maxWidth - spacing), (maxWidth - spacing) / ratios[0] / (1 / ratios[0] + 1 / ratios[1]))),
        maxWidth - spacing - minimalWidth
      );
      const firstW = maxWidth - secondW - spacing;
      const h = Math.min(maxHeight, Math.round(Math.min(firstW / ratios[0], secondW / ratios[1])));
      rawRects = [
        { x: 0, y: 0, width: firstW, height: h, top: true, bottom: true, left: true, right: false },
        { x: firstW + spacing, y: 0, width: secondW, height: h, top: true, bottom: true, left: false, right: true },
      ];
    }
  } else if (count === 3) {
    if (proportions[0] === 'n') {
      const firstH = maxHeight;
      const thirdH = Math.round(Math.min((maxHeight - spacing) / 2, (ratios[1] * (maxWidth - spacing)) / (ratios[2] + ratios[1])));
      const secondH = firstH - thirdH - spacing;
      const rightW = Math.max(
        minWidth,
        Math.round(Math.min((maxWidth - spacing) / 2, thirdH * ratios[2], secondH * ratios[1]))
      );
      const leftW = Math.min(Math.round(firstH * ratios[0]), maxWidth - spacing - rightW);
      rawRects = [
        { x: 0, y: 0, width: leftW, height: firstH, top: true, bottom: true, left: true, right: false },
        { x: leftW + spacing, y: 0, width: rightW, height: secondH, top: true, bottom: false, left: false, right: true },
        { x: leftW + spacing, y: secondH + spacing, width: rightW, height: thirdH, top: false, bottom: true, left: false, right: true },
      ];
    } else {
      const firstW = maxWidth;
      const firstH = Math.round(Math.min(firstW / ratios[0], (maxHeight - spacing) * 0.66));
      const secondW = Math.floor((maxWidth - spacing) / 2);
      const secondH = Math.min(
        maxHeight - firstH - spacing,
        Math.round(Math.min(secondW / ratios[1], secondW / ratios[2]))
      );
      const thirdW = firstW - secondW - spacing;
      rawRects = [
        { x: 0, y: 0, width: firstW, height: firstH, top: true, bottom: false, left: true, right: true },
        { x: 0, y: firstH + spacing, width: secondW, height: secondH, top: false, bottom: true, left: true, right: false },
        { x: secondW + spacing, y: firstH + spacing, width: thirdW, height: secondH, top: false, bottom: true, left: false, right: true },
      ];
    }
  } else {
    // count === 4
    if (proportions[0] === 'w') {
      const w = maxWidth;
      const h0 = Math.round(Math.min(w / ratios[0], (maxHeight - spacing) * 0.66));
      const h = Math.round((maxWidth - 2 * spacing) / (ratios[1] + ratios[2] + ratios[3]));
      const w0 = Math.max(minWidth, Math.round(Math.min((maxWidth - 2 * spacing) * 0.4, h * ratios[1])));
      const w2 = Math.round(Math.max(Math.max(minWidth, (maxWidth - 2 * spacing) * 0.33), h * ratios[3]));
      const w1 = w - w0 - w2 - 2 * spacing;
      const h1 = Math.min(maxHeight - h0 - spacing, h);
      rawRects = [
        { x: 0, y: 0, width: w, height: h0, top: true, bottom: false, left: true, right: true },
        { x: 0, y: h0 + spacing, width: w0, height: h1, top: false, bottom: true, left: true, right: false },
        { x: w0 + spacing, y: h0 + spacing, width: w1, height: h1, top: false, bottom: true, left: false, right: false },
        { x: w0 + spacing + w1 + spacing, y: h0 + spacing, width: w2, height: h1, top: false, bottom: true, left: false, right: true },
      ];
    } else {
      const h = maxHeight;
      const w0 = Math.round(Math.min(h * ratios[0], (maxWidth - spacing) * 0.6));
      const wCol = Math.round((maxHeight - 2 * spacing) / (1 / ratios[1] + 1 / ratios[2] + 1 / ratios[3]));
      const h0 = Math.round(wCol / ratios[1]);
      const h1 = Math.round(wCol / ratios[2]);
      const h2 = h - h0 - h1 - 2 * spacing;
      const w1 = Math.max(minWidth, Math.min(maxWidth - w0 - spacing, wCol));
      rawRects = [
        { x: 0, y: 0, width: w0, height: h, top: true, bottom: true, left: true, right: false },
        { x: w0 + spacing, y: 0, width: w1, height: h0, top: true, bottom: false, left: false, right: true },
        { x: w0 + spacing, y: h0 + spacing, width: w1, height: h1, top: false, bottom: false, left: false, right: true },
        { x: w0 + spacing, y: h0 + h1 + 2 * spacing, width: w1, height: h2, top: false, bottom: true, left: false, right: true },
      ];
    }
  }

  const totalWidth = Math.max(...rawRects.map((r) => r.x + r.width), 1);
  const totalHeight = Math.max(...rawRects.map((r) => r.y + r.height), 1);
  return { rects: rawRects, totalWidth, totalHeight };
}

const MediaAlbumGridInner: React.FC<MediaAlbumGridProps> = ({
  items,
  hasCaption = false,
  onOpenItem,
  onContextMenuItem,
}) => {
  const { rects, totalWidth, totalHeight } = React.useMemo(
    () => computeGroupedLayout(items, 430, 96, 2),
    [items]
  );

  const outerR = 12;
  const bottomOuterR = hasCaption ? 4 : outerR;

  return (
    <div
      className="ios-album-grid"
      style={{
        width: hasCaption ? '100%' : Math.min(430, totalWidth),
        minWidth: hasCaption ? Math.min(320, totalWidth) : undefined,
        maxWidth: '100%',
        aspectRatio: `${totalWidth} / ${totalHeight}`,
      }}
    >
      {items.map((item, idx) => {
        const r = rects[idx];
        if (!r) return null;
        const borderRadius = [
          r.top && r.left ? `${outerR}px` : '2px',
          r.top && r.right ? `${outerR}px` : '2px',
          r.bottom && r.right ? `${bottomOuterR}px` : '2px',
          r.bottom && r.left ? `${bottomOuterR}px` : '2px',
        ].join(' ');

        const imgSrc = item.isVideo ? item.thumbUrl || item.mediaUrl : item.mediaUrl;
        const fallbackSrc = item.thumbUrl;

        return (
          <AlbumCell
            key={item.msg.message_id}
            item={item}
            rect={r}
            totalWidth={totalWidth}
            totalHeight={totalHeight}
            borderRadius={borderRadius}
            imgSrc={imgSrc}
            fallbackSrc={fallbackSrc}
            onOpenItem={onOpenItem}
            onContextMenuItem={onContextMenuItem}
          />
        );
      })}
    </div>
  );
};

const AlbumCell = React.memo<{
  item: AlbumMediaItem;
  rect: BoxRect;
  totalWidth: number;
  totalHeight: number;
  borderRadius: string;
  imgSrc?: string;
  fallbackSrc?: string;
  onOpenItem: (item: AlbumMediaItem) => void;
  onContextMenuItem?: (e: React.MouseEvent, msg: MessageRecord) => void;
}>(({
  item,
  rect: r,
  totalWidth,
  totalHeight,
  borderRadius,
  imgSrc,
  fallbackSrc,
  onOpenItem,
  onContextMenuItem,
}) => {
  const [useFallback, setUseFallback] = useState(false);
  const activeSrc = useFallback && fallbackSrc && fallbackSrc !== imgSrc ? fallbackSrc : imgSrc;

  return (
    <div
      className="ios-album-item"
      style={{
        left: `${(r.x / totalWidth) * 100}%`,
        top: `${(r.y / totalHeight) * 100}%`,
        width: `${(r.width / totalWidth) * 100}%`,
        height: `${(r.height / totalHeight) * 100}%`,
        borderRadius,
      }}
      onClick={(e) => {
        e.stopPropagation();
        onOpenItem(item);
      }}
      onContextMenu={(e) => {
        if (onContextMenuItem) {
          e.preventDefault();
          e.stopPropagation();
          onContextMenuItem(e, item.msg);
        }
      }}
    >
      {fallbackSrc && !useFallback && fallbackSrc !== activeSrc && (
        <CachedImg
          src={fallbackSrc}
          alt=""
          className="ios-album-thumb-underlay"
          decoding="async"
        />
      )}
      <CachedImg
        src={activeSrc}
        alt={item.msg.media_file_name || 'Медиа'}
        decoding="async"
        onResolveError={() => {
          if (!useFallback && fallbackSrc && fallbackSrc !== imgSrc) {
            setUseFallback(true);
          }
        }}
      />
      {item.isVideo && (
        <>
          <span className="ios-album-play">
            <IconPlay size={16} />
          </span>
          {item.durationSecs != null && item.durationSecs > 0 && (
            <span className="ios-album-duration">{formatDuration(item.durationSecs)}</span>
          )}
        </>
      )}
    </div>
  );
});

export const MediaAlbumGrid = React.memo(MediaAlbumGridInner);
