import React, { useEffect, useMemo, useRef, useState } from 'react';
import { MirageApiClient } from '../api/mirageClient';
import { StarGiftRecord } from '../types/mirage';
import { GiftBackdropPattern } from './GiftBackdropPattern';
import { StickerPlayer } from './StickerPlayer';
import { CachedImg } from './CachedImg';
import { IconEyeOff } from './Icons';

export interface ResolvedGiftMediaUrls {
  center: string;
  edge: string;
  patternColor: string | null;
  textColor: string | null;
  stickerSrc: string | null;
  stickerThumbSrc: string | null;
  patternSrc: string | null;
  patternThumbSrc: string | null;
  fromAvatarSrc: string | null;
}

export function resolveGiftMediaUrls(
  gift: StarGiftRecord,
  apiClient?: MirageApiClient | null
): ResolvedGiftMediaUrls {
  const center = gift.backdrop_center_color || gift.backdrop_color || '#222b36';
  const edge = gift.backdrop_edge_color || '#131a22';
  const patternColor = gift.backdrop_pattern_color || null;
  const textColor = gift.backdrop_text_color || null;

  const stickerDocRef =
    gift.sticker_doc_id_str ||
    (gift.sticker_doc_id !== null && gift.sticker_doc_id !== undefined
      ? String(gift.sticker_doc_id)
      : null);
  const stickerSrc = apiClient
    ? gift.sticker_url
      ? apiClient.resolveResourceUrl(gift.sticker_url)
      : stickerDocRef
        ? apiClient.getDocumentUrl(stickerDocRef)
        : null
    : null;
  const stickerThumbSrc =
    apiClient && stickerDocRef ? apiClient.getDocumentThumbUrl(stickerDocRef) : null;

  const patternDocRef =
    gift.pattern_doc_id_str ||
    (gift.pattern_doc_id !== null && gift.pattern_doc_id !== undefined
      ? String(gift.pattern_doc_id)
      : null);
  const patternSrc = apiClient
    ? gift.pattern_url
      ? apiClient.resolveResourceUrl(gift.pattern_url)
      : patternDocRef
        ? apiClient.getDocumentUrl(patternDocRef)
        : null
    : null;
  const patternThumbSrc =
    apiClient && patternDocRef ? apiClient.getDocumentThumbUrl(patternDocRef) : null;

  const fromAvatarSrc = apiClient
    ? gift.from_avatar_url
      ? apiClient.resolveResourceUrl(gift.from_avatar_url)
      : gift.from_peer_id
        ? apiClient.getChatAvatarUrl(gift.from_peer_id)
        : null
    : null;

  return {
    center,
    edge,
    patternColor,
    textColor,
    stickerSrc,
    stickerThumbSrc,
    patternSrc,
    patternThumbSrc,
    fromAvatarSrc,
  };
}

export interface GiftCardTileProps {
  gift: StarGiftRecord;
  apiClient?: MirageApiClient | null;
  stickerSize?: number;
  lazy?: boolean;
  onClick?: () => void;
  onSelect?: (gift: StarGiftRecord) => void;
}

const GiftCardTileInner: React.FC<GiftCardTileProps> = ({
  gift,
  apiClient = null,
  stickerSize = 78,
  lazy = true,
  onClick,
  onSelect,
}) => {
  const [avatarFailed, setAvatarFailed] = useState(false);
  const [cardHovered, setCardHovered] = useState(false);
  const hoverTimerRef = useRef<number | null>(null);
  const media = useMemo(() => resolveGiftMediaUrls(gift, apiClient), [gift, apiClient]);

  useEffect(() => {
    return () => {
      if (hoverTimerRef.current !== null) {
        window.clearTimeout(hoverTimerRef.current);
        hoverTimerRef.current = null;
      }
    };
  }, []);

  const ribbonText =
    gift.is_unique && gift.unique_number
      ? `#${gift.unique_number.toLocaleString('ru-RU')}`
      : !gift.is_unique && gift.availability_total
        ? `1 из ${gift.availability_total >= 1000 ? `${Math.round(gift.availability_total / 1000)}K` : gift.availability_total}`
        : null;

  const ribbonStyle: React.CSSProperties | undefined = gift.is_unique
    ? {
        background: `linear-gradient(135deg, ${media.patternColor || 'rgba(255,255,255,0.24)'}, ${media.edge})`,
        color: '#ffffff',
      }
    : undefined;

  const senderInitial = gift.from_name?.trim().charAt(0).toUpperCase() || null;
  const hasCustomTitle =
    Boolean(gift.title) &&
    gift.title !== 'Подарок' &&
    !gift.title.startsWith('Подарок #');

  return (
    <button
      type="button"
      className={`ios-gift-card ${gift.is_unique ? 'is-unique' : 'is-regular'} ${!gift.saved_to_profile ? 'is-hidden-gift' : ''}`}
      style={{
        background:
          media.center && media.edge && (gift.is_unique || gift.backdrop_center_color != null)
            ? `radial-gradient(circle at 50% 45%, ${media.center} 0%, ${media.edge} 90%)`
            : undefined,
      }}
      onClick={() => {
        if (onSelect) onSelect(gift);
        else onClick?.();
      }}
      onMouseEnter={() => {
        if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
        hoverTimerRef.current = window.setTimeout(() => {
          hoverTimerRef.current = null;
          setCardHovered(true);
        }, 180);
      }}
      onMouseLeave={() => {
        if (hoverTimerRef.current !== null) {
          window.clearTimeout(hoverTimerRef.current);
          hoverTimerRef.current = null;
        }
        setCardHovered(false);
      }}
      title={
        (gift.is_unique && gift.unique_number
          ? `${gift.title} #${gift.unique_number}`
          : gift.stars_cost > 0
            ? `${gift.title} · ${gift.stars_cost} ★`
            : gift.title) + (!gift.saved_to_profile ? ' · Скрыт из профиля' : '')
      }
    >
      {gift.is_unique && (
        <GiftBackdropPattern
          patternUrl={media.patternSrc}
          patternThumbUrl={media.patternThumbSrc}
          patternColor={media.patternColor}
          variant="card"
        />
      )}

      {!gift.saved_to_profile && (
        <span
          className="ios-gift-hidden-center-badge"
          title="Скрыт из профиля"
          aria-label="Скрыт из профиля"
        >
          <IconEyeOff size={18} />
        </span>
      )}

      {(media.fromAvatarSrc || (gift.from_peer_id && senderInitial)) && (
        <span
          className="ios-gift-sender-avatar"
          title={gift.from_name ? `От: ${gift.from_name}` : undefined}
        >
          {media.fromAvatarSrc && !avatarFailed ? (
            <CachedImg
              src={media.fromAvatarSrc}
              alt=""
              negativeOn404
              onResolveError={() => setAvatarFailed(true)}
            />
          ) : (
            <span>{senderInitial}</span>
          )}
        </span>
      )}

      {ribbonText && (
        <span className="ios-gift-ribbon" style={ribbonStyle}>
          {ribbonText}
        </span>
      )}

      <div className="ios-gift-sticker-layer">
        <StickerPlayer
          src={media.stickerSrc}
          fallbackSrc={media.stickerThumbSrc}
          format="auto"
          emoji={gift.emoji || '🎁'}
          size={stickerSize}
          lazy={lazy}
          playMode="loop"
          hoverPlay
          externalHovered={cardHovered}
        />
      </div>

      {gift.is_unique && hasCustomTitle ? (
        <span className="ios-gift-stars-badge">{gift.title}</span>
      ) : gift.stars_cost > 0 ? (
        <span className="td-gift-star-pill">
          <span className="td-gift-star-glyph">★</span>
          <span>{gift.stars_cost.toLocaleString('ru-RU')}</span>
        </span>
      ) : (
        <span className="ios-gift-stars-badge">{hasCustomTitle ? gift.title : 'Подарок'}</span>
      )}
    </button>
  );
};

export const GiftCardTile = React.memo(GiftCardTileInner);
