import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { MirageApiClient } from '../api/mirageClient';
import {
  AvailableReactionRecord,
  MessageRecord,
  StickerCatalogResponse,
  StickerItem,
} from '../types/mirage';
import { AppleEmoji } from './AppleEmoji';
import { CachedImg } from './CachedImg';
import { StickerPlayer } from './StickerPlayer';
import { useToast } from './LiquidToast';
import { useI18n } from '../utils/i18n';
import {
  IconCheckSquare,
  IconChevronDown,
  IconClock,
  IconCopy,
  IconDownload,
  IconEdit,
  IconForward,
  IconLock,
  IconPin,
  IconReply,
  IconSearch,
  IconSmile,
  IconSparkles,
  IconTranslate,
  IconTrash,
} from './Icons';

export const QUICK_REACTIONS = ['❤️', '🔥', '👍', '😂', '👎', '🎉'] as const;

const FULL_TELEGRAM_REACTIONS: ReadonlyArray<{ emoji: string; kw: string }> = [
  { emoji: '❤️', kw: 'сердце любовь heart love' },
  { emoji: '👍', kw: 'лайк класс палец вверх thumbs up like' },
  { emoji: '👎', kw: 'дизлайк палец вниз dislike' },
  { emoji: '🔥', kw: 'огонь пожар fire hot' },
  { emoji: '🥰', kw: 'любовь мило влюбленный heart face' },
  { emoji: '👏', kw: 'аплодисменты хлопок clap' },
  { emoji: '😁', kw: 'улыбка смех grin' },
  { emoji: '🤔', kw: 'думаю вопрос think' },
  { emoji: '🤯', kw: 'взрыв мозга шок mind blown' },
  { emoji: '😱', kw: 'шок ужас scream' },
  { emoji: '🤬', kw: 'злость мат angry swear' },
  { emoji: '😢', kw: 'слеза грусть cry sad' },
  { emoji: '🎉', kw: 'праздник хлопушка ура party' },
  { emoji: '🤩', kw: 'звезды восторг star eyes' },
  { emoji: '🤮', kw: 'тошнота фу vomit' },
  { emoji: '💩', kw: 'какашка poop' },
  { emoji: '🙏', kw: 'молитва спасибо плиз pray please' },
  { emoji: '👌', kw: 'ок отлично ok' },
  { emoji: '🕊', kw: 'голубь мир dove peace' },
  { emoji: '🤡', kw: 'клоун clown' },
  { emoji: '🥱', kw: 'зевает скучно yawn bored' },
  { emoji: '🥴', kw: 'пьяный головокружение woozy' },
  { emoji: '😍', kw: 'сердечки глаза влюблен love eyes' },
  { emoji: '🐳', kw: 'кит whale' },
  { emoji: '❤️‍🔥', kw: 'горящее сердце fire heart' },
  { emoji: '🌚', kw: 'луна мун moon' },
  { emoji: '🌭', kw: 'хотдог еда hotdog' },
  { emoji: '💯', kw: 'сто 100 сотка' },
  { emoji: '🤣', kw: 'ржу смех lol rofl' },
  { emoji: '⚡', kw: 'молния ток lightning' },
  { emoji: '🍌', kw: 'банан banana' },
  { emoji: '🏆', kw: 'кубок победа trophy' },
  { emoji: '💔', kw: 'разбитое сердце broken heart' },
  { emoji: '🤨', kw: 'подозрение бровь raised eyebrow' },
  { emoji: '😐', kw: 'покерфейс без эмоций neutral' },
  { emoji: '🍓', kw: 'клубника strawberry' },
  { emoji: '🍾', kw: 'шампанское праздник champagne' },
  { emoji: '💋', kw: 'поцелуй губы kiss' },
  { emoji: '🖕', kw: 'фак средний палец middle finger' },
  { emoji: '😈', kw: 'чертик дьявол devil' },
  { emoji: '😴', kw: 'сон спать sleep' },
  { emoji: '😭', kw: 'плач рыдаю cry sob' },
  { emoji: '🤓', kw: 'ботан очки nerd' },
  { emoji: '👻', kw: 'призрак ghost' },
  { emoji: '👨‍💻', kw: 'программист код технолог dev' },
  { emoji: '👀', kw: 'глаза смотрю eyes look' },
  { emoji: '🎃', kw: 'тыква хэллоуин pumpkin' },
  { emoji: '🙈', kw: 'обезьяна стыд monkey hide' },
  { emoji: '😇', kw: 'ангел нимб angel' },
  { emoji: '😨', kw: 'испуг страх fear' },
  { emoji: '🤝', kw: 'рукопожатие сделка handshake' },
  { emoji: '✍️', kw: 'пишу заметка write' },
  { emoji: '🤗', kw: 'обнимашки hug' },
  { emoji: '🫡', kw: 'честь салют salute' },
  { emoji: '🎅', kw: 'санта дед мороз santa' },
  { emoji: '🎄', kw: 'елка новый год christmas tree' },
  { emoji: '☃️', kw: 'снеговик зима snowman' },
  { emoji: '💅', kw: 'маникюр ногти nails' },
  { emoji: '🤪', kw: 'безумие сумасшедший crazy' },
  { emoji: '🗿', kw: 'моаи камень moai' },
  { emoji: '🆒', kw: 'круто cool' },
  { emoji: '💘', kw: 'стрела сердце cupid' },
  { emoji: '🙉', kw: 'не слышу monkey' },
  { emoji: '🦄', kw: 'единорог unicorn' },
  { emoji: '😘', kw: 'поцелуйчик kiss' },
  { emoji: '💊', kw: 'таблетка pill' },
  { emoji: '🙊', kw: 'молчу секрет monkey' },
  { emoji: '😎', kw: 'очки крутой cool sunglasses' },
  { emoji: '👾', kw: 'пришелец игра alien' },
  { emoji: '🤷‍♂️', kw: 'пожимаю плечами хз shrug' },
  { emoji: '😡', kw: 'ярость злой rage' },
  { emoji: '😂', kw: 'слезы смеха смех joy lol' },
];

let cachedReactionStickerCatalog: StickerCatalogResponse | null = null;

export interface ReactionPickTarget {
  emoji?: string | null;
  custom_emoji_id?: number | string | null;
}

export interface MessageContextMenuProps {
  x: number;
  y: number;
  msg: MessageRecord;
  isPinned?: boolean;
  availableReactions?: AvailableReactionRecord[];
  apiClient?: MirageApiClient | null;
  isSelfPremium?: boolean;
  showTranslateButton?: boolean;
  onClose: () => void;
  onReact: (target: ReactionPickTarget, isCurrentlyChosen: boolean) => void;
  onReply: (msg: MessageRecord) => void;
  onEdit?: (msg: MessageRecord) => void;
  onForward: (msg: MessageRecord) => void;
  onPin: (msg: MessageRecord, unpin: boolean) => void;
  onCopy: (msg: MessageRecord) => void;
  onTranslate?: (msg: MessageRecord) => void;
  onSelect: (msg: MessageRecord) => void;
  onOpenEditHistory?: (msg: MessageRecord) => void;
  onViewStickerPack?: (msg: MessageRecord) => void;
  onFaveSticker?: (msg: MessageRecord) => void;
  onSaveMedia?: (msg: MessageRecord) => void;
  onCopyImage?: (msg: MessageRecord) => void;
  onCopyLink?: (msg: MessageRecord) => void;
  canDelete?: boolean;
  onDelete: (msg: MessageRecord) => void;
}

export const MessageContextMenu: React.FC<MessageContextMenuProps> = ({
  x,
  y,
  msg,
  isPinned = false,
  availableReactions = [],
  apiClient = null,
  isSelfPremium = false,
  showTranslateButton = true,
  onClose,
  onReact,
  onReply,
  onEdit,
  onForward,
  onPin,
  onCopy,
  onTranslate,
  onSelect,
  onOpenEditHistory,
  onViewStickerPack,
  onFaveSticker,
  onSaveMedia,
  onCopyImage,
  onCopyLink,
  canDelete = true,
  onDelete,
}) => {
  const { showToast } = useToast();
  const { t } = useI18n();
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: x, top: y });
  const [expandedPicker, setExpandedPicker] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [quickFilter, setQuickFilter] = useState<string | null>(null);
  const [selectedPackTab, setSelectedPackTab] = useState<string>('all');
  const [hoveredEmojiId, setHoveredEmojiId] = useState<string | null>(null);
  const [visibleEmojiCount, setVisibleEmojiCount] = useState<number>(48);
  const [catalog, setCatalog] = useState<StickerCatalogResponse | null>(
    cachedReactionStickerCatalog
  );

  useEffect(() => {
    setExpandedPicker(false);
    setSearchQuery('');
    setQuickFilter(null);
    setSelectedPackTab('all');
    setHoveredEmojiId(null);
    setVisibleEmojiCount(48);
  }, [msg.message_id]);

  useEffect(() => {
    setVisibleEmojiCount(48);
    setHoveredEmojiId(null);
  }, [selectedPackTab, searchQuery, quickFilter]);

  useEffect(() => {
    if (!expandedPicker || !apiClient || catalog) return;
    let alive = true;
    apiClient
      .getStickerCatalog()
      .then((res) => {
        cachedReactionStickerCatalog = res;
        if (alive) setCatalog(res);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [expandedPicker, apiClient, catalog]);

  useLayoutEffect(() => {
    const updatePos = () => {
      const el = menuRef.current;
      if (!el) return;
      const w = el.offsetWidth || (expandedPicker ? 324 : 236);
      const h = el.offsetHeight || 320;
      const pad = 10;
      const desiredLeft = x + w > window.innerWidth - pad ? x - w : x;
      const desiredTop = y + h > window.innerHeight - pad ? y - h : y;
      const clampedLeft = Math.max(pad, Math.min(desiredLeft, window.innerWidth - w - pad));
      const clampedTop = Math.max(pad, Math.min(desiredTop, window.innerHeight - h - pad));
      setPos({ left: clampedLeft, top: clampedTop });
    };
    updatePos();
    window.addEventListener('resize', updatePos);
    return () => window.removeEventListener('resize', updatePos);
  }, [x, y, msg.message_id, expandedPicker]);

  useEffect(() => {
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (expandedPicker) {
          setExpandedPicker(false);
        } else {
          onClose();
        }
        return;
      }
      if (!expandedPicker && menuRef.current && (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End')) {
        const items = Array.from(menuRef.current.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'));
        if (items.length === 0) return;
        e.preventDefault();
        const curIdx = items.indexOf(document.activeElement as HTMLButtonElement);
        let nextIdx = 0;
        if (e.key === 'ArrowDown') {
          nextIdx = curIdx >= 0 ? (curIdx + 1) % items.length : 0;
        } else if (e.key === 'ArrowUp') {
          nextIdx = curIdx > 0 ? curIdx - 1 : items.length - 1;
        } else if (e.key === 'End') {
          nextIdx = items.length - 1;
        }
        items[nextIdx]?.focus();
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [onClose, expandedPicker]);

  const standardReactions = useMemo(() => {
    const seen = new Set<string>();
    const list: Array<{ emoji: string; kw: string; premium?: boolean }> = [];
    for (const r of availableReactions) {
      if (r.inactive) continue;
      const norm = r.emoji.replace(/\uFE0F/g, '');
      if (!norm || seen.has(norm)) continue;
      seen.add(norm);
      const fallback = FULL_TELEGRAM_REACTIONS.find((f) => f.emoji.replace(/\uFE0F/g, '') === norm);
      list.push({
        emoji: r.emoji,
        kw: `${r.title || ''} ${fallback?.kw || ''}`.toLowerCase(),
        premium: Boolean(r.premium),
      });
    }
    for (const f of FULL_TELEGRAM_REACTIONS) {
      const norm = f.emoji.replace(/\uFE0F/g, '');
      if (seen.has(norm)) continue;
      seen.add(norm);
      list.push({ emoji: f.emoji, kw: f.kw.toLowerCase(), premium: false });
    }
    return list;
  }, [availableReactions]);

  const emojiPacks = useMemo(() => {
    const custom = catalog?.custom_emojis ?? [];
    const groups = new Map<string, StickerItem[]>();
    for (const ce of custom) {
      const key = ce.pack_title?.trim() || 'Премиум эмодзи';
      const arr = groups.get(key) || [];
      arr.push(ce);
      groups.set(key, arr);
    }
    return Array.from(groups.entries()).map(([title, items]) => ({ title, items }));
  }, [catalog]);

  const qNorm = searchQuery.trim().toLowerCase();

  const filteredStandard = useMemo(() => {
    if (selectedPackTab !== 'all' && !qNorm) return [];
    let items = standardReactions;
    if (quickFilter) {
      const qf = quickFilter.replace(/\uFE0F/g, '');
      items = items.filter((it) => it.emoji.replace(/\uFE0F/g, '') === qf || it.kw.includes(quickFilter));
    }
    if (qNorm) {
      items = items.filter(
        (it) => it.emoji.includes(qNorm) || it.kw.includes(qNorm)
      );
    }
    return items;
  }, [standardReactions, selectedPackTab, qNorm, quickFilter]);

  const filteredCustomEmojis = useMemo(() => {
    let source: StickerItem[] = [];
    if (selectedPackTab === 'all') {
      source = catalog?.custom_emojis ?? [];
    } else {
      source = emojiPacks.find((p) => p.title === selectedPackTab)?.items ?? [];
    }
    if (quickFilter) {
      const qf = quickFilter.replace(/\uFE0F/g, '');
      source = source.filter((ce) => ce.emoji.replace(/\uFE0F/g, '') === qf);
    }
    if (qNorm) {
      source = source.filter(
        (ce) =>
          ce.emoji.includes(qNorm) ||
          (ce.pack_title || '').toLowerCase().includes(qNorm)
      );
    }
    return source.slice(0, 120);
  }, [catalog, emojiPacks, selectedPackTab, qNorm, quickFilter]);

  const isEmojiChosen = (emoji: string): boolean => {
    const norm = emoji.replace(/\uFE0F/g, '');
    return Boolean(
      msg.reactions?.some(
        (r) => !r.custom_emoji_id && r.emoji.replace(/\uFE0F/g, '') === norm && r.chosen
      )
    );
  };

  const isCustomEmojiChosen = (docId: string): boolean =>
    Boolean(
      msg.reactions?.some(
        (r) =>
          (r.custom_emoji_id_str || (r.custom_emoji_id ? String(r.custom_emoji_id) : null)) === docId &&
          r.chosen
      )
    );

  const isSticker = msg.media_kind === 'sticker';
  const isPhoto = msg.media_kind === 'photo';
  const hasMedia = Boolean(msg.has_media && msg.media_kind);
  const canEdit = Boolean(
    msg.is_outgoing &&
      !msg.is_deleted &&
      !isSticker &&
      msg.media_kind !== 'voice' &&
      msg.media_kind !== 'video_note' &&
      (msg.text.trim().length > 0 || hasMedia) &&
      onEdit
  );
  const hasText = Boolean(!isSticker && msg.text && msg.text.trim().length > 0);

  const menuNode = (
    <div
      ref={menuRef}
      className={`lg-context-menu ${expandedPicker ? 'is-expanded-reactions' : ''}`}
      role="menu"
      aria-label="Действия с сообщением"
      style={{ left: pos.left, top: pos.top }}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      <div className="ios-reaction-bar">
        {QUICK_REACTIONS.map((emoji) => {
          const isChosen = isEmojiChosen(emoji);
          return (
            <button
              key={emoji}
              type="button"
              className={`ios-reaction-quick-btn ${isChosen ? 'active' : ''}`}
              onClick={() => {
                onReact({ emoji }, isChosen);
                onClose();
              }}
              title={isChosen ? `Убрать ${emoji}` : `Реакция ${emoji}`}
            >
              <AppleEmoji emoji={emoji} size={20} />
            </button>
          );
        })}
        <button
          type="button"
          className={`ios-reaction-expand-btn ${expandedPicker ? 'active' : ''}`}
          onClick={() => setExpandedPicker((v) => !v)}
          title={expandedPicker ? 'Свернуть реакции' : 'Все реакции и премиум-эмодзи'}
          aria-label="Все реакции"
        >
          <IconChevronDown size={15} />
        </button>
      </div>

      {expandedPicker ? (
        <div className="ios-reaction-picker-wrap">
          <div className="ios-reaction-pack-tabs">
            <button
              type="button"
              className={`ios-reaction-pack-tab ${selectedPackTab === 'all' ? 'active' : ''}`}
              onClick={() => setSelectedPackTab('all')}
              title="Все реакции"
            >
              <IconClock size={15} />
            </button>
            {emojiPacks.map((pack) => {
              const first = pack.items[0];
              const docId = first.document_id_str || String(first.document_id);
              const thumbSrc = apiClient ? apiClient.getDocumentThumbUrl(docId) : null;
              const src = apiClient ? apiClient.getDocumentUrl(docId) : null;
              return (
                <button
                  key={pack.title}
                  type="button"
                  className={`ios-reaction-pack-tab ${selectedPackTab === pack.title ? 'active' : ''}`}
                  onClick={() => setSelectedPackTab(pack.title)}
                  title={pack.title}
                >
                  {thumbSrc || src ? (
                    <CachedImg
                      src={thumbSrc || src}
                      alt={first.emoji || '✨'}
                      style={{ width: 20, height: 20, objectFit: 'contain' }}
                      negativeOn404
                    />
                  ) : (
                    <AppleEmoji emoji={first.emoji || '✨'} size={16} />
                  )}
                </button>
              );
            })}
          </div>

          <div className="ios-reaction-search-row">
            <div className="ios-reaction-search-box">
              <IconSearch size={13} />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Поиск"
                autoFocus
              />
            </div>
            {(['❤️', '👍', '👎', '🎉', '😂'] as const).map((qf) => (
              <button
                key={qf}
                type="button"
                className={`ios-reaction-filter-btn ${quickFilter === qf ? 'active' : ''}`}
                onClick={() => setQuickFilter((cur) => (cur === qf ? null : qf))}
                title={`Фильтр ${qf}`}
              >
                <AppleEmoji emoji={qf} size={14} />
              </button>
            ))}
          </div>

          <div
            className="ios-reaction-picker-grid ios-scroll"
            onScroll={(e) => {
              const el = e.currentTarget;
              if (
                el.scrollHeight - el.scrollTop - el.clientHeight < 140 &&
                visibleEmojiCount < filteredCustomEmojis.length
              ) {
                setVisibleEmojiCount((c) => Math.min(filteredCustomEmojis.length, c + 48));
              }
            }}
          >
            {filteredStandard.map((item) => {
              const chosen = isEmojiChosen(item.emoji);
              return (
                <button
                  key={`std_${item.emoji}`}
                  type="button"
                  className={`ios-reaction-grid-cell ${chosen ? 'active' : ''}`}
                  onClick={() => {
                    if (item.premium && !isSelfPremium) {
                      showToast('Для этой реакции нужен Telegram Premium', 'info');
                      return;
                    }
                    onReact({ emoji: item.emoji }, chosen);
                    onClose();
                  }}
                  title={item.emoji}
                >
                  <AppleEmoji emoji={item.emoji} size={22} />
                  {item.premium && !isSelfPremium && (
                    <span className="ios-reaction-lock-badge">
                      <IconLock size={9} />
                    </span>
                  )}
                </button>
              );
            })}

            {filteredCustomEmojis.slice(0, visibleEmojiCount).map((ce) => {
              const docId = ce.document_id_str || String(ce.document_id);
              const chosen = isCustomEmojiChosen(docId);
              const src = apiClient ? apiClient.getDocumentUrl(docId) : null;
              const thumb = apiClient ? apiClient.getDocumentThumbUrl(docId) : null;
              const isCellHovered = hoveredEmojiId === docId;
              return (
                <button
                  key={`ce_${docId}`}
                  type="button"
                  className={`ios-reaction-grid-cell ${chosen ? 'active' : ''} ${!isSelfPremium ? 'is-locked' : ''}`}
                  onMouseEnter={() => setHoveredEmojiId(docId)}
                  onMouseLeave={() => setHoveredEmojiId((cur) => (cur === docId ? null : cur))}
                  onClick={() => {
                    if (!isSelfPremium) {
                      showToast('Премиум-эмодзи доступны только с Telegram Premium', 'info');
                      return;
                    }
                    onReact({ emoji: ce.emoji || null, custom_emoji_id: docId }, chosen);
                    onClose();
                  }}
                  title={`${ce.emoji || ''} · ${ce.pack_title || 'Премиум-эмодзи'}`}
                >
                  {isCellHovered && src ? (
                    <StickerPlayer
                      src={src}
                      fallbackSrc={thumb}
                      format="auto"
                      emoji={ce.emoji || '✨'}
                      size={26}
                      playMode="loop"
                    />
                  ) : thumb || src ? (
                    <CachedImg
                      src={thumb || src}
                      alt={ce.emoji || '✨'}
                      style={{ width: 24, height: 24, objectFit: 'contain' }}
                      negativeOn404
                    />
                  ) : (
                    <AppleEmoji emoji={ce.emoji || '✨'} size={22} />
                  )}
                  {!isSelfPremium && (
                    <span className="ios-reaction-lock-badge">
                      <IconLock size={9} />
                    </span>
                  )}
                </button>
              );
            })}

            {filteredStandard.length === 0 && filteredCustomEmojis.length === 0 && (
              <div className="ios-reaction-picker-empty">Ничего не найдено</div>
            )}
          </div>
        </div>
      ) : (
        <>
          <div className="ios-context-divider" />

          <button
            type="button"
            role="menuitem"
            className="ios-context-item"
            onClick={() => {
              onReply(msg);
              onClose();
            }}
          >
            <IconReply size={14} />
            <span>{t('ctx_reply')}</span>
          </button>

          {canEdit && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onEdit?.(msg);
                onClose();
              }}
            >
              <IconEdit size={14} />
              <span>{t('ctx_edit')}</span>
            </button>
          )}

          <button
            type="button"
            role="menuitem"
            className="ios-context-item"
            onClick={() => {
              onForward(msg);
              onClose();
            }}
          >
            <IconForward size={14} />
            <span>{t('ctx_forward')}</span>
          </button>

          <button
            type="button"
            role="menuitem"
            className="ios-context-item"
            onClick={() => {
              onPin(msg, isPinned);
              onClose();
            }}
          >
            <IconPin size={14} />
            <span>{isPinned ? t('ctx_unpin') : t('ctx_pin')}</span>
          </button>

          {isSticker && onViewStickerPack && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onViewStickerPack(msg);
                onClose();
              }}
            >
              <IconSmile size={14} />
              <span>Посмотреть набор</span>
            </button>
          )}

          {isSticker && onFaveSticker && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onFaveSticker(msg);
                onClose();
              }}
            >
              <IconSparkles size={14} />
              <span>Добавить в избранные</span>
            </button>
          )}

          {hasMedia && onSaveMedia && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onSaveMedia(msg);
                onClose();
              }}
            >
              <IconDownload size={14} />
              <span>Сохранить как…</span>
            </button>
          )}

          {isPhoto && onCopyImage && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onCopyImage(msg);
                onClose();
              }}
            >
              <IconCopy size={14} />
              <span>Копировать изображение</span>
            </button>
          )}

          {onCopyLink && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onCopyLink(msg);
                onClose();
              }}
            >
              <IconCopy size={14} />
              <span>Копировать ссылку</span>
            </button>
          )}

          {hasText && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onCopy(msg);
                onClose();
              }}
            >
              <IconCopy size={14} />
              <span>{t('ctx_copy')}</span>
            </button>
          )}

          {showTranslateButton && hasText && onTranslate && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onTranslate(msg);
                onClose();
              }}
            >
              <IconTranslate size={14} />
              <span>{t('ctx_translate')}</span>
            </button>
          )}

          {msg.edited_at && onOpenEditHistory && (
            <button
              type="button"
              role="menuitem"
              className="ios-context-item"
              onClick={() => {
                onOpenEditHistory(msg);
                onClose();
              }}
            >
              <IconEdit size={14} />
              <span>{t('ctx_edit_history')}</span>
            </button>
          )}

          <button
            type="button"
            role="menuitem"
            className="ios-context-item"
            onClick={() => {
              onSelect(msg);
              onClose();
            }}
          >
            <IconCheckSquare size={14} />
            <span>{t('ctx_select')}</span>
          </button>

          {canDelete && !msg.is_deleted && (
            <>
              <div className="ios-context-divider" />

              <button
                type="button"
                role="menuitem"
                className="ios-context-item danger"
                onClick={() => {
                  onDelete(msg);
                  onClose();
                }}
              >
                <IconTrash size={14} />
                <span>{t('ctx_delete')}</span>
              </button>
            </>
          )}
        </>
      )}
    </div>
  );

  return typeof document !== 'undefined' ? createPortal(menuNode, document.body) : menuNode;
};
