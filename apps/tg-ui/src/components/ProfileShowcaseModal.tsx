import React, { useEffect, useState } from 'react';
import { MirageApiClient } from '../api/mirageClient';
import { MusicTrack, ProfileShowcaseResponse, StarGiftRecord } from '../types/mirage';
import { GiftCardTile } from './GiftCardTile';
import { GiftDetailModal } from './GiftDetailModal';
import { IconClose, IconGift, IconMusic, IconPlay } from './Icons';

interface ProfileShowcaseModalProps {
  isOpen: boolean;
  onClose: () => void;
  showcase: ProfileShowcaseResponse | null;
  onPlayTrack: (track: MusicTrack) => void;
  apiClient?: MirageApiClient | null;
}

export const ProfileShowcaseModal: React.FC<ProfileShowcaseModalProps> = ({
  isOpen,
  onClose,
  showcase,
  onPlayTrack,
  apiClient = null,
}) => {
  const [selectedGift, setSelectedGift] = useState<StarGiftRecord | null>(null);

  useEffect(() => {
    if (!isOpen || selectedGift) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [isOpen, selectedGift, onClose]);

  if (!isOpen || !showcase) return null;

  const { profile_music: profileMusic, gifts, tracks } = showcase;

  return (
    <div
      className="ios-modal-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      role="dialog"
      aria-modal="true"
      aria-label="Витрина профиля и треки"
    >
      <div className="ios-modal-card" style={{ maxWidth: 500 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <IconGift size={18} />
            <span style={{ fontSize: 16, fontWeight: 700 }}>Витрина профиля и треки</span>
          </div>
          <button type="button" className="lg-pill-btn lg-icon-btn" onClick={onClose} aria-label="Закрыть">
            <IconClose size={16} />
          </button>
        </div>

        <div className="ios-scroll" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 16 }}>
          {profileMusic && (
            <div className="ios-group-card">
              <div className="ios-cell ios-cell-clickable" onClick={() => onPlayTrack(profileMusic)}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
                  <span className="ios-cell-icon" style={{ background: 'var(--tg-accent)' }}>
                    <IconMusic size={16} />
                  </span>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 14, fontWeight: 600 }}>{profileMusic.title}</div>
                    <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{profileMusic.artist}</div>
                  </div>
                </div>
                <span style={{ color: 'var(--tg-accent)' }}>
                  <IconPlay size={16} />
                </span>
              </div>
            </div>
          )}

          <div>
            <div className="ios-section-label">Коллекция подарков ({gifts.length})</div>
            {gifts.length === 0 ? (
              <div className="ios-group-card" style={{ padding: 20, textAlign: 'center', color: 'var(--text-secondary)' }}>
                Сохранённых подарков Telegram Stars пока нет
              </div>
            ) : (
              <div className="ios-gift-grid" style={{ padding: 0 }}>
                {gifts.map((gift, idx) => (
                  <GiftCardTile
                    key={`${gift.saved_id ?? gift.msg_id ?? gift.id}_${idx}`}
                    gift={gift}
                    apiClient={apiClient}
                    stickerSize={56}
                    lazy
                    onClick={() => setSelectedGift(gift)}
                  />
                ))}
              </div>
            )}
          </div>

          {tracks.length > 0 && (
            <div>
              <div className="ios-section-label">Аудиозаписи из чатов ({tracks.length})</div>
              <div className="ios-group-card">
                {tracks.map((tr) => (
                  <div
                    key={tr.id}
                    className="ios-cell ios-cell-clickable"
                    onClick={() => onPlayTrack(tr)}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                      <span className="ios-cell-icon" style={{ background: 'var(--bg-elevated-2)' }}>
                        <IconMusic size={15} />
                      </span>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 13.5, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                          {tr.title}
                        </div>
                        <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>{tr.artist}</div>
                      </div>
                    </div>
                    <IconPlay size={15} />
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>

      <GiftDetailModal
        gift={selectedGift}
        apiClient={apiClient}
        onClose={() => setSelectedGift(null)}
      />
    </div>
  );
};
