import React, { useEffect, useState } from 'react';
import { MirageApiClient } from '../api/mirageClient';
import { StarGiftRecord } from '../types/mirage';
import { GiftBackdropPattern } from './GiftBackdropPattern';
import { resolveGiftMediaUrls } from './GiftCardTile';
import { StickerPlayer } from './StickerPlayer';
import { IconClose } from './Icons';
import { useI18n } from '../utils/i18n';

export interface GiftDetailModalProps {
  gift: StarGiftRecord | null;
  apiClient: MirageApiClient | null;
  isOwnProfile?: boolean;
  onToggleSaved?: (gift: StarGiftRecord, hide: boolean) => Promise<void> | void;
  onOpenPeerProfile?: (userId: number, title?: string | null) => void;
  onClose: () => void;
}

export function giftStickerFormat(mime?: string | null): 'tgs' | 'webm' | 'webp' {
  if (!mime) return 'tgs';
  const m = mime.toLowerCase();
  if (m.includes('tgsticker') || m.includes('tgs')) return 'tgs';
  if (m.includes('webm')) return 'webm';
  return 'webp';
}

function formatPermillePercent(permille?: number | null): string | null {
  if (permille === null || permille === undefined || permille <= 0) return null;
  const pct = permille / 10;
  return `${Number.isInteger(pct) ? pct.toString() : pct.toFixed(1)}%`;
}

export const GiftDetailModal: React.FC<GiftDetailModalProps> = ({
  gift,
  apiClient,
  isOwnProfile = false,
  onToggleSaved,
  onOpenPeerProfile,
  onClose,
}) => {
  const { t, lang } = useI18n();
  const [togglingSaved, setTogglingSaved] = useState(false);

  useEffect(() => {
    setTogglingSaved(false);
  }, [gift?.id]);

  useEffect(() => {
    if (!gift) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [gift, onClose]);

  if (!gift) return null;

  const media = resolveGiftMediaUrls(gift, apiClient);
  const center = media.center;
  const edge = media.edge;

  const modelRarity = formatPermillePercent(gift.model_rarity_permille);
  const patternRarity = formatPermillePercent(gift.pattern_rarity_permille);
  const backdropRarity = formatPermillePercent(gift.backdrop_rarity_permille);

  const localeTag = lang === 'en' ? 'en-US' : lang === 'uk' ? 'uk-UA' : lang === 'de' ? 'de-DE' : 'ru-RU';
  const dateText = gift.received_at
    ? new Date(gift.received_at * 1000).toLocaleDateString(localeTag, {
        day: 'numeric',
        month: 'long',
        year: 'numeric',
      }) +
      ' · ' +
      new Date(gift.received_at * 1000).toLocaleTimeString(localeTag, {
        hour: '2-digit',
        minute: '2-digit',
      })
    : null;

  const cleanTitle =
    gift.title && !gift.title.startsWith('Подарок #') ? gift.title : 'Подарок';

  return (
    <div
      className="ios-modal-backdrop"
      style={{ zIndex: 280 }}
      onClick={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="ios-gift-modal-card"
        role="dialog"
        aria-modal="true"
        aria-label={cleanTitle}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="ios-gift-modal-hero"
          style={{
            background: `radial-gradient(circle at 50% 44%, ${center} 0%, ${edge} 88%)`,
          }}
        >
          {gift.is_unique && (
            <GiftBackdropPattern
              patternUrl={media.patternSrc}
              patternThumbUrl={media.patternThumbSrc}
              patternColor={media.patternColor}
              variant="hero"
            />
          )}

          <button
            type="button"
            className="ios-gift-close-btn"
            onClick={onClose}
            aria-label="Закрыть"
          >
            <IconClose size={15} />
          </button>

          <div
            style={{ marginTop: 4, marginBottom: 4, position: 'relative', zIndex: 2 }}
            title="Нажмите, чтобы проиграть анимацию ещё раз"
          >
            <StickerPlayer
              key={gift.id}
              src={media.stickerSrc}
              fallbackSrc={media.stickerThumbSrc}
              format="auto"
              emoji={gift.emoji || '🎁'}
              size={116}
              playMode="loop"
            />
          </div>

          <div
            style={{
              fontSize: 18,
              fontWeight: 700,
              color: '#ffffff',
              lineHeight: 1.2,
              position: 'relative',
              zIndex: 2,
            }}
          >
            {cleanTitle}
          </div>
          <div
            style={{
              fontSize: 12.5,
              color: media.textColor || 'rgba(255,255,255,0.82)',
              position: 'relative',
              zIndex: 2,
            }}
          >
            {gift.is_unique && gift.unique_number
              ? `Коллекционный подарок #${gift.unique_number.toLocaleString('ru-RU')}`
              : gift.from_name
                ? `От ${gift.from_name}`
                : 'Подарок Telegram'}
          </div>
          {gift.slug && (
            <span
              style={{
                fontSize: 11,
                padding: '2px 8px',
                borderRadius: 999,
                background: 'rgba(0,0,0,0.28)',
                color: media.textColor || 'rgba(255,255,255,0.88)',
                marginTop: 2,
                position: 'relative',
                zIndex: 2,
              }}
            >
              t.me/nft/{gift.slug}
            </span>
          )}
        </div>

        <div style={{ padding: 14, display: 'flex', flexDirection: 'column', gap: 12 }}>
          {isOwnProfile && onToggleSaved && (gift.saved_id || gift.msg_id) && (
            <div className="td-gift-visibility-block">
              <div className="td-gift-visibility-copy">
                <div className="td-gift-visibility-title">{t('gift_to_you')}</div>
                <div className="td-gift-visibility-sub">
                  {gift.saved_to_profile ? t('gift_visible_hint') : t('gift_hidden_hint')}
                </div>
              </div>
              <button
                type="button"
                className={`td-gift-visibility-btn ${!gift.saved_to_profile ? 'is-accent' : ''}`}
                disabled={togglingSaved}
                onClick={async () => {
                  if (togglingSaved) return;
                  setTogglingSaved(true);
                  try {
                    await onToggleSaved(gift, gift.saved_to_profile);
                  } finally {
                    setTogglingSaved(false);
                  }
                }}
              >
                {gift.saved_to_profile ? `${t('gift_hide_action')} ›` : t('gift_add_to_profile')}
              </button>
            </div>
          )}

          {gift.message && (
            <div className="td-gift-message-box">
              «{gift.message}»
            </div>
          )}

          <div className="ios-group-card">
            {gift.from_name && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_sender')}</div>
                </div>
                {gift.from_peer_id && onOpenPeerProfile ? (
                  <button
                    type="button"
                    className="ios-cell-value"
                    style={{
                      color: 'var(--tg-accent)',
                      fontWeight: 600,
                      background: 'none',
                      border: 'none',
                      padding: 0,
                      cursor: 'pointer',
                      textDecoration: 'underline',
                      textUnderlineOffset: 3,
                    }}
                    title={`Открыть профиль ${gift.from_name}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onClose();
                      onOpenPeerProfile(gift.from_peer_id!, gift.from_name);
                    }}
                  >
                    {gift.from_name}
                  </button>
                ) : (
                  <div
                    className="ios-cell-value"
                    style={{ color: 'var(--tg-accent)', fontWeight: 600 }}
                    title="Пользователь скрыл ссылку на свой профиль"
                  >
                    {gift.from_name}
                  </div>
                )}
              </div>
            )}

            {gift.owner_name && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_owner')}</div>
                </div>
                <div className="ios-cell-value">{gift.owner_name}</div>
              </div>
            )}

            {dateText && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_date')}</div>
                </div>
                <div className="ios-cell-value">{dateText}</div>
              </div>
            )}

            {!gift.saved_to_profile && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_visibility')}</div>
                </div>
                <div className="ios-cell-value" style={{ color: 'var(--text-secondary)' }}>
                  {t('gift_hidden_label')}
                </div>
              </div>
            )}

            {gift.model_name && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_model')}</div>
                </div>
                <div className="ios-cell-value" style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span>{gift.model_name}</span>
                  {modelRarity && <span className="ios-gift-rarity-pill">{modelRarity}</span>}
                </div>
              </div>
            )}

            {gift.pattern_name && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_pattern')}</div>
                </div>
                <div className="ios-cell-value" style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span>{gift.pattern_name}</span>
                  {patternRarity && <span className="ios-gift-rarity-pill">{patternRarity}</span>}
                </div>
              </div>
            )}

            {gift.backdrop_name && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_backdrop')}</div>
                </div>
                <div className="ios-cell-value" style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span
                    style={{
                      width: 10,
                      height: 10,
                      borderRadius: '50%',
                      background: center,
                      border: '1px solid rgba(255,255,255,0.25)',
                    }}
                  />
                  <span>{gift.backdrop_name}</span>
                  {backdropRarity && <span className="ios-gift-rarity-pill">{backdropRarity}</span>}
                </div>
              </div>
            )}

            {gift.availability_total && gift.availability_total > 0 && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">{t('gift_issued')}</div>
                </div>
                <div className="ios-cell-value">
                  {gift.availability_issued != null
                    ? `${gift.availability_issued.toLocaleString(localeTag)} / ${gift.availability_total.toLocaleString(localeTag)}`
                    : `${gift.availability_total.toLocaleString(localeTag)}`}
                </div>
              </div>
            )}

            {(gift.resell_stars || gift.stars_cost > 0) && (
              <div className="ios-cell">
                <div className="ios-cell-body">
                  <div className="ios-cell-sub">
                    {gift.resell_stars ? t('gift_resale') : t('gift_value')}
                  </div>
                </div>
                <div className="ios-cell-value" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                  <span className="td-gift-star-glyph">★</span>
                  <span style={{ fontWeight: 700 }}>
                    {(gift.resell_stars || gift.stars_cost).toLocaleString(localeTag)} Stars
                  </span>
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            className="ios-gift-ok-btn"
            onClick={onClose}
          >
            {t('ok')}
          </button>
        </div>
      </div>
    </div>
  );
};
