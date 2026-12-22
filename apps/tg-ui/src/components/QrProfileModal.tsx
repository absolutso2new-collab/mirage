import React, { useEffect, useState } from 'react';
import QRCode from 'qrcode';
import { AccountProfile } from '../types/mirage';
import { useToast } from './LiquidToast';
import { IconClose, IconCopy, IconPalette } from './Icons';

export interface QrPeerTarget {
  id: number;
  title: string;
  username?: string | null;
  dcLabel?: string | null;
  chatType?: string | null;
}

interface QrProfileModalProps {
  isOpen: boolean;
  onClose: () => void;
  profile: AccountProfile | null;
  target?: QrPeerTarget | null;
  currentAccent: string;
  onAccentChange: (accent: string) => void;
}

const ACCENT_PRESETS = [
  { id: 'mono', label: 'Графит OLED', color: '#3a3a3d' },
  { id: 'sage', label: 'Шалфей', color: '#7da089' },
  { id: 'blue', label: 'Кобальт', color: '#2f7cf6' },
  { id: 'indigo', label: 'Индиго', color: '#7873f5' },
  { id: 'amber', label: 'Янтарь', color: '#e59318' },
  { id: 'rose', label: 'Роза', color: '#d94c6c' },
];

export const QrProfileModal: React.FC<QrProfileModalProps> = ({
  isOpen,
  onClose,
  profile,
  target = null,
  currentAccent,
  onAccentChange,
}) => {
  const { showToast } = useToast();
  const [qrDataUrl, setQrDataUrl] = useState<string>('');
  const [showPalette, setShowPalette] = useState<boolean>(false);

  const effectiveId = target ? target.id : (profile?.user_id || 0);
  const effectiveTitle = target ? target.title : (profile?.full_name || 'Mirage');
  const effectiveUsername = target ? (target.username || null) : (profile?.username || null);
  const effectiveDcLabel = target
    ? target.dcLabel || null
    : profile?.dc_id
      ? `DC${profile.dc_id}`
      : null;

  const qrLink = effectiveUsername
    ? `https://t.me/${effectiveUsername}`
    : effectiveId < -1000000000000
      ? `https://t.me/c/${String(Math.abs(effectiveId)).replace(/^100/, '')}/1`
      : effectiveId > 0
        ? `tg://user?id=${effectiveId}`
        : `https://t.me/`;
  const displayHandle = effectiveUsername ? `@${effectiveUsername}` : effectiveTitle;

  useEffect(() => {
    if (!isOpen) return;
    QRCode.toDataURL(qrLink, {
      width: 240,
      margin: 2,
      color: { dark: '#000000', light: '#ffffff' },
    })
      .then(setQrDataUrl)
      .catch(console.error);
  }, [isOpen, qrLink]);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  const copyLink = async () => {
    try {
      await navigator.clipboard.writeText(qrLink);
      showToast('Ссылка скопирована', 'success');
    } catch {
      showToast('Не удалось скопировать ссылку', 'danger');
    }
  };

  return (
    <div
      className="ios-modal-backdrop td-qr-modal-backdrop"
      style={{ zIndex: 360 }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      role="dialog"
      aria-modal="true"
      aria-label={`QR-код ${displayHandle}`}
    >
      <div
        className="ios-modal-card"
        style={{ maxWidth: 380, textAlign: 'center', position: 'relative' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <button
            type="button"
            className="lg-pill-btn lg-icon-btn"
            onClick={() => setShowPalette((p) => !p)}
            title="Выбрать акцент карточки"
          >
            <IconPalette size={16} />
          </button>
          <span style={{ fontSize: 15, fontWeight: 600 }}>QR-код</span>
          <button
            type="button"
            className="lg-pill-btn lg-icon-btn"
            onClick={onClose}
            aria-label="Закрыть"
          >
            <IconClose size={16} />
          </button>
        </div>

        <div
          style={{
            borderRadius: 20,
            padding: '22px 18px',
            background: 'linear-gradient(155deg, rgba(255,255,255,0.98) 0%, rgba(242,244,248,0.98) 100%)',
            color: '#111114',
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: 10,
            boxShadow: 'inset 0 0 0 1px rgba(0,0,0,0.06)',
          }}
        >
          {qrDataUrl ? (
            <img
              src={qrDataUrl}
              alt={`QR-код ${displayHandle}`}
              decoding="async"
              style={{ width: 204, height: 204, borderRadius: 12 }}
            />
          ) : (
            <div style={{ width: 204, height: 204 }} />
          )}
          <div style={{ fontSize: 17, fontWeight: 600, color: 'var(--tg-accent)', letterSpacing: '-0.01em' }}>
            {displayHandle}
          </div>
          {effectiveUsername && effectiveTitle && effectiveTitle !== effectiveUsername && (
            <div style={{ fontSize: 13, color: '#374151', fontWeight: 500 }}>
              {effectiveTitle}
            </div>
          )}
          {effectiveId !== 0 && (
            <div style={{ fontSize: 11.5, color: '#6b7280', fontWeight: 500 }}>
              ID: {effectiveId}{effectiveDcLabel ? ` · ${effectiveDcLabel}` : ''}
            </div>
          )}
        </div>

        {showPalette && (
          <div className="ios-group-card" style={{ padding: 12 }}>
            <div className="ios-section-label" style={{ textAlign: 'left', paddingLeft: 2 }}>
              Акцент профиля
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', gap: 6 }}>
              {ACCENT_PRESETS.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => onAccentChange(p.id)}
                  title={p.label}
                  style={{
                    flex: 1,
                    height: 32,
                    borderRadius: 10,
                    background: p.color,
                    border: currentAccent === p.id ? '2px solid #ffffff' : '1px solid rgba(255,255,255,0.18)',
                    cursor: 'pointer',
                  }}
                />
              ))}
            </div>
          </div>
        )}

        <div style={{ display: 'flex', gap: 8 }}>
          <button type="button" className="ios-btn-primary" style={{ flex: 1 }} onClick={copyLink}>
            <IconCopy size={15} />
            <span>Копировать ссылку</span>
          </button>
        </div>
      </div>
    </div>
  );
};
