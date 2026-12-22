import React, { useEffect, useState } from 'react';
import { AccountSlot } from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { Avatar } from './Avatar';
import { IconBookmark, IconCheck, IconClose, IconLock, IconPlus, IconTrash } from './Icons';

interface AccountMenuPopoverProps {
  isOpen: boolean;
  onClose: () => void;
  accounts: AccountSlot[];
  activeAccount: AccountSlot | null;
  apiClient?: MirageApiClient | null;
  selfAvatarUrl?: string;
  avatarRefreshKey?: number;
  onSwitchAccount: (id: string) => void;
  onRemoveAccount?: (id: string) => Promise<void>;
  onAddAccount: (name: string, username?: string) => Promise<void>;
  onOpenSavedMessages: () => void;
  onMarkAllRead: () => void;
  onLock: () => void;
  passcodeEnabled: boolean;
}

export const AccountMenuPopover: React.FC<AccountMenuPopoverProps> = ({
  isOpen,
  onClose,
  accounts,
  activeAccount,
  apiClient,
  selfAvatarUrl,
  avatarRefreshKey = 0,
  onSwitchAccount,
  onRemoveAccount,
  onAddAccount,
  onOpenSavedMessages,
  onMarkAllRead,
  onLock,
  passcodeEnabled,
}) => {
  const [showAddForm, setShowAddForm] = useState(false);
  const [newName, setNewName] = useState('');
  const [newUsername, setNewUsername] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [removingId, setRemovingId] = useState<string | null>(null);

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

  if (!isOpen) return null;

  const handleCreateAccount = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newName.trim() || submitting) return;
    setSubmitting(true);
    try {
      await onAddAccount(newName.trim(), newUsername.trim() || undefined);
      setNewName('');
      setNewUsername('');
      setShowAddForm(false);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div
      className="ios-modal-backdrop"
      style={{
        alignItems: 'flex-start',
        justifyContent: 'flex-start',
        padding: '56px 14px 14px',
        background: 'rgba(0,0,0,0.42)',
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="ios-modal-card"
        role="dialog"
        aria-modal="true"
        aria-label="Аккаунты Mirage"
        style={{ maxWidth: 332, padding: 14, gap: 10 }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '2px 4px',
          }}
        >
          <span style={{ fontSize: 14, fontWeight: 700 }}>Аккаунты Mirage</span>
          <button
            type="button"
            className="ios-composer-action"
            onClick={onClose}
            aria-label="Закрыть"
          >
            <IconClose size={15} />
          </button>
        </div>

        <div className="ios-group-card">
          {accounts.map((acc) => {
            const isActive = acc.id === activeAccount?.id || acc.is_active;
            const canRemove = Boolean(onRemoveAccount) && accounts.length > 1 && acc.id !== 'default';
            return (
              <div
                key={acc.id}
                className="ios-cell ios-cell-clickable"
                onClick={() => {
                  onSwitchAccount(acc.id);
                  onClose();
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
                  <Avatar
                    src={
                      isActive
                        ? selfAvatarUrl
                        : apiClient?.getAccountAvatarUrl(acc.id, 'small')
                    }
                    idSeed={acc.user_id || acc.display_name.charCodeAt(0) * 19 || 1}
                    title={acc.display_name}
                    size={36}
                    refreshKey={avatarRefreshKey}
                  />
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: 13.5,
                        fontWeight: 600,
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {acc.display_name}
                    </div>
                    <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
                      {acc.username ? `@${acc.username}` : 'Слот аккаунта'}
                    </div>
                  </div>
                </div>
                <div
                  style={{ display: 'flex', alignItems: 'center', gap: 6 }}
                  onClick={(e) => e.stopPropagation()}
                >
                  {isActive && (
                    <span style={{ color: 'var(--tg-accent)', display: 'flex' }}>
                      <IconCheck size={16} />
                    </span>
                  )}
                  {canRemove && (
                    <button
                      type="button"
                      className="ios-composer-action"
                      title="Удалить слот аккаунта"
                      aria-label={`Удалить слот ${acc.display_name}`}
                      disabled={removingId === acc.id}
                      onClick={() => {
                        if (!onRemoveAccount) return;
                        setRemovingId(acc.id);
                        void onRemoveAccount(acc.id).finally(() => setRemovingId(null));
                      }}
                    >
                      <IconTrash size={14} />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {showAddForm ? (
          <form onSubmit={handleCreateAccount} style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <input
              type="text"
              className="ios-input"
              placeholder="Имя слота"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              autoFocus
            />
            <input
              type="text"
              className="ios-input"
              placeholder="@username (необязательно)"
              value={newUsername}
              onChange={(e) => setNewUsername(e.target.value)}
            />
            <div style={{ display: 'flex', gap: 8 }}>
              <button
                type="submit"
                className="ios-btn-primary"
                style={{ flex: 1 }}
                disabled={submitting || !newName.trim()}
              >
                {submitting ? 'Создание...' : 'Создать слот'}
              </button>
              <button type="button" className="ios-btn-ghost" onClick={() => setShowAddForm(false)}>
                Отмена
              </button>
            </div>
          </form>
        ) : (
          <button type="button" className="ios-btn-ghost" onClick={() => setShowAddForm(true)}>
            <IconPlus size={15} />
            <span>Добавить слот аккаунта</span>
          </button>
        )}

        <div className="ios-group-card">
          <div
            className="ios-cell ios-cell-clickable"
            onClick={() => {
              onOpenSavedMessages();
              onClose();
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <span className="ios-cell-icon" style={{ background: '#3a3a3f' }}>
                <IconBookmark size={15} />
              </span>
              <span style={{ fontSize: 13.5, fontWeight: 500 }}>Избранное</span>
            </div>
          </div>
          <div
            className="ios-cell ios-cell-clickable"
            onClick={() => {
              onMarkAllRead();
              onClose();
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <span className="ios-cell-icon" style={{ background: '#30d158' }}>
                <IconCheck size={15} />
              </span>
              <span style={{ fontSize: 13.5, fontWeight: 500 }}>Прочитать все чаты</span>
            </div>
          </div>
          {passcodeEnabled && (
            <div
              className="ios-cell ios-cell-clickable"
              onClick={() => {
                onLock();
                onClose();
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <span className="ios-cell-icon" style={{ background: '#ff453a' }}>
                  <IconLock size={15} />
                </span>
                <span style={{ fontSize: 13.5, fontWeight: 500, color: '#ff6b63' }}>
                  Заблокировать Mirage
                </span>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
