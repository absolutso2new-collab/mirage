import React, { useEffect, useRef, useState } from 'react';
import { IconLock } from './Icons';
import { useI18n } from '../utils/i18n';

interface LockScreenProps {
  onUnlock: (passcode: string) => Promise<boolean>;
}

export const LockScreen: React.FC<LockScreenProps> = ({ onUnlock }) => {
  const { t } = useI18n();
  const [passcode, setPasscode] = useState('');
  const [error, setError] = useState(false);
  const [loading, setLoading] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    inputRef.current?.focus();
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Tab') return;
      const root = containerRef.current;
      if (!root) return;
      const focusable = Array.from(
        root.querySelectorAll<HTMLElement>(
          'input:not([disabled]), button:not([disabled]), [tabindex]:not([tabindex="-1"])'
        )
      );
      if (focusable.length === 0) {
        e.preventDefault();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (!root.contains(document.activeElement)) {
        e.preventDefault();
        first.focus();
        return;
      }
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, []);

  const handleSubmit = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!passcode.trim() || loading) return;

    setLoading(true);
    setError(false);
    try {
      const ok = await onUnlock(passcode);
      if (!ok) {
        setError(true);
        setPasscode('');
      }
    } catch {
      setError(true);
      setPasscode('');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      ref={containerRef}
      role="dialog"
      aria-modal="true"
      aria-labelledby="mirage-lock-title"
      className="tg-lock-overlay"
      style={{
        position: 'fixed',
        top: 28,
        left: 0,
        right: 0,
        bottom: 0,
        zIndex: 9999,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}
    >
      <div
        className="ios-modal-card tg-lock-card"
        style={{
          maxWidth: 360,
          alignItems: 'center',
          textAlign: 'center',
          padding: '32px 28px',
        }}
      >
        <div
          className="tg-lock-badge"
          style={{
            width: 60,
            height: 60,
            borderRadius: '50%',
            background: 'var(--tg-accent-soft)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: 'var(--tg-accent)',
          }}
        >
          <IconLock size={26} />
        </div>

        <div>
          <h2 id="mirage-lock-title" style={{ margin: '0 0 6px', fontSize: 19, fontWeight: 700 }}>
            {t('lock_title')}
          </h2>
          <p style={{ margin: 0, fontSize: 13, color: 'var(--text-secondary)' }}>
            {t('lock_subtitle')}
          </p>
        </div>

        <form onSubmit={handleSubmit} style={{ width: '100%', display: 'flex', flexDirection: 'column', gap: 12 }}>
          <input
            ref={inputRef}
            type="password"
            autoFocus
            value={passcode}
            onChange={(e) => {
              setPasscode(e.target.value);
              if (error) setError(false);
            }}
            placeholder={t('lock_placeholder')}
            aria-label={t('lock_placeholder')}
            className="ios-input"
            style={{
              textAlign: 'center',
              letterSpacing: '0.2em',
              borderColor: error ? 'var(--tg-red)' : undefined,
            }}
          />

          {error && (
            <div role="alert" style={{ fontSize: 12.5, color: 'var(--tg-red)', fontWeight: 600 }}>
              {t('lock_wrong')}
            </div>
          )}

          <button
            type="submit"
            disabled={loading || !passcode.trim()}
            className="ios-btn-primary"
            style={{ width: '100%' }}
          >
            {loading ? t('lock_checking') : t('lock_unlock')}
          </button>
        </form>
      </div>
    </div>
  );
};
