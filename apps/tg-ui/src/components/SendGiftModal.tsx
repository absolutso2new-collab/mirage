import React, { useEffect, useMemo, useState } from 'react';
import { createPortal } from 'react-dom';
import { MirageApiClient } from '../api/mirageClient';
import { GiftCatalogItem } from '../types/mirage';
import { Avatar } from './Avatar';
import { GlassSwitch } from './LiquidPrimitives';
import { StickerPlayer } from './StickerPlayer';
import { useToast } from './LiquidToast';
import { getCurrentUiLocale } from '../utils/i18n';
import { IconCheck, IconClose, IconCrown, IconGift, IconSparkles } from './Icons';

interface SendGiftModalProps {
  isOpen: boolean;
  onClose: () => void;
  apiClient: MirageApiClient | null;
  peerId: number;
  peerTitle: string;
  peerAvatarUrl?: string | null;
  peerStrippedThumb?: string | null;
}

type GiftCatalogTab = 'all' | 'owned' | 'collectible';

const PREMIUM_TIERS: ReadonlyArray<{ months: number; label: string; starsEst: number }> = [
  { months: 3, label: '3 месяца', starsEst: 1000 },
  { months: 6, label: '6 месяцев', starsEst: 1500 },
  { months: 12, label: '12 месяцев', starsEst: 2500 },
];

export const SendGiftModal: React.FC<SendGiftModalProps> = ({
  isOpen,
  onClose,
  apiClient,
  peerId,
  peerTitle,
  peerAvatarUrl = null,
  peerStrippedThumb = null,
}) => {
  const { showToast } = useToast();
  const [loading, setLoading] = useState(false);
  const [starsBalance, setStarsBalance] = useState(0);
  const [gifts, setGifts] = useState<GiftCatalogItem[]>([]);
  const [tab, setTab] = useState<GiftCatalogTab>('all');
  const [selectedGift, setSelectedGift] = useState<GiftCatalogItem | null>(null);
  const [selectedPremiumMonths, setSelectedPremiumMonths] = useState<number | null>(null);
  const [caption, setCaption] = useState('');
  const [hideName, setHideName] = useState(false);
  const [sending, setSending] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setSelectedGift(null);
    setSelectedPremiumMonths(null);
    setCaption('');
    setHideName(false);
    setTab('all');
    if (!apiClient) return;
    let cancelled = false;
    setLoading(true);
    apiClient
      .getGiftCatalog()
      .then((res) => {
        if (cancelled) return;
        setStarsBalance(res.stars_balance ?? 0);
        setGifts(res.gifts || []);
      })
      .catch((err) => {
        if (!cancelled) {
          showToast(
            err instanceof Error ? err.message : 'Не удалось загрузить каталог подарков',
            'danger'
          );
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, apiClient, showToast]);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [isOpen, onClose]);

  const filteredGifts = useMemo(() => {
    if (tab === 'collectible') {
      return gifts.filter((g) => g.limited);
    }
    if (tab === 'owned') {
      return gifts.filter((g) => g.convert_stars > 0 && !g.sold_out);
    }
    return gifts;
  }, [gifts, tab]);

  if (!isOpen) return null;

  const handleConfirmSend = async () => {
    if (!apiClient || sending) return;
    if (!selectedGift && !selectedPremiumMonths) return;
    setSending(true);
    try {
      await apiClient.sendGift({
        peer_id: peerId,
        gift_id: selectedGift ? selectedGift.id_str : null,
        premium_months: selectedPremiumMonths,
        message: caption.trim() || null,
        hide_name: hideName,
      });
      showToast('Подарок отправлен!', 'success');
      onClose();
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : 'Не удалось отправить подарок (проверьте баланс Stars)',
        'danger'
      );
    } finally {
      setSending(false);
    }
  };

  return createPortal(
    <div
      className="td-profile-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="td-send-gift-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Отправить подарок"
      >
        <div className="td-send-gift-head">
          <div className="td-send-gift-peer">
            <Avatar
              src={peerAvatarUrl}
              placeholderThumb={peerStrippedThumb}
              idSeed={peerId}
              title={peerTitle}
              size={34}
            />
            <div>
              <div className="td-send-gift-title">Отправить подарок</div>
              <div className="td-send-gift-sub">{peerTitle}</div>
            </div>
          </div>
          <div className="td-send-gift-head-right">
            <span className="td-stars-balance-pill" title="Баланс Telegram Stars">
              <IconSparkles size={13} />
              <span>{starsBalance.toLocaleString(getCurrentUiLocale())}</span>
            </span>
            <button
              type="button"
              className="td-tool-ico-btn"
              onClick={onClose}
              aria-label="Закрыть"
            >
              <IconClose size={16} />
            </button>
          </div>
        </div>

        <div className="td-send-gift-body ios-scroll">
          {selectedGift || selectedPremiumMonths ? (
            <div className="td-send-gift-confirm">
              <div className="td-send-gift-preview">
                {selectedGift ? (
                  <>
                    <StickerPlayer
                      src={selectedGift.sticker_url ? apiClient?.resolveResourceUrl(selectedGift.sticker_url) : undefined}
                      fallbackSrc={
                        selectedGift.sticker_thumb_url
                          ? apiClient?.resolveResourceUrl(selectedGift.sticker_thumb_url)
                          : undefined
                      }
                      format="auto"
                      emoji={selectedGift.emoji || '🎁'}
                      size={96}
                      playMode="loop"
                    />
                    <div className="td-send-gift-preview-name">{selectedGift.title}</div>
                    <div className="td-send-gift-preview-cost">
                      <IconSparkles size={13} />
                      <span>{selectedGift.stars} Stars</span>
                    </div>
                  </>
                ) : (
                  <>
                    <div className="td-send-gift-prem-badge">
                      <IconCrown size={34} />
                    </div>
                    <div className="td-send-gift-preview-name">
                      Telegram Premium на {selectedPremiumMonths} мес.
                    </div>
                    <div className="td-send-gift-preview-cost">Оплата через Telegram Stars</div>
                  </>
                )}
              </div>

              <label className="td-auth-field">
                <span>Подпись к подарку (необязательно)</span>
                <input
                  type="text"
                  className="ios-input"
                  maxLength={128}
                  placeholder="Поздравляю!"
                  value={caption}
                  onChange={(e) => setCaption(e.target.value)}
                />
              </label>

              {selectedGift && (
                <div className="td-send-gift-checkbox" style={{ justifyContent: 'space-between' }}>
                  <span>Скрыть моё имя для получателя (подарок будет анонимным)</span>
                  <GlassSwitch
                    checked={hideName}
                    onChange={setHideName}
                    ariaLabel="Скрыть моё имя для получателя"
                  />
                </div>
              )}

              <div className="td-send-gift-actions">
                <button
                  type="button"
                  className="ios-btn-ghost"
                  onClick={() => {
                    setSelectedGift(null);
                    setSelectedPremiumMonths(null);
                  }}
                >
                  Назад к выбору
                </button>
                <button
                  type="button"
                  className="ios-btn-primary"
                  disabled={sending}
                  onClick={() => void handleConfirmSend()}
                >
                  <IconCheck size={15} />
                  <span>{sending ? 'Отправка...' : 'Отправить подарок'}</span>
                </button>
              </div>
            </div>
          ) : (
            <>
              <div className="td-send-gift-section-label">
                <IconCrown size={14} />
                <span>Подарить Telegram Premium за Stars</span>
              </div>
              <div className="td-send-gift-prem-row">
                {PREMIUM_TIERS.map((tier) => (
                  <button
                    key={tier.months}
                    type="button"
                    className="td-send-gift-prem-card"
                    onClick={() => setSelectedPremiumMonths(tier.months)}
                  >
                    <span className="td-send-gift-prem-title">{tier.label}</span>
                    <span className="td-send-gift-prem-stars">
                      <IconSparkles size={12} /> ~{tier.starsEst}
                    </span>
                  </button>
                ))}
              </div>

              <div className="td-send-gift-tabs">
                {[
                  { id: 'all' as const, label: 'Все' },
                  { id: 'owned' as const, label: 'Доступные' },
                  { id: 'collectible' as const, label: 'Коллекционные' },
                ].map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className={`td-send-gift-tab ${tab === t.id ? 'active' : ''}`}
                    onClick={() => setTab(t.id)}
                  >
                    {t.label}
                  </button>
                ))}
              </div>

              {loading ? (
                <div className="td-send-gift-empty">Загрузка каталога Telegram Gifts...</div>
              ) : filteredGifts.length === 0 ? (
                <div className="td-send-gift-empty">
                  <IconGift size={24} />
                  <span>Подарки не найдены</span>
                </div>
              ) : (
                <div className="td-send-gift-grid">
                  {filteredGifts.map((gift) => {
                    const stickerUrl = gift.sticker_url
                      ? apiClient?.resolveResourceUrl(gift.sticker_url)
                      : undefined;
                    const thumbUrl = gift.sticker_thumb_url
                      ? apiClient?.resolveResourceUrl(gift.sticker_thumb_url)
                      : undefined;
                    return (
                      <button
                        key={gift.id_str}
                        type="button"
                        disabled={gift.sold_out}
                        className={`td-send-gift-tile ${gift.sold_out ? 'sold-out' : ''}`}
                        onClick={() => setSelectedGift(gift)}
                      >
                        {gift.limited && (
                          <span className="td-send-gift-badge">
                            {gift.sold_out
                              ? 'Распродано'
                              : gift.availability_remains != null
                                ? `Осталось ${gift.availability_remains}`
                                : 'Лимит'}
                          </span>
                        )}
                        <StickerPlayer
                          src={stickerUrl}
                          fallbackSrc={thumbUrl}
                          format="auto"
                          emoji={gift.emoji || '🎁'}
                          size={68}
                          hoverPlay
                          lazy
                        />
                        <div className="td-send-gift-price">
                          <IconSparkles size={11} />
                          <span>{gift.stars}</span>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>,
    document.body
  );
};
