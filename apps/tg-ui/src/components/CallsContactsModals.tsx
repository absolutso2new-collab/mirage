import React, { useEffect, useMemo, useRef, useState } from 'react';
import { MirageApiClient } from '../api/mirageClient';
import { CallLogRecord, ChatRecord, ContactRecord } from '../types/mirage';
import { Avatar } from './Avatar';
import { CustomScrollbar } from './CustomScrollbar';
import { getCurrentUiLocale } from '../utils/i18n';
import {
  IconCallArrowIn,
  IconCallArrowOut,
  IconClose,
  IconPhone,
  IconPlus,
  IconPremiumBadge,
  IconSearch,
  IconVideo,
} from './Icons';

function formatModalCallDate(ts: number): string {
  if (!ts) return '';
  const locale = getCurrentUiLocale();
  const d = new Date(ts * 1000);
  const now = new Date();
  const timeStr = d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === now.toDateString()) {
    return timeStr;
  }
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (d.toDateString() === yesterday.toDateString()) {
    return `Вчера, ${timeStr}`;
  }
  return `${d.toLocaleDateString(locale, { day: '2-digit', month: '2-digit', year: '2-digit' })}`;
}

function formatCallDurationHuman(secs?: number | null): string {
  if (!secs || secs <= 0) return '';
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  if (m >= 60) {
    const h = Math.floor(m / 60);
    const remM = m % 60;
    return `${h} ч ${remM} мин`;
  }
  return m > 0 ? `${m} мин ${s} с` : `${s} с`;
}

export interface ContactsModalProps {
  isOpen: boolean;
  onClose: () => void;
  apiClient: MirageApiClient | null;
  chats: ChatRecord[];
  avatarRefreshKey?: number;
  onSelectChat: (chatId: number) => void;
  onStartCall?: (peerId: number, peerTitle: string, isVideo?: boolean) => void;
}

export const ContactsModal: React.FC<ContactsModalProps> = ({
  isOpen,
  onClose,
  apiClient,
  chats,
  avatarRefreshKey = 0,
  onSelectChat,
  onStartCall,
}) => {
  const [contacts, setContacts] = useState<ContactRecord[]>([]);
  const [globalResults, setGlobalResults] = useState<ChatRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState('');
  const [sortBy, setSortBy] = useState<'online' | 'name'>('online');
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const lastCompositionEndRef = useRef<number | null>(null);

  const chatById = useMemo(() => {
    const map = new Map<number, ChatRecord>();
    for (const c of chats) map.set(c.chat_id, c);
    return map;
  }, [chats]);

  useEffect(() => {
    if (!isOpen || !apiClient) return;
    let cancelled = false;
    setLoading(true);
    apiClient
      .listContacts()
      .then((list) => {
        if (!cancelled) setContacts(list);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, apiClient]);

  useEffect(() => {
    if (!isOpen || !apiClient) return;
    const q = query.trim();
    if (q.length < 2) {
      setGlobalResults([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      apiClient
        .searchGlobalPeers(q, 12)
        .then((res) => {
          if (!cancelled) setGlobalResults(res);
        })
        .catch(() => {
          if (!cancelled) setGlobalResults([]);
        });
    }, 240);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [isOpen, apiClient, query]);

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

  const visibleContacts = useMemo(() => {
    const q = query.trim().toLowerCase();
    const base = q
      ? contacts.filter(
          (c) =>
            c.full_name.toLowerCase().includes(q) ||
            (c.username && c.username.toLowerCase().includes(q)) ||
            (c.phone && c.phone.includes(q))
        )
      : contacts;

    return [...base].sort((a, b) => {
      if (sortBy === 'name') {
        return a.full_name.localeCompare(b.full_name, getCurrentUiLocale());
      }
      const aOnline = Boolean(chatById.get(a.user_id)?.is_online ?? a.is_online);
      const bOnline = Boolean(chatById.get(b.user_id)?.is_online ?? b.is_online);
      return Number(bOnline) - Number(aOnline) || a.full_name.localeCompare(b.full_name, getCurrentUiLocale());
    });
  }, [contacts, query, sortBy, chatById]);

  if (!isOpen) return null;

  return (
    <div
      className="td-box-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="td-box-modal" role="dialog" aria-modal="true" aria-label="Контакты">
        <div className="td-box-header">
          <span className="td-box-title">Контакты</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <button
              type="button"
              className="td-text-btn"
              onClick={() => setSortBy((s) => (s === 'online' ? 'name' : 'online'))}
            >
              {sortBy === 'online' ? 'По времени входа' : 'По имени'}
            </button>
            <button type="button" className="td-tool-ico-btn" onClick={onClose} aria-label="Закрыть">
              <IconClose size={16} />
            </button>
          </div>
        </div>

        <div className="td-box-search-wrap">
          <IconSearch size={15} />
          <input
            type="text"
            autoFocus
            aria-label="Поиск контактов"
            placeholder="Поиск"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onCompositionEnd={(e) => {
              lastCompositionEndRef.current = e.timeStamp;
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                if (
                  e.nativeEvent.isComposing ||
                  e.keyCode === 229 ||
                  (lastCompositionEndRef.current !== null &&
                    Math.abs(e.timeStamp - lastCompositionEndRef.current) < 50)
                ) {
                  return;
                }
                if (visibleContacts.length > 0) {
                  onSelectChat(visibleContacts[0].user_id);
                  onClose();
                } else if (globalResults.length > 0) {
                  onSelectChat(globalResults[0].chat_id);
                  onClose();
                }
              }
            }}
          />
          {query && (
            <button type="button" className="ios-search-clear" onClick={() => setQuery('')}>
              <IconClose size={10} />
            </button>
          )}
        </div>

        <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0 }}>
          <div ref={scrollRef} className="td-box-list ios-scroll">
            {loading && contacts.length === 0 ? (
              <div className="td-box-empty">Загрузка контактов...</div>
            ) : visibleContacts.length === 0 && globalResults.length === 0 ? (
              <div className="td-box-empty">Контакты не найдены</div>
            ) : (
              <>
                {visibleContacts.map((c) => {
                  const cachedChat = chatById.get(c.user_id);
                  const online = Boolean(cachedChat?.is_online ?? c.is_online);
                  const statusStr = online
                    ? 'в сети'
                    : cachedChat?.last_seen_text || c.status_text || 'не в сети';
                  return (
                    <div
                      key={c.user_id}
                      className="td-box-row"
                      onClick={() => {
                        onSelectChat(c.user_id);
                        onClose();
                      }}
                    >
                      <Avatar
                        src={apiClient?.getChatAvatarUrl(
                          c.user_id,
                          cachedChat?.photo_id_str ?? cachedChat?.photo_id,
                          'small'
                        )}
                        placeholderThumb={cachedChat?.avatar_stripped_thumb}
                        idSeed={c.user_id}
                        title={c.full_name}
                        size={42}
                        isOnline={online}
                        refreshKey={avatarRefreshKey}
                      />
                      <div className="td-box-row-meta">
                        <div className="td-box-row-title">
                          <span>{c.full_name}</span>
                          {c.is_premium && <IconPremiumBadge size={13} />}
                        </div>
                        <div
                          className={`td-box-row-sub ${online ? 'is-online' : ''}`}
                        >
                          {statusStr}
                        </div>
                      </div>
                      {onStartCall && !c.is_bot && (
                        <button
                          type="button"
                          className="td-box-row-action"
                          title={`Позвонить ${c.full_name}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            onStartCall(c.user_id, c.full_name, false);
                            onClose();
                          }}
                        >
                          <IconPhone size={15} />
                        </button>
                      )}
                    </div>
                  );
                })}

                {globalResults.length > 0 && (
                  <>
                    <div className="td-section-caption" style={{ paddingTop: 10 }}>
                      Глобальный поиск
                    </div>
                    {globalResults
                      .filter((p) => !visibleContacts.some((vc) => vc.user_id === p.chat_id))
                      .map((peer) => (
                        <div
                          key={`g_${peer.chat_id}`}
                          className="td-box-row"
                          onClick={() => {
                            onSelectChat(peer.chat_id);
                            onClose();
                          }}
                        >
                          <Avatar
                            src={apiClient?.getChatAvatarUrl(
                              peer.chat_id,
                              peer.photo_id_str ?? peer.photo_id,
                              'small'
                            )}
                            placeholderThumb={peer.avatar_stripped_thumb}
                            idSeed={peer.chat_id}
                            title={peer.title}
                            size={42}
                            refreshKey={avatarRefreshKey}
                          />
                          <div className="td-box-row-meta">
                            <div className="td-box-row-title">
                              <span>{peer.title}</span>
                            </div>
                            <div className="td-box-row-sub">
                              {peer.username ? `@${peer.username}` : peer.chat_type}
                            </div>
                          </div>
                        </div>
                      ))}
                  </>
                )}
              </>
            )}
          </div>
          <CustomScrollbar
            scrollRef={scrollRef}
            variant="list"
            contentVersion={`${visibleContacts.length}_${globalResults.length}`}
          />
        </div>

        <div className="td-box-footer">
          <span style={{ fontSize: 12, color: 'var(--text-tertiary)' }}>
            {contacts.length > 0 ? `Контактов: ${contacts.length}` : 'Поиск по имени и @username'}
          </span>
          <button type="button" className="td-box-footer-btn" onClick={onClose}>
            Закрыть
          </button>
        </div>
      </div>
    </div>
  );
};

export interface CallsModalProps {
  isOpen: boolean;
  onClose: () => void;
  apiClient: MirageApiClient | null;
  chats: ChatRecord[];
  avatarRefreshKey?: number;
  onSelectChat: (chatId: number) => void;
  onStartCall: (peerId: number, peerTitle: string, isVideo?: boolean) => void;
  onOpenNewCallPicker?: () => void;
}

export const CallsModal: React.FC<CallsModalProps> = ({
  isOpen,
  onClose,
  apiClient,
  chats,
  avatarRefreshKey = 0,
  onSelectChat,
  onStartCall,
  onOpenNewCallPicker,
}) => {
  const [tab, setTab] = useState<'all' | 'missed'>('all');
  const [calls, setCalls] = useState<CallLogRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState('');
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const chatById = useMemo(() => {
    const map = new Map<number, ChatRecord>();
    for (const c of chats) map.set(c.chat_id, c);
    return map;
  }, [chats]);

  useEffect(() => {
    if (!isOpen || !apiClient) return;
    let cancelled = false;
    setLoading(true);
    apiClient
      .listCalls(tab === 'missed', 60)
      .then((res) => {
        if (!cancelled) setCalls(res);
      })
      .catch(() => {
        if (!cancelled) setCalls([]);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, apiClient, tab]);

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

  const filteredCalls = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return calls;
    return calls.filter(
      (c) =>
        c.peer_title.toLowerCase().includes(q) ||
        (c.peer_username && c.peer_username.toLowerCase().includes(q))
    );
  }, [calls, query]);

  if (!isOpen) return null;

  return (
    <div
      className="td-box-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="td-box-modal" role="dialog" aria-modal="true" aria-label="Звонки">
        <div className="td-box-header" style={{ paddingBottom: 0, borderBottom: 'none' }}>
          <span className="td-box-title">Звонки</span>
          <button type="button" className="td-tool-ico-btn" onClick={onClose} aria-label="Закрыть">
            <IconClose size={16} />
          </button>
        </div>

        {/* Clean tdesktop Underline Tabs: Все | Пропущенные */}
        <div className="td-box-tabs">
          <button
            type="button"
            className={`td-box-tab ${tab === 'all' ? 'active' : ''}`}
            onClick={() => setTab('all')}
          >
            Все
          </button>
          <button
            type="button"
            className={`td-box-tab ${tab === 'missed' ? 'active' : ''}`}
            onClick={() => setTab('missed')}
          >
            Пропущенные
          </button>
        </div>

        {calls.length > 4 && (
          <div className="td-box-search-wrap">
            <IconSearch size={15} />
            <input
              type="text"
              aria-label="Поиск по звонкам"
              placeholder="Поиск по звонкам"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            {query && (
              <button type="button" className="ios-search-clear" onClick={() => setQuery('')}>
                <IconClose size={10} />
              </button>
            )}
          </div>
        )}

        <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0 }}>
          <div ref={scrollRef} className="td-box-list ios-scroll">
            {loading && calls.length === 0 ? (
              <div className="td-box-empty">Загрузка журнала звонков...</div>
            ) : filteredCalls.length === 0 ? (
              <div className="td-box-empty-hero">
                <span className="td-box-empty-orb">
                  <IconPhone size={24} />
                </span>
                <div style={{ fontSize: 14.5, fontWeight: 600, color: 'var(--text-primary)' }}>
                  {tab === 'missed' ? 'Пропущенных звонков нет' : 'Пока нет звонков'}
                </div>
                <div style={{ fontSize: 12.5, maxWidth: 240 }}>
                  История входящих и исходящих вызовов Telegram появится здесь.
                </div>
              </div>
            ) : (
              filteredCalls.map((call) => {
                const cachedChat = chatById.get(call.chat_id);
                const online = Boolean(cachedChat?.is_online);
                const dur = formatCallDurationHuman(call.duration_secs);
                const kindLabel = call.missed
                  ? call.is_outgoing
                    ? 'Отменённый'
                    : 'Пропущенный'
                  : call.is_outgoing
                    ? 'Исходящий'
                    : 'Входящий';
                return (
                  <div
                    key={call.call_id_str ?? `${call.chat_id}_${call.message_id}_${call.call_id}`}
                    className="td-box-row"
                    onClick={() => {
                      onSelectChat(call.chat_id);
                      onClose();
                    }}
                  >
                    <Avatar
                      src={apiClient?.getChatAvatarUrl(
                        call.chat_id,
                        cachedChat?.photo_id_str ?? cachedChat?.photo_id,
                        'small'
                      )}
                      placeholderThumb={cachedChat?.avatar_stripped_thumb}
                      idSeed={call.chat_id}
                      title={call.peer_title}
                      size={42}
                      isOnline={online}
                      refreshKey={avatarRefreshKey}
                    />
                    <div className="td-box-row-meta">
                      <div
                        className="td-box-row-title"
                        style={{ color: call.missed && !call.is_outgoing ? 'var(--tg-red)' : undefined }}
                      >
                        <span>{call.peer_title}</span>
                      </div>
                      <div className="td-box-row-sub" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                        <span
                          style={{
                            display: 'inline-flex',
                            color: call.missed ? 'var(--tg-red)' : 'var(--tg-green)',
                          }}
                        >
                          {call.is_outgoing ? (
                            <IconCallArrowOut size={13} />
                          ) : (
                            <IconCallArrowIn size={13} />
                          )}
                        </span>
                        <span>
                          {kindLabel}
                          {dur ? `, ${dur}` : ''}
                        </span>
                      </div>
                    </div>

                    <span className="td-call-row-date">{formatModalCallDate(call.timestamp)}</span>

                    <button
                      type="button"
                      className="td-box-row-action"
                      title={`Позвонить ${call.peer_title}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onStartCall(call.chat_id, call.peer_title, call.is_video);
                        onClose();
                      }}
                    >
                      {call.is_video ? <IconVideo size={16} /> : <IconPhone size={16} />}
                    </button>
                  </div>
                );
              })
            )}
          </div>
          <CustomScrollbar
            scrollRef={scrollRef}
            variant="list"
            contentVersion={`${tab}_${filteredCalls.length}`}
          />
        </div>

        <div className="td-box-footer">
          {onOpenNewCallPicker ? (
            <button
              type="button"
              className="td-box-footer-btn"
              onClick={() => {
                onClose();
                onOpenNewCallPicker();
              }}
            >
              <IconPlus size={14} />
              <span>Новый звонок</span>
            </button>
          ) : (
            <span />
          )}
          <button type="button" className="td-box-footer-btn" onClick={onClose}>
            Закрыть
          </button>
        </div>
      </div>
    </div>
  );
};
