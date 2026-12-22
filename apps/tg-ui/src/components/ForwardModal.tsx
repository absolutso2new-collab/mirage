import React, { useEffect, useMemo, useState } from 'react';
import { ChatRecord } from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { Avatar } from './Avatar';
import { useI18n } from '../utils/i18n';
import { IconClose, IconForward, IconSearch } from './Icons';

export interface ForwardModalProps {
  isOpen: boolean;
  chats: ChatRecord[];
  currentChatId?: number | null;
  apiClient: MirageApiClient | null;
  avatarRefreshKey?: number;
  previewText?: string;
  onSelectChat: (toChatId: number) => void;
  onClose: () => void;
}

function chatSubtitle(chat: ChatRecord): string {
  if (chat.username) return `@${chat.username}`;
  switch (chat.chat_type) {
    case 'channel':
      return 'Канал';
    case 'group':
    case 'supergroup':
      return 'Группа';
    default:
      return chat.is_bot ? 'Бот' : 'Личный чат';
  }
}

export const ForwardModal: React.FC<ForwardModalProps> = ({
  isOpen,
  chats,
  currentChatId,
  apiClient,
  avatarRefreshKey = 0,
  previewText,
  onSelectChat,
  onClose,
}) => {
  const { t } = useI18n();
  const [query, setQuery] = useState('');

  useEffect(() => {
    if (!isOpen) {
      setQuery('');
      return;
    }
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

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = q
      ? chats.filter(
          (c) =>
            c.title.toLowerCase().includes(q) ||
            (c.username || '').toLowerCase().includes(q)
        )
      : chats;
    return list.slice(0, 120);
  }, [chats, query]);

  if (!isOpen) return null;

  return (
    <div className="ios-modal-backdrop" onClick={onClose}>
      <div
        className="ios-modal-card"
        role="dialog"
        aria-modal="true"
        aria-label={t('forward_title')}
        style={{ maxWidth: 420 }}
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <IconForward size={18} />
            <span style={{ fontSize: 16, fontWeight: 700 }}>{t('forward_title')}</span>
          </div>
          <button type="button" className="ios-composer-action" onClick={onClose} aria-label="Закрыть">
            <IconClose size={16} />
          </button>
        </div>

        {previewText && (
          <div
            style={{
              fontSize: 12,
              color: 'var(--text-secondary)',
              background: 'rgba(255, 255, 255, 0.05)',
              borderRadius: 10,
              padding: '7px 10px',
              whiteSpace: 'nowrap',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
            }}
          >
            {previewText}
          </div>
        )}

        <div className="ios-search-pill">
          <IconSearch size={14} />
          <input
            type="text"
            autoFocus
            aria-label={t('forward_search')}
            placeholder={t('forward_search')}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          {query && (
            <button
              type="button"
              className="ios-composer-action"
              style={{ width: 22, height: 22 }}
              onClick={() => setQuery('')}
            >
              <IconClose size={12} />
            </button>
          )}
        </div>

        <div className="ios-scroll" style={{ maxHeight: 340, display: 'flex', flexDirection: 'column', gap: 4 }}>
          {filtered.length === 0 ? (
            <div style={{ padding: '24px 0', textAlign: 'center', fontSize: 13, color: 'var(--text-secondary)' }}>
              Чаты не найдены
            </div>
          ) : (
            filtered.map((c) => {
              const isCurrent = currentChatId === c.chat_id;
              return (
                <button
                  key={c.chat_id}
                  type="button"
                  className="ios-forward-chat-row"
                  onClick={() => onSelectChat(c.chat_id)}
                >
                  <Avatar
                    src={apiClient?.getChatAvatarUrl(c.chat_id)}
                    idSeed={c.chat_id}
                    title={c.title}
                    size={38}
                    isSaved={c.title === 'Избранное'}
                    refreshKey={avatarRefreshKey}
                  />
                  <div style={{ minWidth: 0, flex: 1, textAlign: 'left' }}>
                    <div
                      style={{
                        fontSize: 13.5,
                        fontWeight: 600,
                        color: 'var(--text-primary)',
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {c.title}
                    </div>
                    <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
                      {isCurrent ? 'Текущий чат' : chatSubtitle(c)}
                    </div>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
