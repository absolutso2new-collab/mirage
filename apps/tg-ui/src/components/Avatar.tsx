import React, { useEffect, useState } from 'react';
import { IconBookmark } from './Icons';
import { useCachedMediaUrl } from './CachedImg';

const AVATAR_COLORS: readonly string[] = [
  '#e17076',
  '#faa774',
  '#a695e7',
  '#7bc862',
  '#6ec9cb',
  '#65aadd',
  '#ee7aae',
];

export function getGradientPair(seed: number): [string, string] {
  const idx = Math.abs(seed) % AVATAR_COLORS.length;
  const c = AVATAR_COLORS[idx];
  return [c, c];
}

export function getInitials(title: string): string {
  const cleaned = title.replace(/[^\p{L}\p{N}\s]/gu, '').trim() || title.trim();
  if (!cleaned) return 'M';
  const words = cleaned.split(/\s+/).filter(Boolean);
  if (words.length >= 2) {
    return ((Array.from(words[0])[0] || '') + (Array.from(words[1])[0] || '')).toUpperCase();
  }
  return Array.from(cleaned).slice(0, 2).join('').toUpperCase();
}

export interface AvatarProps {
  src?: string | null;
  placeholderThumb?: string | null;
  idSeed: number;
  title: string;
  size?: number;
  isSaved?: boolean;
  isOnline?: boolean;
  isGroupOrChannel?: boolean;
  refreshKey?: number | string;
  className?: string;
}

const AvatarInner: React.FC<AvatarProps> = ({
  src,
  placeholderThumb,
  idSeed,
  title,
  size = 46,
  isSaved = false,
  isOnline = false,
  refreshKey = 0,
  className = '',
}) => {
  const retryNum = typeof refreshKey === 'number' ? refreshKey : 0;
  const { resolvedUrl } = useCachedMediaUrl(isSaved ? null : src, {
    negativeOn404: true,
    retryTick: retryNum,
  });
  const [imgError, setImgError] = useState(false);

  useEffect(() => {
    setImgError(false);
  }, [resolvedUrl, src]);

  const showResolvedImg = Boolean(!isSaved && resolvedUrl && !imgError);
  const [c1] = getGradientPair(idSeed);
  const initials = getInitials(title);
  const fontSize = Math.max(11, Math.round(size * 0.36));
  const dotSize = size >= 64 ? 14 : size >= 42 ? 12 : 10;

  return (
    <div
      className={`ios-avatar-wrap ${className}`}
      style={{ width: size, height: size }}
    >
      <div
        className="ios-avatar-shell"
        style={{
          width: size,
          height: size,
          background: isSaved ? '#40a7e3' : c1,
          fontSize,
        }}
      >
        {isSaved ? (
          <IconBookmark size={Math.round(size * 0.45)} strokeWidth={2} />
        ) : (
          !showResolvedImg && !placeholderThumb && <span className="ios-avatar-initials">{initials}</span>
        )}

        {!isSaved && !showResolvedImg && placeholderThumb && (
          <img
            src={placeholderThumb}
            alt=""
            decoding="async"
            className="ios-avatar-img ios-avatar-thumb-blur"
          />
        )}

        {showResolvedImg && resolvedUrl && (
          <img
            src={resolvedUrl}
            alt=""
            decoding="async"
            className="ios-avatar-img is-ready"
            onError={() => setImgError(true)}
          />
        )}
      </div>

      {isOnline && !isSaved && (
        <span
          className="ios-avatar-online-dot"
          style={{ width: dotSize, height: dotSize }}
          title="В сети"
        />
      )}
    </div>
  );
};

export const Avatar = React.memo(AvatarInner);
