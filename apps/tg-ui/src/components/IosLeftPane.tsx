import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
  AccountProfile,
  AccountSlot,
  CallLogRecord,
  ChatFolderRecord,
  ChatRecord,
  ContactRecord,
  DaemonStatus,
  SearchHit,
} from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { GlassSwitch } from './LiquidPrimitives';
import { AccountMenuPopover } from './AccountMenuPopover';
import { Avatar } from './Avatar';
import { CachedImg } from './CachedImg';
import { CustomScrollbar } from './CustomScrollbar';
import { StickerPlayer } from './StickerPlayer';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { useToast } from './LiquidToast';
import { getCurrentUiLocale, useI18n } from '../utils/i18n';
import { computeLivePresence, usePresenceClock } from '../utils/presenceStatus';
import { markScrollActivity } from '../utils/scrollActivity';
import { getDraftForChat, useChatDraft, useChatTypingLabel } from '../utils/uiStores';
import {
  IconAllChats,
  IconArchive,
  IconBell,
  IconBellOff,
  IconBookmark,
  IconBot,
  IconBroadcast,
  IconChat,
  IconCheck,
  IconChevronDown,
  IconChevronLeft,
  IconChevronRight,
  IconChevronUp,
  IconClose,
  IconContacts,
  IconDoubleCheck,
  IconEdit,
  IconFolder,
  IconGhost,
  IconGlobe,
  IconLock,
  IconMenu,
  IconMic,
  IconMoon,
  IconPalette,
  IconPhone,
  IconPin,
  IconPlus,
  IconQr,
  IconSearch,
  IconSettings,
  IconShield,
  IconSliders,
  IconTrash,
  IconUsers,
  IconVerifiedBadge,
  IconVideo,
} from './Icons';

interface IosLeftPaneProps {
  activeDockTab: 'contacts' | 'calls' | 'chats' | 'settings';
  onSelectDockTab: (tab: 'contacts' | 'calls' | 'chats' | 'settings') => void;
  chats: ChatRecord[];
  selectedChatId: number | null;
  onSelectChat: (chatId: number) => void;
  folders: ChatFolderRecord[];
  selectedFolderId: number | null;
  onSelectFolder: (folderId: number | null) => void;
  unreadTotal: number;
  activeAccount: AccountSlot | null;
  accounts: AccountSlot[];
  onSwitchAccount: (id: string) => void;
  profile: AccountProfile | null;
  apiClient: MirageApiClient | null;
  status?: DaemonStatus | null;
  avatarRefreshKey?: number;
  onOpenQrModal: () => void;
  onOpenInspector: () => void;
  onOpenChatInspector?: (chatId: number) => void;
  onOpenSavedMessages: () => void;
  onOpenContactsModal?: () => void;
  onOpenCallsModal?: () => void;
  onStartCall?: (peerId: number, peerTitle: string, isVideo?: boolean) => void;
  onChatUpdated?: (chat: ChatRecord) => void;
  onArchiveChat?: (chatId: number, archived: boolean) => void;
  onLeaveChat?: (chatId: number, title: string, isChannel: boolean) => void;
  onBlockPeer?: (chatId: number, title: string) => void;
  onSelectSettingsSection: (section: string) => void;
  activeSettingsSection: string;
  currentAccent: string;
  onAccentChange: (accent: string) => void;
  themeMode?: 'oled' | 'night' | string;
  onToggleThemeMode?: () => void;
  ghostModeActive: boolean;
  onToggleGhostMode: () => void;
  onTrimRam: () => void;
  onSearchSelect?: (chatId: number, messageId: number) => void;
  onLock?: () => void;
  onAccountsChanged?: () => void;
  onMarkAllRead?: () => void;
  onForceMarkChatRead?: (chatId: number) => void;
  onOpenExternalPeer?: (peer: ChatRecord, targetMessageId?: number) => void;
  hideAllChatsFolder?: boolean;
  hideFolderBadges?: boolean;
  showFolderTags?: boolean;
  onClearDraft?: (chatId: number) => void;
  hasProxy?: boolean;
}

const LEFT_PANE_WIDTH_KEY = 'mirage_left_pane_w_v1';
const RECENT_SEARCH_PEERS_KEY = 'mirage_recent_search_peers_v1';

interface RecentSearchPeer {
  chat_id: number;
  title: string;
  username?: string | null;
  chat_type: string;
  photo_id?: number | null;
  photo_id_str?: string | null;
  avatar_stripped_thumb?: string | null;
  is_verified?: boolean;
  visited_at: number;
}

function readRecentSearchPeers(): RecentSearchPeer[] {
  try {
    const raw = localStorage.getItem(RECENT_SEARCH_PEERS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as RecentSearchPeer[]).slice(0, 20) : [];
  } catch {
    return [];
  }
}

const COMPACT_PANE_WIDTH = 72;

function readSavedPaneWidth(): number {
  try {
    const raw = localStorage.getItem(LEFT_PANE_WIDTH_KEY);
    if (raw) {
      const n = Number(raw);
      if (Number.isFinite(n) && n === COMPACT_PANE_WIDTH) return COMPACT_PANE_WIDTH;
      if (Number.isFinite(n) && n >= 240 && n <= 540) return n;
    }
  } catch {
    // ignore
  }
  return 304;
}

function formatChatTime(ts?: number | null): string {
  if (!ts) return '';
  const locale = getCurrentUiLocale();
  const d = new Date(ts * 1000);
  const now = new Date();
  if (d.toDateString() === now.toDateString()) {
    return d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
  }
  const diffDays = Math.floor((now.getTime() - d.getTime()) / 86400000);
  if (diffDays >= 0 && diffDays < 7) {
    return d.toLocaleDateString(locale, { weekday: 'short' });
  }
  return d.toLocaleDateString(locale, { day: '2-digit', month: '2-digit', year: '2-digit' });
}

function formatCallDuration(secs?: number | null): string {
  if (!secs || secs <= 0) return '';
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return m > 0 ? `${m} мин ${s} с` : `${s} с`;
}

function pickFolderIcon(f: ChatFolderRecord): React.ReactNode {
  const titleLower = f.title.toLowerCase();
  if (f.include_bots || titleLower.includes('бот') || titleLower.includes('bot')) {
    return <IconBot size={21} />;
  }
  if (f.include_channels && !f.include_groups && !f.include_private) {
    return <IconBroadcast size={21} />;
  }
  if (f.include_groups && !f.include_channels && !f.include_private) {
    return <IconUsers size={21} />;
  }
  if (f.include_private && !f.include_channels && !f.include_groups) {
    return <IconChat size={21} />;
  }
  return <IconFolder size={21} />;
}

function formatParticipantsShort(count?: number | null, chatType?: string): string | null {
  if (!count || count <= 0) return null;
  const formatted =
    count >= 1_000_000
      ? `${(count / 1_000_000).toFixed(1).replace(/\.0$/, '')}M`
      : count >= 1_000
        ? `${(count / 1_000).toFixed(1).replace(/\.0$/, '')}K`
        : String(count);
  return chatType === 'channel' ? `${formatted} подписчиков` : `${formatted} участников`;
}

function renderHighlightedSnippet(text: string, query: string): React.ReactNode {
  const q = query.trim();
  if (!q) return text;
  const idx = text.toLowerCase().indexOf(q.toLowerCase());
  if (idx < 0) return text;
  const start = Math.max(0, idx - 24);
  const slice = start > 0 ? `…${text.slice(start)}` : text;
  const relIdx = slice.toLowerCase().indexOf(q.toLowerCase());
  if (relIdx < 0) return slice;
  return (
    <>
      {slice.slice(0, relIdx)}
      <mark className="td-search-highlight">{slice.slice(relIdx, relIdx + q.length)}</mark>
      {slice.slice(relIdx + q.length)}
    </>
  );
}

type SearchFlatRow =
  | { kind: 'header'; key: string; title: string; rightText?: string }
  | { kind: 'flood'; key: string; secs: number }
  | { kind: 'peer'; key: string; peer: ChatRecord; isGlobal: boolean }
  | { kind: 'show_more'; key: string; remaining: number; expanded: boolean }
  | { kind: 'message'; key: string; hit: SearchHit; parentChat?: ChatRecord };

interface SearchResultItemProps {
  row: SearchFlatRow;
  query: string;
  isSelected: boolean;
  savedMessagesId?: number;
  apiClient: MirageApiClient | null;
  avatarRefreshKey: number;
  onSelectPeer: (peer: ChatRecord, isGlobal: boolean) => void;
  onSelectMessage: (hit: SearchHit) => void;
  onToggleExpandGlobal: () => void;
}

const SearchResultItem = React.memo<SearchResultItemProps>(({
  row,
  query,
  isSelected,
  savedMessagesId,
  apiClient,
  avatarRefreshKey,
  onSelectPeer,
  onSelectMessage,
  onToggleExpandGlobal,
}) => {
  if (row.kind === 'header') {
    return (
      <div className="td-section-caption td-search-sec-header">
        <span>{row.title}</span>
        {row.rightText && <span className="td-search-sec-sub">{row.rightText}</span>}
      </div>
    );
  }
  if (row.kind === 'flood') {
    return (
      <div className="td-search-flood-banner">
        Слишком частые запросы, пауза {row.secs} с
      </div>
    );
  }
  if (row.kind === 'show_more') {
    return (
      <button
        type="button"
        className="td-search-show-more-btn"
        onClick={onToggleExpandGlobal}
      >
        {row.expanded ? 'Свернуть' : `Показать больше (${row.remaining})`}
      </button>
    );
  }
  if (row.kind === 'peer') {
    const { peer, isGlobal } = row;
    const isSaved = peer.chat_id === savedMessagesId;
    const subsLabel = formatParticipantsShort(peer.participants_count, peer.chat_type);
    const subParts: string[] = [];
    if (peer.username) subParts.push(`@${peer.username}`);
    if (isGlobal && subsLabel) subParts.push(subsLabel);
    const subText =
      subParts.length > 0
        ? subParts.join(' · ')
        : peer.last_message_preview ||
          (peer.chat_type === 'channel'
            ? 'Публичный канал'
            : peer.chat_type === 'supergroup'
              ? 'Группа'
              : 'Пользователь');
    return (
      <div
        className={`td-chat-row ${isSelected ? 'active' : ''}`}
        onClick={() => onSelectPeer(peer, isGlobal)}
      >
        <Avatar
          src={apiClient?.getChatAvatarUrl(peer.chat_id, peer.photo_id_str ?? peer.photo_id, 'small')}
          placeholderThumb={peer.avatar_stripped_thumb}
          idSeed={peer.chat_id}
          title={isSaved ? 'Избранное' : peer.title}
          size={42}
          isSaved={isSaved}
          isOnline={!isGlobal && peer.chat_type === 'private' && Boolean(peer.is_online)}
          refreshKey={avatarRefreshKey}
        />
        <div className="td-chat-meta">
          <div className="td-chat-title">
            <span className="td-chat-title-text">
              {isSaved ? 'Избранное' : renderTextWithAppleEmojis(peer.title, 15, `sr_${peer.chat_id}`)}
            </span>
            {peer.is_verified && <IconVerifiedBadge size={13} />}
          </div>
          <div className="td-chat-preview">{subText}</div>
        </div>
      </div>
    );
  }

  const { hit, parentChat } = row;
  const title = parentChat?.title || hit.chat_title || (hit.chat_username ? `@${hit.chat_username}` : `Чат ${hit.chat_id}`);
  return (
    <div
      className="td-chat-row"
      onClick={() => onSelectMessage(hit)}
    >
      <Avatar
        src={apiClient?.getChatAvatarUrl(
          hit.chat_id,
          parentChat?.photo_id_str ?? parentChat?.photo_id,
          'small'
        )}
        placeholderThumb={parentChat?.avatar_stripped_thumb}
        idSeed={hit.chat_id}
        title={title}
        size={40}
        refreshKey={avatarRefreshKey}
      />
      <div className="td-chat-meta">
        <div className="td-chat-meta-top">
          <span className="td-chat-title">
            <span className="td-chat-title-text">{title}</span>
          </span>
          {hit.is_deleted && <span className="ios-badge-deleted">Удалено</span>}
          {!hit.is_deleted && hit.is_global && <span className="td-search-global-tag">Пост</span>}
        </div>
        <div className="td-chat-preview">{renderHighlightedSnippet(hit.snippet, query)}</div>
      </div>
    </div>
  );
});

const EMPTY_FOLDER_TAGS: string[] = [];

function chatMatchesFolder(c: ChatRecord, f: ChatFolderRecord): boolean {
  const ct = String(c.chat_type || '').toLowerCase();
  if (f.excluded_chat_ids.includes(c.chat_id)) return false;
  // Official tdesktop rule: explicitly included peers ALWAYS match the folder
  // even if archived, muted, or read!
  if (f.included_chat_ids.includes(c.chat_id)) return true;
  if (f.exclude_archived && c.is_archived) return false;
  if (f.exclude_muted && c.is_muted) return false;
  if (f.exclude_read && c.unread_count <= 0) return false;

  if (ct === 'private') {
    if (c.is_bot) return Boolean(f.include_bots);
    if (f.include_contacts || f.include_non_contacts) {
      return (
        (Boolean(c.is_contact) && Boolean(f.include_contacts)) ||
        (!c.is_contact && Boolean(f.include_non_contacts))
      );
    }
    return Boolean(f.include_private);
  }
  if (ct === 'group' || ct === 'supergroup') return Boolean(f.include_groups);
  if (ct === 'channel') return Boolean(f.include_channels);
  return false;
}

interface ChatListRowProps {
  chat: ChatRecord;
  isSelected: boolean;
  isSaved: boolean;
  isOnline: boolean;
  avatarUrl?: string;
  emojiStatusUrl?: string | null;
  emojiStatusThumbUrl?: string | null;
  folderTags?: string[];
  avatarRefreshKey: number;
  onSelectChat: (chatId: number) => void;
  onContextMenuChat: (x: number, y: number, chat: ChatRecord) => void;
}

const RowAvatarWithPresence = React.memo<{
  chat: ChatRecord;
  isSaved: boolean;
  isOnline: boolean;
  avatarUrl?: string;
  avatarRefreshKey: number;
}>(({ chat, isSaved, isOnline, avatarUrl, avatarRefreshKey }) => (
  <Avatar
    src={avatarUrl}
    placeholderThumb={chat.avatar_stripped_thumb}
    idSeed={chat.chat_id}
    title={isSaved ? 'Избранное' : chat.title}
    size={46}
    isSaved={isSaved}
    isOnline={isOnline}
    refreshKey={avatarRefreshKey}
  />
));

const ChatListRow = React.memo<ChatListRowProps>(({
  chat,
  isSelected,
  isSaved,
  isOnline,
  avatarUrl,
  emojiStatusUrl,
  emojiStatusThumbUrl,
  folderTags = [],
  avatarRefreshKey,
  onSelectChat,
  onContextMenuChat,
}) => {
  const typingText = useChatTypingLabel(chat.chat_id);
  const draftText = useChatDraft(chat.chat_id);
  const isMuted = Boolean(chat.is_muted);
  const ct = String(chat.chat_type || '').toLowerCase();
  const isGroup = ct === 'group' || ct === 'supergroup';
  const isReadByPeer =
    isSaved ||
    (chat.read_outbox_max_id != null &&
      chat.last_message_id != null &&
      chat.last_message_id <= chat.read_outbox_max_id);
  const showSenderPrefix =
    !typingText &&
    !draftText &&
    isGroup &&
    !chat.last_message_outgoing &&
    Boolean(chat.last_message_sender);

  return (
    <div
      className={`td-chat-row ${isSelected ? 'active' : ''}`}
      onClick={() => onSelectChat(chat.chat_id)}
      onContextMenu={(e) => {
        e.preventDefault();
        onContextMenuChat(e.clientX, e.clientY, chat);
      }}
    >
      <RowAvatarWithPresence
        chat={chat}
        isSaved={isSaved}
        isOnline={isOnline}
        avatarUrl={avatarUrl}
        avatarRefreshKey={avatarRefreshKey}
      />

      <div className="td-chat-meta">
        <div className="td-chat-meta-top">
          <div className="td-chat-title">
            {isGroup && (
              <span className="td-chat-type-ico">
                <IconUsers size={12} />
              </span>
            )}
            {ct === 'channel' && (
              <span className="td-chat-type-ico">
                <IconBroadcast size={12} />
              </span>
            )}
            <span className="td-chat-title-text">
              {isSaved ? 'Избранное' : renderTextWithAppleEmojis(chat.title, 15, `ct_${chat.chat_id}`)}
            </span>
            {!isSaved && chat.is_verified && (
              <span className="td-chat-verified-ico" title="Подтверждённый аккаунт">
                <IconVerifiedBadge size={14} />
              </span>
            )}
            {!isSaved && (emojiStatusThumbUrl || emojiStatusUrl) && (
              <span className="td-chat-emoji-status">
                <CachedImg
                  src={emojiStatusThumbUrl || emojiStatusUrl}
                  alt=""
                  style={{ width: 15, height: 15, objectFit: 'contain', display: 'block' }}
                />
              </span>
            )}
            {!isSaved && isMuted && (
              <span className="td-chat-muted-ico">
                <IconBellOff size={11} />
              </span>
            )}
          </div>
          <span className="td-chat-time">
            {chat.last_message_outgoing && !draftText && (
              <span className="td-chat-out-check">
                {isReadByPeer ? <IconDoubleCheck size={12} /> : <IconCheck size={12} />}
              </span>
            )}
            {formatChatTime(chat.last_message_date || chat.updated_at)}
          </span>
        </div>

        <div className="td-chat-preview-row">
          {typingText ? (
            <span className="td-chat-preview is-typing">
              <span>{typingText}</span>
              <span className="td-typing-dots" aria-hidden="true">
                <i />
                <i />
                <i />
              </span>
            </span>
          ) : draftText ? (
            <span className="td-chat-preview">
              <span className="td-chat-draft-prefix">Черновик: </span>
              <span>{draftText}</span>
            </span>
          ) : (
            <span className="td-chat-preview">
              {showSenderPrefix && (
                <span className="td-chat-sender-prefix">{chat.last_message_sender}: </span>
              )}
              {chat.last_message_preview
                ? renderTextWithAppleEmojis(chat.last_message_preview, 14, `cp_${chat.chat_id}`)
                : chat.username
                  ? `@${chat.username}`
                  : 'Нет сообщений'}
            </span>
          )}
          <span className="td-chat-badges">
            {chat.is_pinned && chat.unread_count <= 0 && <IconPin size={12} />}
            {chat.unread_count > 0 && (
              <span className={`ios-unread-badge${isMuted ? ' muted' : ''}`}>
                {chat.unread_count > 999 ? '999+' : chat.unread_count}
              </span>
            )}
          </span>
        </div>
        {folderTags.length > 0 && (
          <div className="td-chat-folder-tags">
            {folderTags.slice(0, 2).map((tag) => (
              <span key={tag} className="td-chat-folder-pill">
                {tag}
              </span>
            ))}
          </div>
        )}
      </div>
    </div>
  );
});

interface VirtualizedChatListProps {
  visibleChats: ChatRecord[];
  scrollElementRef: React.RefObject<HTMLDivElement | null>;
  selectedChatId: number | null;
  savedMessagesChatId?: number | null;
  apiClient: MirageApiClient | null;
  showFolderTags: boolean;
  hasActiveFolder: boolean;
  folderTagsByChatId: Map<number, string[]>;
  avatarRefreshKey: number;
  onSelectChat: (chatId: number) => void;
  onContextMenuChat: (x: number, y: number, chat: ChatRecord) => void;
}

const VirtualizedChatList = React.memo<VirtualizedChatListProps>(({
  visibleChats,
  scrollElementRef,
  selectedChatId,
  savedMessagesChatId = null,
  apiClient,
  showFolderTags,
  hasActiveFolder,
  folderTagsByChatId,
  avatarRefreshKey,
  onSelectChat,
  onContextMenuChat,
}) => {
  const nowSec = usePresenceClock(30000);

  const estimateChatRowSize = useCallback(
    (index: number) => {
      const c = visibleChats[index];
      const hasTags =
        showFolderTags &&
        !hasActiveFolder &&
        Boolean(c && (folderTagsByChatId.get(c.chat_id)?.length ?? 0) > 0);
      return hasTags ? 78 : 62;
    },
    [visibleChats, showFolderTags, hasActiveFolder, folderTagsByChatId]
  );

  const getChatRowKey = useCallback(
    (index: number) => visibleChats[index]?.chat_id ?? index,
    [visibleChats]
  );

  const chatListVirtualizer = useVirtualizer({
    count: visibleChats.length,
    getScrollElement: () => scrollElementRef.current,
    estimateSize: estimateChatRowSize,
    getItemKey: getChatRowKey,
    overscan: 5,
  });

  useEffect(() => {
    chatListVirtualizer.measure();
  }, [chatListVirtualizer, showFolderTags, hasActiveFolder]);

  return (
    <div
      style={{
        height: chatListVirtualizer.getTotalSize(),
        position: 'relative',
        width: '100%',
      }}
    >
      {chatListVirtualizer.getVirtualItems().map((vRow) => {
        const chat = visibleChats[vRow.index];
        if (!chat) return null;
        const isSavedChatRow = chat.chat_id === savedMessagesChatId;
        const emojiDoc =
          isSavedChatRow || (chat.chat_type === 'private' && !chat.is_premium)
            ? null
            : chat.emoji_status_doc_id_str || null;
        const rowFolderTags =
          showFolderTags && !hasActiveFolder
            ? folderTagsByChatId.get(chat.chat_id) ?? EMPTY_FOLDER_TAGS
            : EMPTY_FOLDER_TAGS;
        const livePresence = computeLivePresence(chat, nowSec, savedMessagesChatId);
        return (
          <div
            key={vRow.key}
            data-index={vRow.index}
            style={{
              position: 'absolute',
              top: 0,
              left: 0,
              width: '100%',
              height: `${vRow.size}px`,
              transform: `translateY(${vRow.start}px)`,
            }}
          >
            <ChatListRow
              chat={chat}
              isSelected={selectedChatId === chat.chat_id}
              isSaved={isSavedChatRow}
              isOnline={livePresence.isOnline}
              avatarUrl={apiClient?.getChatAvatarUrl(
                chat.chat_id,
                chat.photo_id_str ?? chat.photo_id,
                'small'
              )}
              emojiStatusUrl={
                apiClient && emojiDoc ? apiClient.getDocumentUrl(emojiDoc) : null
              }
              emojiStatusThumbUrl={
                apiClient && emojiDoc ? apiClient.getDocumentThumbUrl(emojiDoc) : null
              }
              folderTags={rowFolderTags}
              avatarRefreshKey={avatarRefreshKey}
              onSelectChat={onSelectChat}
              onContextMenuChat={onContextMenuChat}
            />
          </div>
        );
      })}
    </div>
  );
});

const IosLeftPaneInner: React.FC<IosLeftPaneProps> = ({
  activeDockTab,
  onSelectDockTab,
  chats,
  selectedChatId,
  onSelectChat,
  folders,
  selectedFolderId,
  onSelectFolder,
  unreadTotal,
  activeAccount,
  accounts,
  onSwitchAccount,
  profile,
  apiClient,
  status,
  avatarRefreshKey = 0,
  onOpenQrModal,
  onOpenInspector,
  onOpenChatInspector,
  onOpenSavedMessages,
  onOpenContactsModal,
  onOpenCallsModal,
  onStartCall,
  onChatUpdated,
  onArchiveChat,
  onLeaveChat,
  onBlockPeer,
  onSelectSettingsSection,
  activeSettingsSection,
  themeMode = 'oled',
  onToggleThemeMode,
  ghostModeActive,
  onToggleGhostMode,
  onTrimRam: _onTrimRam,
  onSearchSelect,
  onLock,
  onAccountsChanged,
  onMarkAllRead,
  onForceMarkChatRead,
  onOpenExternalPeer,
  hideAllChatsFolder = false,
  hideFolderBadges = false,
  showFolderTags = true,
  onClearDraft,
  hasProxy = false,
}) => {
  const { showToast } = useToast();
  const { t } = useI18n();
  const [paneWidth, setPaneWidth] = useState<number>(readSavedPaneWidth);
  const paneWidthRef = useRef<number>(paneWidth);
  paneWidthRef.current = paneWidth;
  const dialogPaneRef = useRef<HTMLElement | null>(null);
  const resizeRafRef = useRef<number | null>(null);
  const resizingRef = useRef(false);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [drawerAccountsOpen, setDrawerAccountsOpen] = useState(true);

  const [searchQuery, setSearchQuery] = useState('');
  const [searchFocused, setSearchFocused] = useState(false);
  const [recentSearchPeers, setRecentSearchPeers] = useState<RecentSearchPeer[]>(readRecentSearchPeers);
  const [searchScope, setSearchScope] = useState<'all' | 'chats' | 'channels' | 'messages'>('all');
  const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
  const [globalMessageHits, setGlobalMessageHits] = useState<SearchHit[]>([]);
  const [mySearchPeers, setMySearchPeers] = useState<ChatRecord[]>([]);
  const [globalHits, setGlobalHits] = useState<ChatRecord[]>([]);
  const [globalExpanded, setGlobalExpanded] = useState(false);
  const [searchFloodWait, setSearchFloodWait] = useState<number | null>(null);
  const [isSearching, setIsSearching] = useState(false);
  const chatsByIdMap = useMemo(() => new Map(chats.map((c) => [c.chat_id, c])), [chats]);

  const recordRecentPeer = (peer: {
    chat_id: number;
    title: string;
    username?: string | null;
    chat_type?: string;
    photo_id?: number | null;
    photo_id_str?: string | null;
    avatar_stripped_thumb?: string | null;
    is_verified?: boolean;
  }) => {
    setRecentSearchPeers((prev) => {
      const next: RecentSearchPeer[] = [
        {
          chat_id: peer.chat_id,
          title: peer.title,
          username: peer.username ?? null,
          chat_type: peer.chat_type || 'private',
          photo_id: peer.photo_id ?? null,
          photo_id_str: peer.photo_id_str ?? null,
          avatar_stripped_thumb: peer.avatar_stripped_thumb ?? null,
          is_verified: Boolean(peer.is_verified),
          visited_at: Date.now(),
        },
        ...prev.filter((item) => item.chat_id !== peer.chat_id),
      ].slice(0, 20);
      try {
        localStorage.setItem(RECENT_SEARCH_PEERS_KEY, JSON.stringify(next));
      } catch {
        // ignore storage quota errors
      }
      return next;
    });
  };

  const removeRecentPeer = (chatId: number) => {
    setRecentSearchPeers((prev) => {
      const next = prev.filter((item) => item.chat_id !== chatId);
      try {
        localStorage.setItem(RECENT_SEARCH_PEERS_KEY, JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  const clearRecentPeers = () => {
    setRecentSearchPeers([]);
    try {
      localStorage.removeItem(RECENT_SEARCH_PEERS_KEY);
    } catch {
      // ignore
    }
  };

  const [accountMenuOpen, setAccountMenuOpen] = useState(false);
  const [newChatModalOpen, setNewChatModalOpen] = useState(false);
  const [newChatQuery, setNewChatQuery] = useState('');
  const [newChatResults, setNewChatResults] = useState<ChatRecord[]>([]);
  const [newChatLoading, setNewChatLoading] = useState(false);
  const [createChatMode, setCreateChatMode] = useState<'group' | 'channel' | null>(null);
  const [createChatTitle, setCreateChatTitle] = useState('');
  const [createChatAbout, setCreateChatAbout] = useState('');
  const [createMemberIds, setCreateMemberIds] = useState<number[]>([]);
  const [creatingChat, setCreatingChat] = useState(false);

  const [contacts, setContacts] = useState<ContactRecord[]>([]);
  const [contactsLoading, setContactsLoading] = useState(false);
  const [contactQuery, setContactQuery] = useState('');
  const [contactSort, setContactSort] = useState<'status' | 'name'>('status');

  const [callsFilter, setCallsFilter] = useState<'all' | 'missed'>('all');
  const [calls, setCalls] = useState<CallLogRecord[]>([]);
  const [callsLoading, setCallsLoading] = useState(false);

  const [archiveOpen, setArchiveOpen] = useState(false);
  const [localPinnedIds, setLocalPinnedIds] = useState<Record<number, boolean>>(() => {
    try {
      const raw = localStorage.getItem('mirage_local_pins_v1');
      return raw ? (JSON.parse(raw) as Record<number, boolean>) : {};
    } catch {
      return {};
    }
  });
  const [chatCtxMenu, setChatCtxMenu] = useState<{ x: number; y: number; chat: ChatRecord } | null>(null);
  const chatCtxRef = useRef<HTMLDivElement | null>(null);
  const [chatCtxPos, setChatCtxPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const leftScrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const el = leftScrollRef.current;
    if (!el) return;
    const onScroll = () => markScrollActivity();
    el.addEventListener('scroll', onScroll, { passive: true });
    return () => el.removeEventListener('scroll', onScroll);
  }, []);

  const isCompactPane = paneWidth <= 100;

  // Resizable chat list column (68px compact avatar-only OR 240px - 420px, like Telegram Desktop)
  useLayoutEffect(() => {
    dialogPaneRef.current?.style.setProperty('--left-pane-width', `${paneWidth}px`);
    dialogPaneRef.current?.classList.toggle('is-compact', paneWidth <= 100);
  }, [paneWidth]);

  useEffect(() => {
    const onMouseMove = (e: MouseEvent) => {
      if (!resizingRef.current) return;
      const maxForWin = Math.max(240, Math.min(540, window.innerWidth - 360));
      const raw = e.clientX - 74;
      const next =
        raw < 168
          ? COMPACT_PANE_WIDTH
          : Math.round(Math.max(240, Math.min(maxForWin, raw)));
      paneWidthRef.current = next;
      if (resizeRafRef.current === null) {
        resizeRafRef.current = window.requestAnimationFrame(() => {
          resizeRafRef.current = null;
          const w = paneWidthRef.current;
          dialogPaneRef.current?.style.setProperty('--left-pane-width', `${w}px`);
          dialogPaneRef.current?.classList.toggle('is-compact', w <= 100);
        });
      }
    };
    const onMouseUp = () => {
      if (!resizingRef.current) return;
      resizingRef.current = false;
      document.body.style.cursor = '';
      if (resizeRafRef.current !== null) {
        window.cancelAnimationFrame(resizeRafRef.current);
        resizeRafRef.current = null;
      }
      const committed = paneWidthRef.current;
      setPaneWidth(committed);
      try {
        localStorage.setItem(LEFT_PANE_WIDTH_KEY, String(committed));
      } catch {
        // ignore
      }
    };
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
    return () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
      if (resizeRafRef.current !== null) {
        window.cancelAnimationFrame(resizeRafRef.current);
        resizeRafRef.current = null;
      }
    };
  }, []);

  // Clamp right-click chat context menu to viewport
  useLayoutEffect(() => {
    if (!chatCtxMenu || !chatCtxRef.current) return;
    const rect = chatCtxRef.current.getBoundingClientRect();
    const pad = 10;
    setChatCtxPos({
      left: Math.max(pad, Math.min(chatCtxMenu.x, window.innerWidth - rect.width - pad)),
      top: Math.max(pad, Math.min(chatCtxMenu.y, window.innerHeight - rect.height - pad)),
    });
  }, [chatCtxMenu]);

  useEffect(() => {
    if (!chatCtxMenu) return;
    const onDown = (e: MouseEvent) => {
      if (chatCtxRef.current && !chatCtxRef.current.contains(e.target as Node)) {
        setChatCtxMenu(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        setChatCtxMenu(null);
      }
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [chatCtxMenu]);

  // Close drawer on Escape
  useEffect(() => {
    if (!drawerOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        setDrawerOpen(false);
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [drawerOpen]);

  // Global Search (instant local SQLite + debounced 350ms MTProto with AbortController)
  useEffect(() => {
    if (!apiClient || activeDockTab !== 'chats') return;
    const q = searchQuery.trim();
    if (!q) {
      setSearchHits([]);
      setGlobalMessageHits([]);
      setMySearchPeers([]);
      setGlobalHits([]);
      setSearchFloodWait(null);
      setGlobalExpanded(false);
      setSearchScope('all');
      setIsSearching(false);
      return;
    }

    setGlobalExpanded(false);
    const localAc = new AbortController();
    void apiClient
      .globalSearch(q, 20, { signal: localAc.signal, localOnly: true, includeMessages: true })
      .then((res) => {
        if (!localAc.signal.aborted) {
          setSearchHits(res.local_messages || []);
        }
      })
      .catch(() => {});

    const remoteAc = new AbortController();
    const timer = window.setTimeout(() => {
      setIsSearching(true);
      void apiClient
        .globalSearch(q, 20, { signal: remoteAc.signal, includeMessages: true })
        .then((res) => {
          if (remoteAc.signal.aborted) return;
          setSearchHits(res.local_messages || []);
          setGlobalMessageHits(res.global_messages || []);
          setMySearchPeers(res.my_results || []);
          setGlobalHits(res.global_results || []);
          setSearchFloodWait(res.flood_wait_secs ?? null);
        })
        .catch(() => {})
        .finally(() => {
          if (!remoteAc.signal.aborted) {
            setIsSearching(false);
          }
        });
    }, 350);

    return () => {
      localAc.abort();
      remoteAc.abort();
      window.clearTimeout(timer);
    };
  }, [searchQuery, apiClient, activeDockTab]);

  // Contacts tab loader (fallback inline view)
  useEffect(() => {
    if (activeDockTab !== 'contacts' || !apiClient) return;
    let cancelled = false;
    setContactsLoading(true);
    apiClient
      .listContacts()
      .then((list) => {
        if (!cancelled) setContacts(list);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setContactsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeDockTab, apiClient]);

  // Calls tab loader (fallback inline view)
  useEffect(() => {
    if (activeDockTab !== 'calls' || !apiClient) return;
    let cancelled = false;
    setCallsLoading(true);
    apiClient
      .listCalls(callsFilter === 'missed', 40)
      .then((list) => {
        if (!cancelled) setCalls(list);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setCallsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeDockTab, callsFilter, apiClient]);

  // New chat modal search
  useEffect(() => {
    if (!newChatModalOpen || !apiClient) return;
    const q = newChatQuery.trim();
    if (!q) {
      setNewChatResults(chats.slice(0, 20));
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      setNewChatLoading(true);
      try {
        const peers = await apiClient.searchGlobalPeers(q, 20);
        if (!cancelled) {
          setNewChatResults(peers);
        }
      } catch {
        if (!cancelled) {
          const low = q.toLowerCase();
          setNewChatResults(chats.filter((c) => c.title.toLowerCase().includes(low)));
        }
      } finally {
        if (!cancelled) {
          setNewChatLoading(false);
        }
      }
    }, 240);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [newChatModalOpen, newChatQuery, apiClient, chats]);

  const activeFolder = useMemo(() => {
    if (selectedFolderId === null) return null;
    return folders.find((f) => f.id === selectedFolderId) || null;
  }, [folders, selectedFolderId]);

  const archivedChats = useMemo(() => chats.filter((c) => Boolean(c.is_archived)), [chats]);
  const activeChats = useMemo(() => chats.filter((c) => !c.is_archived), [chats]);

  // Official tdesktop semantics: custom folders match over ALL dialogs (including archived ones
  // unless exclude_archived is enabled), precomputed via useMemo for 0 allocation during scroll!
  const folderUnreadMap = useMemo(() => {
    const map = new Map<number, number>();
    for (const f of folders) {
      let count = 0;
      for (const c of chats) {
        if (c.unread_count > 0 && chatMatchesFolder(c, f)) {
          count += 1;
        }
      }
      map.set(f.id, count);
    }
    return map;
  }, [chats, folders]);

  const folderTagsByChatId = useMemo(() => {
    const map = new Map<number, string[]>();
    if (!showFolderTags || activeFolder || folders.length === 0) {
      return map;
    }
    for (const c of chats) {
      if (c.folder_tags && c.folder_tags.length > 0) {
        map.set(c.chat_id, c.folder_tags);
      } else {
        const matched: string[] = [];
        for (const f of folders) {
          if (chatMatchesFolder(c, f)) {
            matched.push(f.title);
            if (matched.length >= 2) break;
          }
        }
        if (matched.length > 0) {
          map.set(c.chat_id, matched);
        }
      }
    }
    return map;
  }, [chats, folders, showFolderTags, activeFolder]);

  const handleChatContextMenu = useCallback((x: number, y: number, chat: ChatRecord) => {
    setChatCtxMenu({ x, y, chat });
  }, []);

  const archiveUnreadChatsCount = useMemo(
    () => archivedChats.filter((c) => c.unread_count > 0).length,
    [archivedChats]
  );

  const scrollChatListToTop = () => {
    if (leftScrollRef.current) {
      leftScrollRef.current.scrollTo({ top: 0, behavior: 'smooth' });
    }
  };

  const visibleChats = useMemo(() => {
    let list = activeFolder
      ? chats.filter((c) => chatMatchesFolder(c, activeFolder))
      : archiveOpen && !searchQuery.trim()
        ? archivedChats
        : activeChats;
    if (searchQuery.trim() && activeDockTab === 'chats') {
      const q = searchQuery.toLowerCase();
      list = chats.filter(
        (c) =>
          c.title.toLowerCase().includes(q) ||
          (c.username && c.username.toLowerCase().includes(q)) ||
          (c.last_message_preview && c.last_message_preview.toLowerCase().includes(q))
      );
      if (searchScope === 'channels') {
        list = list.filter((c) => c.chat_type === 'channel');
      } else if (searchScope === 'chats') {
        list = list.filter((c) => c.chat_type !== 'channel');
      }
    }
    return [...list]
      .map((c) =>
        localPinnedIds[c.chat_id] !== undefined
          ? { ...c, is_pinned: localPinnedIds[c.chat_id] }
          : c
      )
      .sort(
        (a, b) =>
          Number(Boolean(b.is_pinned)) - Number(Boolean(a.is_pinned)) || b.updated_at - a.updated_at
      );
  }, [
    chats,
    activeChats,
    archivedChats,
    archiveOpen,
    activeFolder,
    searchQuery,
    searchScope,
    activeDockTab,
    localPinnedIds,
  ]);

  const combinedMessagesCount = useMemo(() => {
    const seen = new Set<string>();
    for (const h of searchHits) seen.add(`${h.chat_id}_${h.message_id}`);
    for (const h of globalMessageHits) seen.add(`${h.chat_id}_${h.message_id}`);
    return seen.size;
  }, [searchHits, globalMessageHits]);

  const searchFlatRows = useMemo<SearchFlatRow[]>(() => {
    const q = searchQuery.trim();
    if (!q || activeDockTab !== 'chats') return [];
    const rows: SearchFlatRow[] = [];
    const filterByScope = (peer: ChatRecord) => {
      if (searchScope === 'channels') return peer.chat_type === 'channel';
      if (searchScope === 'chats') return peer.chat_type !== 'channel';
      return true;
    };

    if (searchFloodWait && searchFloodWait > 0) {
      rows.push({ kind: 'flood', key: 'flood_wait', secs: searchFloodWait });
    }

    const section1Ids = new Set<number>();
    if (searchScope !== 'messages') {
      const section1Peers: ChatRecord[] = [];
      for (const c of visibleChats) {
        if (section1Ids.has(c.chat_id)) continue;
        section1Ids.add(c.chat_id);
        section1Peers.push(c);
      }
      for (const p of mySearchPeers) {
        if (section1Ids.has(p.chat_id) || !filterByScope(p)) continue;
        section1Ids.add(p.chat_id);
        section1Peers.push(p);
      }
      if (section1Peers.length > 0) {
        rows.push({ kind: 'header', key: 'hdr_my', title: 'Чаты и контакты' });
        for (const p of section1Peers.slice(0, 60)) {
          rows.push({ kind: 'peer', key: `my_${p.chat_id}`, peer: p, isGlobal: false });
        }
      }

      const filteredGlobal = globalHits.filter(
        (p) => !section1Ids.has(p.chat_id) && filterByScope(p)
      );
      if (filteredGlobal.length > 0) {
        rows.push({
          kind: 'header',
          key: 'hdr_global',
          title: 'Глобальный поиск',
          rightText: isSearching ? 'поиск...' : undefined,
        });
        const shownLimit = globalExpanded ? filteredGlobal.length : 5;
        for (const p of filteredGlobal.slice(0, shownLimit)) {
          rows.push({ kind: 'peer', key: `gl_${p.chat_id}`, peer: p, isGlobal: true });
        }
        if (filteredGlobal.length > 5) {
          rows.push({
            kind: 'show_more',
            key: 'gl_more',
            remaining: filteredGlobal.length - 5,
            expanded: globalExpanded,
          });
        }
      }
    }

    if (searchScope === 'all' || searchScope === 'messages') {
      const seenMsg = new Set<string>();
      const combined: SearchHit[] = [];
      for (const h of searchHits) {
        const k = `${h.chat_id}_${h.message_id}`;
        if (seenMsg.add(k)) combined.push(h);
      }
      for (const h of globalMessageHits) {
        const k = `${h.chat_id}_${h.message_id}`;
        if (seenMsg.add(k)) combined.push(h);
      }
      if (combined.length > 0 || isSearching) {
        rows.push({
          kind: 'header',
          key: 'hdr_msgs',
          title: isSearching ? 'Поиск сообщений...' : `Сообщения (${combined.length})`,
        });
        for (const hit of combined) {
          rows.push({
            kind: 'message',
            key: `msg_${hit.chat_id}_${hit.message_id}`,
            hit,
            parentChat: chatsByIdMap.get(hit.chat_id),
          });
        }
      }
    }
    return rows;
  }, [
    searchQuery,
    activeDockTab,
    searchScope,
    searchFloodWait,
    visibleChats,
    mySearchPeers,
    globalHits,
    globalExpanded,
    searchHits,
    globalMessageHits,
    isSearching,
    chatsByIdMap,
  ]);

  const searchFlatRowsRef = useRef(searchFlatRows);
  searchFlatRowsRef.current = searchFlatRows;
  const estimateSearchRowSize = useCallback((index: number) => {
    const r = searchFlatRowsRef.current[index];
    if (!r) return 62;
    if (r.kind === 'header' || r.kind === 'flood') return 30;
    if (r.kind === 'show_more') return 38;
    return 62;
  }, []);
  const getSearchRowKey = useCallback(
    (index: number) => searchFlatRowsRef.current[index]?.key ?? index,
    []
  );

  const searchVirtualizer = useVirtualizer({
    count: activeDockTab === 'chats' && searchQuery.trim() !== '' ? searchFlatRows.length : 0,
    getScrollElement: () => leftScrollRef.current,
    estimateSize: estimateSearchRowSize,
    getItemKey: getSearchRowKey,
    overscan: 8,
  });

  const handleSelectSearchPeer = useCallback(
    (peer: ChatRecord, isGlobal: boolean) => {
      recordRecentPeer(peer);
      if (!isGlobal && chatsByIdMap.has(peer.chat_id)) {
        onSelectChat(peer.chat_id);
      } else if (chatsByIdMap.has(peer.chat_id)) {
        onSelectChat(peer.chat_id);
      } else if (onOpenExternalPeer) {
        onOpenExternalPeer(peer);
      } else {
        onSelectChat(peer.chat_id);
      }
      setSearchQuery('');
      setSearchFocused(false);
    },
    [chatsByIdMap, onSelectChat, onOpenExternalPeer]
  );

  const handleSelectSearchMessage = useCallback(
    (hit: SearchHit) => {
      if (chatsByIdMap.has(hit.chat_id)) {
        onSearchSelect?.(hit.chat_id, hit.message_id);
      } else if (onOpenExternalPeer) {
        const externalChat: ChatRecord = {
          chat_id: hit.chat_id,
          chat_type: hit.chat_type || 'channel',
          title: hit.chat_title || (hit.chat_username ? `@${hit.chat_username}` : `Чат ${hit.chat_id}`),
          username: hit.chat_username ?? null,
          unread_count: 0,
          last_message_id: hit.message_id,
          updated_at: hit.timestamp || Math.floor(Date.now() / 1000),
          can_send_messages: false,
          is_member: false,
        };
        onOpenExternalPeer(externalChat, hit.message_id);
      } else {
        onSearchSelect?.(hit.chat_id, hit.message_id);
      }
    },
    [chatsByIdMap, onSearchSelect, onOpenExternalPeer]
  );

  const handleToggleExpandGlobal = useCallback(() => {
    setGlobalExpanded((prev) => !prev);
  }, []);

  const visibleContacts = useMemo(() => {
    const q = contactQuery.trim().toLowerCase();
    const filtered = q
      ? contacts.filter(
          (c) =>
            c.full_name.toLowerCase().includes(q) ||
            (c.username && c.username.toLowerCase().includes(q)) ||
            (c.phone && c.phone.includes(q))
        )
      : contacts;

    return [...filtered].sort((a, b) => {
      if (contactSort === 'name') {
        return a.full_name.localeCompare(b.full_name, 'ru');
      }
      return Number(b.is_online) - Number(a.is_online) || a.full_name.localeCompare(b.full_name, 'ru');
    });
  }, [contacts, contactQuery, contactSort]);

  const contactsVirtualizer = useVirtualizer({
    count: activeDockTab === 'contacts' && !contactsLoading ? visibleContacts.length : 0,
    getScrollElement: () => leftScrollRef.current,
    estimateSize: () => 62,
    getItemKey: (i) => visibleContacts[i]?.user_id ?? i,
    overscan: 6,
  });

  const callsVirtualizer = useVirtualizer({
    count: activeDockTab === 'calls' && !callsLoading ? calls.length : 0,
    getScrollElement: () => leftScrollRef.current,
    estimateSize: () => 62,
    getItemKey: (i) => {
      const c = calls[i];
      return c ? c.call_id_str ?? String(c.call_id || c.message_id) : i;
    },
    overscan: 6,
  });

  const handleRemoveAccount = async (id: string) => {
    if (!apiClient) return;
    try {
      await apiClient.removeAccount(id);
      onAccountsChanged?.();
      showToast('Слот аккаунта удалён', 'info');
    } catch {
      showToast('Не удалось удалить слот', 'danger');
    }
  };

  const handleAddAccount = async (name: string, username?: string) => {
    if (!apiClient) return;
    await apiClient.addAccount({ display_name: name, username, background_sync_24_7: false });
    onAccountsChanged?.();
    showToast(`Добавлен слот «${name}»`, 'success');
  };

  const handleCreateGroupOrChannel = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!apiClient || !createChatMode || !createChatTitle.trim() || creatingChat) return;
    setCreatingChat(true);
    try {
      const res =
        createChatMode === 'group'
          ? await apiClient.createGroup({
              title: createChatTitle.trim(),
              user_ids_str: createMemberIds.map(String),
            })
          : await apiClient.createChannel({
              title: createChatTitle.trim(),
              about: createChatAbout.trim(),
              megagroup: false,
            });
      setCreateChatMode(null);
      setCreateChatTitle('');
      setCreateChatAbout('');
      setCreateMemberIds([]);
      showToast(createChatMode === 'group' ? 'Группа создана' : 'Канал создан', 'success');
      if (res.chat_id) {
        onSelectChat(res.chat_id);
        onSelectDockTab('chats');
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Не удалось создать чат', 'danger');
    } finally {
      setCreatingChat(false);
    }
  };

  const handleToggleChatMute = async (chat: ChatRecord) => {
    if (!apiClient) return;
    const nextMuted = !Boolean(chat.is_muted);
    onChatUpdated?.({ ...chat, is_muted: nextMuted });
    try {
      const res = await apiClient.muteChat(chat.chat_id, nextMuted);
      onChatUpdated?.({ ...chat, is_muted: res.is_muted });
      showToast(res.is_muted ? 'Уведомления отключены' : 'Уведомления включены', 'info');
    } catch {
      showToast('Сохранено локально', 'info');
    }
  };

  const handleToggleLocalPin = (chat: ChatRecord) => {
    const cur = localPinnedIds[chat.chat_id] ?? Boolean(chat.is_pinned);
    const nextMap = { ...localPinnedIds, [chat.chat_id]: !cur };
    setLocalPinnedIds(nextMap);
    try {
      localStorage.setItem('mirage_local_pins_v1', JSON.stringify(nextMap));
    } catch {
      // ignore
    }
    showToast(!cur ? 'Диалог закреплён в списке' : 'Диалог откреплён', 'info');
  };

  const selfAvatarUrl =
    apiClient && profile?.user_id
      ? apiClient.getChatAvatarUrl(profile.user_id, profile.photo_id_str, 'small')
      : apiClient?.getProfileAvatarUrl('small');

  return (
    <div className="td-left-cluster">
      {/* 1. Leftmost Vertical Folder Rail (72px tdesktop windowFiltersWidth) */}
      <nav className="td-folder-rail" aria-label="Папки чатов">
        <button
          type="button"
          className={`td-rail-menu-btn ${drawerOpen ? 'active' : ''}`}
          onClick={() => setDrawerOpen(true)}
          title="Меню Telegram"
          aria-label="Открыть меню"
          aria-expanded={drawerOpen}
        >
          <IconMenu size={21} />
        </button>

        <div className="td-rail-folders ios-scroll">
          {!hideAllChatsFolder && (
            <button
              type="button"
              className={`td-rail-btn ${activeDockTab === 'chats' && selectedFolderId === null && !archiveOpen ? 'active' : ''}`}
              onClick={() => {
                onSelectDockTab('chats');
                setArchiveOpen(false);
                setSearchFocused(false);
                setSearchQuery('');
                onSelectFolder(null);
                scrollChatListToTop();
              }}
              title={t('all_chats')}
            >
              <span className="td-rail-ico-wrap">
                <IconAllChats size={22} />
                {!hideFolderBadges && unreadTotal > 0 && (
                  <span className="td-rail-badge">
                    {unreadTotal > 999 ? '999+' : unreadTotal}
                  </span>
                )}
              </span>
              <span className="td-rail-label">{t('all_chats')}</span>
            </button>
          )}

          {folders.map((folder) => {
            const cnt = folderUnreadMap.get(folder.id) ?? 0;
            const active = activeDockTab === 'chats' && selectedFolderId === folder.id;
            return (
              <button
                key={folder.id}
                type="button"
                className={`td-rail-btn ${active ? 'active' : ''}`}
                onClick={() => {
                  onSelectDockTab('chats');
                  setArchiveOpen(false);
                  setSearchFocused(false);
                  setSearchQuery('');
                  onSelectFolder(folder.id);
                  scrollChatListToTop();
                }}
                title={folder.title}
              >
                <span className="td-rail-ico-wrap">
                  {pickFolderIcon(folder)}
                  {!hideFolderBadges && cnt > 0 && (
                    <span className="td-rail-badge">
                      {cnt > 999 ? '999+' : cnt}
                    </span>
                  )}
                </span>
                <span className="td-rail-label">{renderTextWithAppleEmojis(folder.title, 12, `fl_${folder.id}`)}</span>
              </button>
            );
          })}
        </div>

        <button
          type="button"
          className={`td-rail-btn td-rail-edit ${activeDockTab === 'settings' && activeSettingsSection === 'folders' ? 'active' : ''}`}
          onClick={() => onSelectSettingsSection('folders')}
          title="Настроить папки"
        >
          <span className="td-rail-ico-wrap">
            <IconSliders size={20} />
          </span>
          <span className="td-rail-label">{t('edit')}</span>
        </button>
      </nav>

      {/* 2. Resizable Dialog Column (tdesktop 54px Top Header + 62px 2-Line Rows + 68px Compact Avatar Mode) */}
      <aside
        ref={dialogPaneRef}
        className={`td-dialog-pane ${isCompactPane ? 'is-compact' : ''}`}
        style={{ width: 'var(--left-pane-width, 304px)' }}
      >
        <div className="td-pane-header">
          {activeDockTab === 'chats' && (
            <div className="td-search-row">
              {isCompactPane ? (
                <button
                  type="button"
                  className="td-tool-ico-btn td-compact-search-btn"
                  title="Развернуть список чатов и поиск"
                  aria-label="Поиск"
                  onClick={() => {
                    paneWidthRef.current = 304;
                    setPaneWidth(304);
                    try {
                      localStorage.setItem(LEFT_PANE_WIDTH_KEY, '304');
                    } catch {
                      // ignore
                    }
                    setSearchFocused(true);
                    window.setTimeout(() => {
                      dialogPaneRef.current?.querySelector<HTMLInputElement>('input')?.focus();
                    }, 40);
                  }}
                >
                  <IconSearch size={18} />
                </button>
              ) : (
                <>
              {searchFocused && (
                <button
                  type="button"
                  className="td-tool-ico-btn"
                  onClick={() => {
                    setSearchQuery('');
                    setSearchFocused(false);
                  }}
                  title={t('close_search')}
                  aria-label={t('close_search')}
                >
                  <IconChevronLeft size={18} />
                </button>
              )}
              <div className="td-search-box">
                <IconSearch size={15} />
                <input
                  type="text"
                  aria-label={t('search')}
                  placeholder={t('search')}
                  value={searchQuery}
                  onFocus={() => setSearchFocused(true)}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') {
                      setSearchQuery('');
                      setSearchFocused(false);
                      (e.currentTarget as HTMLInputElement).blur();
                    }
                  }}
                  onChange={(e) => setSearchQuery(e.target.value)}
                />
                {searchQuery && (
                  <button
                    type="button"
                    className="ios-search-clear"
                    onClick={() => setSearchQuery('')}
                    aria-label="Очистить поиск"
                  >
                    <IconClose size={11} />
                  </button>
                )}
              </div>

              {onLock && (
                <button
                  type="button"
                  className="td-tool-ico-btn"
                  onClick={onLock}
                  title="Заблокировать код-паролем"
                  aria-label="Заблокировать"
                >
                  <IconLock size={16} />
                </button>
              )}
                </>
              )}
            </div>
          )}

          {activeDockTab === 'contacts' && (
            <div className="td-pane-subhead">
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => onSelectDockTab('chats')}
                title="Назад к чатам"
              >
                <IconChevronLeft size={18} />
              </button>
              <span className="td-pane-subhead-title">Контакты</span>
              <button
                type="button"
                className="td-text-btn"
                onClick={() => setContactSort((s) => (s === 'status' ? 'name' : 'status'))}
              >
                {contactSort === 'status' ? 'По сети' : 'По имени'}
              </button>
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => setNewChatModalOpen(true)}
                title="Найти контакт"
              >
                <IconPlus size={16} />
              </button>
            </div>
          )}

          {activeDockTab === 'calls' && (
            <div className="td-pane-subhead">
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => onSelectDockTab('chats')}
                title="Назад к чатам"
              >
                <IconChevronLeft size={18} />
              </button>
              <span className="td-pane-subhead-title">Звонки</span>
              <button
                type="button"
                className="td-text-btn"
                onClick={() => setCallsFilter((f) => (f === 'all' ? 'missed' : 'all'))}
              >
                {callsFilter === 'all' ? 'Все' : 'Пропущенные'}
              </button>
            </div>
          )}

          {activeDockTab === 'settings' && (
            <div className="td-pane-subhead">
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => onSelectDockTab('chats')}
                title="Назад к чатам"
              >
                <IconChevronLeft size={18} />
              </button>
              <span className="td-pane-subhead-title">Настройки</span>
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={onOpenQrModal}
                title="QR-код профиля"
              >
                <IconQr size={16} />
              </button>
            </div>
          )}
        </div>

        {status && !status.telegram_connected && !status.needs_auth && (
          <div
            className="td-reconnect-banner"
            role="status"
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 8,
              padding: '7px 12px',
              margin: '0 10px 8px',
              borderRadius: 10,
              background: 'rgba(245, 158, 11, 0.14)',
              border: '1px solid rgba(245, 158, 11, 0.30)',
              color: 'var(--ios-text)',
              fontSize: 12.5,
              flexShrink: 0,
            }}
          >
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
              <span
                className="ios-spinner"
                style={{ width: 13, height: 13, borderWidth: 2, flexShrink: 0 }}
              />
              <span style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {typeof navigator !== 'undefined' && navigator.onLine === false
                  ? 'Ожидание сети…'
                  : hasProxy
                    ? 'Подключение через прокси…'
                    : 'Подключение…'}
              </span>
            </span>
            {hasProxy && (
              <button
                type="button"
                className="td-text-btn"
                style={{ fontSize: 12, flexShrink: 0 }}
                onClick={() => {
                  onSelectDockTab('settings');
                  onSelectSettingsSection('advanced');
                }}
              >
                Прокси
              </button>
            )}
          </div>
        )}

        {/* Search Filter Tabs when typing in Search */}
        {activeDockTab === 'chats' && searchQuery.trim() !== '' && (
          <div className="td-search-scope-strip">
            {(
              [
                { id: 'all', label: 'Все' },
                { id: 'chats', label: 'Чаты' },
                { id: 'channels', label: 'Каналы' },
                { id: 'messages', label: `Сообщения (${combinedMessagesCount})` },
              ] as const
            ).map((sc) => (
              <button
                key={sc.id}
                type="button"
                className={`td-search-scope-chip ${searchScope === sc.id ? 'active' : ''}`}
                onClick={() => setSearchScope(sc.id)}
              >
                {sc.label}
              </button>
            ))}
          </div>
        )}

        <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0, position: 'relative', display: 'flex', flexDirection: 'column' }}>
          <div ref={leftScrollRef} className="td-left-scroll ios-scroll">
            {/* CHATS LIST */}
            {activeDockTab === 'chats' && (
              <>
                {searchQuery.trim() !== '' ? (
                  <div style={{ padding: '4px 0' }}>
                    {isSearching && (
                      <div className="td-search-loading-bar" aria-hidden="true" />
                    )}
                    {searchFlatRows.length === 0 ? (
                      <div style={{ padding: '24px 16px', textAlign: 'center', fontSize: 13, color: 'var(--text-secondary)' }}>
                        {isSearching ? 'Глобальный поиск...' : 'Ничего не найдено'}
                      </div>
                    ) : (
                      <div
                        style={{
                          height: searchVirtualizer.getTotalSize(),
                          width: '100%',
                          position: 'relative',
                        }}
                      >
                        {searchVirtualizer.getVirtualItems().map((vRow) => {
                          const sRow = searchFlatRows[vRow.index];
                          if (!sRow) return null;
                          const isSel =
                            sRow.kind === 'peer' && selectedChatId === sRow.peer.chat_id;
                          return (
                            <div
                              key={vRow.key}
                              style={{
                                position: 'absolute',
                                top: 0,
                                left: 0,
                                width: '100%',
                                height: `${vRow.size}px`,
                                transform: `translate3d(0, ${vRow.start}px, 0)`,
                              }}
                            >
                              <SearchResultItem
                                row={sRow}
                                query={searchQuery}
                                isSelected={isSel}
                                savedMessagesId={profile?.saved_messages_chat_id}
                                apiClient={apiClient}
                                avatarRefreshKey={avatarRefreshKey}
                                onSelectPeer={handleSelectSearchPeer}
                                onSelectMessage={handleSelectSearchMessage}
                                onToggleExpandGlobal={handleToggleExpandGlobal}
                              />
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                ) : searchFocused ? (
                  <div className="td-recent-search-pane">
                    {/* Top frequent chats horizontal strip (official tdesktop search mode) */}
                    {chats.length > 0 && (
                      <div className="td-recent-chips-strip">
                        {chats
                          .filter((c) => !c.is_archived)
                          .slice(0, 10)
                          .map((c) => {
                            const isSavedPeer = c.chat_id === profile?.saved_messages_chat_id;
                            const shortLabel = isSavedPeer
                              ? 'Избранное'
                              : c.title.split(/\s+/)[0] || c.title;
                            return (
                              <button
                                key={`top_${c.chat_id}`}
                                type="button"
                                className="td-recent-chip"
                                onClick={() => {
                                  recordRecentPeer(c);
                                  onSelectChat(c.chat_id);
                                  setSearchFocused(false);
                                }}
                              >
                                <Avatar
                                  src={apiClient?.getChatAvatarUrl(c.chat_id, c.photo_id_str ?? c.photo_id, 'small')}
                                  placeholderThumb={c.avatar_stripped_thumb}
                                  idSeed={c.chat_id}
                                  title={isSavedPeer ? 'Избранное' : c.title}
                                  size={46}
                                  isSaved={isSavedPeer}
                                  isOnline={c.chat_type === 'private' && Boolean(c.is_online)}
                                  refreshKey={avatarRefreshKey}
                                />
                                <span className="td-recent-chip-label">
                                  {renderTextWithAppleEmojis(shortLabel, 12, `rc_${c.chat_id}`)}
                                </span>
                              </button>
                            );
                          })}
                      </div>
                    )}

                    <div className="td-recent-header-row">
                      <span className="td-section-caption" style={{ padding: 0 }}>
                        Недавние
                      </span>
                      {recentSearchPeers.length > 0 && (
                        <button
                          type="button"
                          className="td-text-btn"
                          onClick={clearRecentPeers}
                        >
                          Очистить
                        </button>
                      )}
                    </div>

                    {recentSearchPeers.length === 0 ? (
                      <div style={{ padding: '24px 16px', textAlign: 'center', fontSize: 13, color: 'var(--text-secondary)' }}>
                        Здесь появятся недавно открытые люди, группы и каналы из поиска
                      </div>
                    ) : (
                      recentSearchPeers.map((peer) => {
                        const liveChat = chatsByIdMap.get(peer.chat_id);
                        const title = liveChat?.title || peer.title;
                        const username = liveChat?.username ?? peer.username;
                        const isSavedPeer = peer.chat_id === profile?.saved_messages_chat_id;
                        return (
                          <div
                            key={`rec_${peer.chat_id}`}
                            className="td-chat-row"
                            onClick={() => {
                              if (liveChat) {
                                recordRecentPeer(liveChat);
                                onSelectChat(peer.chat_id);
                              } else if (onOpenExternalPeer) {
                                const ext: ChatRecord = {
                                  chat_id: peer.chat_id,
                                  chat_type: (peer.chat_type as ChatRecord['chat_type']) || 'channel',
                                  title: peer.title,
                                  username: peer.username ?? null,
                                  unread_count: 0,
                                  last_message_id: null,
                                  updated_at: Math.floor(Date.now() / 1000),
                                  photo_id: peer.photo_id ?? null,
                                  photo_id_str: peer.photo_id_str ?? null,
                                  avatar_stripped_thumb: peer.avatar_stripped_thumb ?? null,
                                  is_verified: Boolean(peer.is_verified),
                                  is_member: false,
                                  can_send_messages: peer.chat_type !== 'channel',
                                };
                                recordRecentPeer(ext);
                                onOpenExternalPeer(ext);
                              } else {
                                recordRecentPeer(peer);
                                onSelectChat(peer.chat_id);
                              }
                              setSearchFocused(false);
                            }}
                          >
                            <Avatar
                              src={apiClient?.getChatAvatarUrl(
                                peer.chat_id,
                                (liveChat?.photo_id_str ?? liveChat?.photo_id) ?? (peer.photo_id_str ?? peer.photo_id),
                                'small'
                              )}
                              placeholderThumb={liveChat?.avatar_stripped_thumb ?? peer.avatar_stripped_thumb}
                              idSeed={peer.chat_id}
                              title={isSavedPeer ? 'Избранное' : title}
                              size={40}
                              isSaved={isSavedPeer}
                              isOnline={liveChat?.chat_type === 'private' && Boolean(liveChat.is_online)}
                              refreshKey={avatarRefreshKey}
                            />
                            <div className="td-chat-meta">
                              <div className="td-chat-title">
                                <span className="td-chat-title-text">
                                  {isSavedPeer ? 'Избранное' : renderTextWithAppleEmojis(title, 15, `rp_${peer.chat_id}`)}
                                </span>
                                {(liveChat?.is_verified || peer.is_verified) && <IconVerifiedBadge size={13} />}
                              </div>
                              <div className="td-chat-preview">
                                {username
                                  ? `@${username}`
                                  : peer.chat_type === 'channel'
                                    ? 'Канал'
                                    : peer.chat_type === 'group' || peer.chat_type === 'supergroup'
                                      ? 'Группа'
                                      : 'Пользователь'}
                              </div>
                            </div>
                            <button
                              type="button"
                              className="td-recent-remove-btn"
                              title="Удалить из недавних"
                              aria-label="Удалить из недавних"
                              onClick={(e) => {
                                e.stopPropagation();
                                removeRecentPeer(peer.chat_id);
                              }}
                            >
                              <IconClose size={13} />
                            </button>
                          </div>
                        );
                      })
                    )}
                  </div>
                ) : visibleChats.length === 0 ? (
                  <div style={{ padding: '48px 20px', textAlign: 'center', color: 'var(--text-secondary)' }}>
                    Нет чатов в этой папке
                  </div>
                ) : (
                  <>
                    {archiveOpen && selectedFolderId === null && (
                      <div
                        className="td-archive-row"
                        onClick={() => setArchiveOpen(false)}
                        role="button"
                        tabIndex={0}
                      >
                        <IconChevronLeft size={16} />
                        <div className="td-chat-meta">
                          <div className="td-chat-title">
                            <span className="td-chat-title-text">{t('archive')} ({archivedChats.length})</span>
                          </div>
                          <div className="td-chat-preview">{t('stg_back_to_chats')}</div>
                        </div>
                      </div>
                    )}

                    {!archiveOpen && selectedFolderId === null && archivedChats.length > 0 && (
                      <div
                        className="td-archive-row"
                        onClick={() => setArchiveOpen(true)}
                        role="button"
                        tabIndex={0}
                      >
                        <div className="td-archive-ico">
                          <IconArchive size={19} />
                        </div>
                        <div className="td-chat-meta">
                          <div className="td-chat-meta-top">
                            <div className="td-chat-title">
                              <span className="td-chat-title-text">{t('archive')}</span>
                            </div>
                            {archiveUnreadChatsCount > 0 && (
                              <span className="ios-unread-badge muted">
                                {archiveUnreadChatsCount}
                              </span>
                            )}
                          </div>
                          <div className="td-chat-preview">
                            {archivedChats
                              .slice(0, 4)
                              .map((c) => c.title)
                              .join(', ')}
                          </div>
                        </div>
                      </div>
                    )}

                    <VirtualizedChatList
                      visibleChats={visibleChats}
                      scrollElementRef={leftScrollRef}
                      selectedChatId={selectedChatId}
                      savedMessagesChatId={profile?.saved_messages_chat_id ?? null}
                      apiClient={apiClient}
                      showFolderTags={showFolderTags}
                      hasActiveFolder={Boolean(activeFolder)}
                      folderTagsByChatId={folderTagsByChatId}
                      avatarRefreshKey={avatarRefreshKey}
                      onSelectChat={onSelectChat}
                      onContextMenuChat={handleChatContextMenu}
                    />
                  </>
                )}
              </>
            )}

            {/* CONTACTS TAB (Inline fallback) */}
            {activeDockTab === 'contacts' && (
              <div>
                <div style={{ padding: '6px 10px' }}>
                  <div className="td-search-box">
                    <IconSearch size={14} />
                    <input
                      type="text"
                      aria-label="Фильтр контактов"
                      placeholder="Поиск контактов..."
                      value={contactQuery}
                      onChange={(e) => setContactQuery(e.target.value)}
                    />
                  </div>
                </div>
                {contactsLoading ? (
                  <div style={{ padding: 36, textAlign: 'center', color: 'var(--text-secondary)' }}>
                    Загрузка контактов...
                  </div>
                ) : visibleContacts.length === 0 ? (
                  <div style={{ padding: 36, textAlign: 'center', color: 'var(--text-secondary)' }}>
                    Контакты не найдены
                  </div>
                ) : (
                  <div
                    style={{
                      height: contactsVirtualizer.getTotalSize(),
                      position: 'relative',
                      width: '100%',
                    }}
                  >
                    {contactsVirtualizer.getVirtualItems().map((vi) => {
                      const c = visibleContacts[vi.index];
                      if (!c) return null;
                      return (
                        <div
                          key={c.user_id}
                          className="td-chat-row"
                          style={{
                            position: 'absolute',
                            top: 0,
                            left: 0,
                            width: '100%',
                            height: vi.size,
                            transform: `translateY(${vi.start}px)`,
                          }}
                          onClick={() => {
                            onSelectChat(c.user_id);
                            onSelectDockTab('chats');
                          }}
                        >
                          <Avatar
                            src={apiClient?.getChatAvatarUrl(c.user_id)}
                            idSeed={c.user_id}
                            title={c.full_name}
                            size={42}
                            isOnline={c.is_online}
                            refreshKey={avatarRefreshKey}
                          />
                          <div className="td-chat-meta">
                            <div className="td-chat-title">
                              <span className="td-chat-title-text">{c.full_name}</span>
                            </div>
                            <div
                              className="td-chat-preview"
                              style={{ color: c.is_online ? 'var(--tg-accent)' : undefined }}
                            >
                              {c.is_online ? 'в сети' : c.status_text}
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}

            {/* CALLS TAB (Virtualized) */}
            {activeDockTab === 'calls' && (
              <div>
                {callsLoading ? (
                  <div style={{ padding: 36, textAlign: 'center', color: 'var(--text-secondary)' }}>
                    Загрузка звонков...
                  </div>
                ) : calls.length === 0 ? (
                  <div className="ios-empty-pane" style={{ paddingTop: 64 }}>
                    <IconPhone size={28} />
                    <div style={{ fontSize: 15, fontWeight: 600, color: 'var(--text-primary)' }}>
                      {callsFilter === 'missed' ? 'Нет пропущенных' : 'Пока нет звонков'}
                    </div>
                  </div>
                ) : (
                  <div
                    style={{
                      height: callsVirtualizer.getTotalSize(),
                      position: 'relative',
                      width: '100%',
                    }}
                  >
                    {callsVirtualizer.getVirtualItems().map((vi) => {
                      const call = calls[vi.index];
                      if (!call) return null;
                      return (
                        <div
                          key={call.call_id_str ?? String(call.call_id || call.message_id)}
                          className="td-chat-row"
                          style={{
                            position: 'absolute',
                            top: 0,
                            left: 0,
                            width: '100%',
                            height: vi.size,
                            transform: `translateY(${vi.start}px)`,
                          }}
                          onClick={() => {
                            onSelectChat(call.chat_id);
                            onSelectDockTab('chats');
                          }}
                        >
                          <Avatar
                            src={apiClient?.getChatAvatarUrl(call.chat_id)}
                            idSeed={call.chat_id}
                            title={call.peer_title}
                            size={42}
                            refreshKey={avatarRefreshKey}
                          />
                          <div className="td-chat-meta">
                            <div
                              className="td-chat-title"
                              style={{ color: call.missed ? 'var(--tg-red)' : undefined }}
                            >
                              <span className="td-chat-title-text">{call.peer_title}</span>
                            </div>
                            <div className="td-chat-preview" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                              {call.is_video ? <IconVideo size={12} /> : <IconPhone size={12} />}
                              <span>
                                {call.missed
                                  ? 'Пропущенный'
                                  : call.is_outgoing
                                    ? 'Исходящий'
                                    : 'Входящий'}
                                {call.duration_secs ? `, ${formatCallDuration(call.duration_secs)}` : ''}
                              </span>
                            </div>
                          </div>
                          <span className="td-chat-time">{formatChatTime(call.timestamp)}</span>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}

            {/* SETTINGS NAV TAB */}
            {activeDockTab === 'settings' && (
              <div style={{ padding: '6px 0 24px' }}>
                <div
                  className="td-settings-profile-row"
                  onClick={() => onSelectSettingsSection('profile')}
                >
                  <Avatar
                    src={selfAvatarUrl}
                    placeholderThumb={profile?.avatar_stripped_thumb}
                    idSeed={profile?.user_id || 1}
                    title={profile?.full_name || 'Mirage User'}
                    size={48}
                    refreshKey={avatarRefreshKey}
                  />
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div className="td-chat-title">
                      <span className="td-chat-title-text">
                        {profile?.full_name || activeAccount?.display_name || 'Профиль'}
                      </span>
                    </div>
                    <div className="td-chat-preview">
                      {profile?.username ? `@${profile.username}` : profile?.phone_masked || 'Telegram'}
                    </div>
                  </div>
                  <IconChevronRight size={15} />
                </div>

                <div className="td-drawer-divider" />

                {[
                  { id: 'privacy', label: t('stg_privacy'), icon: <IconGhost size={16} />, tint: '#6e6ce8' },
                  { id: 'appearance', label: t('stg_appearance'), icon: <IconPalette size={16} />, tint: '#ff4f79' },
                  { id: 'folders', label: t('stg_folders'), icon: <IconFolder size={16} />, tint: '#3390ec' },
                  { id: 'audio', label: t('stg_audio'), icon: <IconMic size={16} />, tint: '#ff9f0a' },
                  { id: 'language', label: t('stg_language'), icon: <IconGlobe size={15} />, tint: '#10b981' },
                  { id: 'advanced', label: t('stg_advanced'), icon: <IconSettings size={15} />, tint: '#38bdf8' },
                  { id: 'about', label: t('stg_about'), icon: <IconLock size={15} />, tint: '#8e8e93' },
                ].map((row) => {
                  const active = activeSettingsSection === row.id;
                  return (
                    <button
                      key={row.id}
                      type="button"
                      className={`td-settings-nav-item ${active ? 'active' : ''}`}
                      onClick={() => onSelectSettingsSection(row.id)}
                    >
                      <span
                        className="td-settings-nav-ico"
                        style={{
                          background: `color-mix(in oklab, ${row.tint} 18%, transparent)`,
                          color: row.tint,
                        }}
                      >
                        {row.icon}
                      </span>
                      <span className="td-settings-nav-label">{row.label}</span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          <CustomScrollbar
            scrollRef={leftScrollRef}
            variant="list"
            contentVersion={`${activeDockTab}_${visibleChats.length}_${visibleContacts.length}_${calls.length}`}
          />

          {/* Floating Compose Button (tdesktop pencil FAB on hover / focus) */}
          {activeDockTab === 'chats' && (
            <button
              type="button"
              className="td-fab-compose"
              onClick={() => setNewChatModalOpen(true)}
              title="Написать сообщение"
              aria-label="Новый диалог"
            >
              <IconEdit size={18} />
            </button>
          )}
        </div>

        {/* Drag-to-resize right border */}
        <div
          className="td-pane-resizer"
          onMouseDown={(e) => {
            e.preventDefault();
            resizingRef.current = true;
            document.body.style.cursor = 'col-resize';
          }}
          aria-hidden="true"
        />
      </aside>

      {/* Chat List Right-Click Context Menu */}
      {chatCtxMenu && (
        <div
          ref={chatCtxRef}
          className="lg-context-menu"
          style={{ left: chatCtxPos.left, top: chatCtxPos.top }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="ios-context-item"
            onClick={() => {
              handleToggleLocalPin(chatCtxMenu.chat);
              setChatCtxMenu(null);
            }}
          >
            <IconPin size={14} />
            <span>
              {(localPinnedIds[chatCtxMenu.chat.chat_id] ?? chatCtxMenu.chat.is_pinned)
                ? t('unpin_chat')
                : t('pin_chat')}
            </span>
          </button>

          {onForceMarkChatRead && (
            <button
              type="button"
              className="ios-context-item"
              onClick={() => {
                const targetId = chatCtxMenu.chat.chat_id;
                setChatCtxMenu(null);
                onForceMarkChatRead(targetId);
              }}
            >
              <IconDoubleCheck size={14} />
              <span>Пометить прочитанным</span>
            </button>
          )}

          <button
            type="button"
            className="ios-context-item"
            onClick={() => {
              void handleToggleChatMute(chatCtxMenu.chat);
              setChatCtxMenu(null);
            }}
          >
            {chatCtxMenu.chat.is_muted ? <IconBell size={14} /> : <IconBellOff size={14} />}
            <span>{chatCtxMenu.chat.is_muted ? t('unmute_chat') : t('mute_chat')}</span>
          </button>

          <button
            type="button"
            className="ios-context-item"
            onClick={() => {
              const targetId = chatCtxMenu.chat.chat_id;
              setChatCtxMenu(null);
              onSelectChat(targetId);
              onOpenChatInspector?.(targetId);
            }}
          >
            <IconContacts size={14} />
            <span>Информация о чате</span>
          </button>

          {chatCtxMenu.chat.chat_type === 'private' && !chatCtxMenu.chat.is_bot && onStartCall && (
            <button
              type="button"
              className="ios-context-item"
              onClick={() => {
                const c = chatCtxMenu.chat;
                setChatCtxMenu(null);
                onStartCall(c.chat_id, c.title, false);
              }}
            >
              <IconPhone size={14} />
              <span>Позвонить</span>
            </button>
          )}

          {onArchiveChat && chatCtxMenu.chat.chat_id !== profile?.saved_messages_chat_id && (
            <button
              type="button"
              className="ios-context-item"
              onClick={() => {
                const c = chatCtxMenu.chat;
                setChatCtxMenu(null);
                onArchiveChat(c.chat_id, !c.is_archived);
              }}
            >
              <IconArchive size={14} />
              <span>{chatCtxMenu.chat.is_archived ? t('unarchive_chat') : t('archive_chat')}</span>
            </button>
          )}

          {getDraftForChat(chatCtxMenu.chat.chat_id) && onClearDraft && (
            <button
              type="button"
              className="ios-context-item danger"
              onClick={() => {
                onClearDraft(chatCtxMenu.chat.chat_id);
                setChatCtxMenu(null);
              }}
            >
              <IconTrash size={14} />
              <span>Очистить черновик</span>
            </button>
          )}

          {onBlockPeer &&
            chatCtxMenu.chat.chat_type === 'private' &&
            chatCtxMenu.chat.chat_id !== profile?.saved_messages_chat_id && (
              <button
                type="button"
                className="ios-context-item danger"
                onClick={() => {
                  const c = chatCtxMenu.chat;
                  setChatCtxMenu(null);
                  onBlockPeer(c.chat_id, c.title);
                }}
              >
                <IconShield size={14} />
                <span>{t('block_peer')}</span>
              </button>
            )}

          {onLeaveChat &&
            (chatCtxMenu.chat.chat_type === 'group' ||
              chatCtxMenu.chat.chat_type === 'supergroup' ||
              chatCtxMenu.chat.chat_type === 'channel') && (
              <button
                type="button"
                className="ios-context-item danger"
                onClick={() => {
                  const c = chatCtxMenu.chat;
                  setChatCtxMenu(null);
                  onLeaveChat(c.chat_id, c.title, c.chat_type === 'channel');
                }}
              >
                <IconTrash size={14} />
                <span>
                  {chatCtxMenu.chat.chat_type === 'channel' ? 'Покинуть канал' : 'Покинуть группу'}
                </span>
              </button>
            )}
        </div>
      )}

      {/* 3. Slide-out Navigation Drawer (AyuGram / tdesktop MainMenu) */}
      {drawerOpen && (
        <div
          className="td-drawer-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setDrawerOpen(false);
          }}
        >
          <div className="td-drawer" role="dialog" aria-modal="true" aria-label="Главное меню">
            <div className="td-drawer-header">
              <button
                type="button"
                className="td-drawer-avatar-btn"
                onClick={() => {
                  setDrawerOpen(false);
                  onOpenInspector();
                }}
                title="Мой профиль"
              >
                <Avatar
                  src={selfAvatarUrl}
                  placeholderThumb={profile?.avatar_stripped_thumb}
                  idSeed={profile?.user_id || 1}
                  title={profile?.full_name || activeAccount?.display_name || 'Mirage'}
                  size={54}
                  refreshKey={avatarRefreshKey}
                />
              </button>

              <div
                className="td-drawer-user-row"
                onClick={() => setDrawerAccountsOpen((v) => !v)}
              >
                <div style={{ minWidth: 0 }}>
                  <div className="td-drawer-username" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>
                      {profile?.full_name || activeAccount?.display_name || 'Telegram'}
                    </span>
                    {profile?.is_premium && profile?.emoji_status_doc_id_str && apiClient && (
                      <StickerPlayer
                        src={apiClient.getDocumentUrl(profile.emoji_status_doc_id_str)}
                        fallbackSrc={apiClient.getDocumentThumbUrl(profile.emoji_status_doc_id_str)}
                        format="auto"
                        emoji="✨"
                        size={16}
                        playMode="once"
                      />
                    )}
                  </div>
                  <button
                    type="button"
                    className="td-drawer-sub-btn"
                    onClick={(e) => {
                      e.stopPropagation();
                      setDrawerOpen(false);
                      onSelectSettingsSection('privacy');
                    }}
                  >
                    Настройки Mirage
                  </button>
                </div>
                <span className="td-drawer-chevron">
                  {drawerAccountsOpen ? <IconChevronUp size={17} /> : <IconChevronDown size={17} />}
                </span>
              </div>
            </div>

            {drawerAccountsOpen && (
              <div className="td-drawer-accounts">
                {accounts.map((acc) => {
                  const formattedUnread =
                    acc.is_active && unreadTotal > 0
                      ? unreadTotal >= 100_000
                        ? `${(unreadTotal / 1000).toFixed(1)}K`
                        : String(unreadTotal)
                      : null;
                  return (
                    <button
                      key={acc.id}
                      type="button"
                      className={`td-drawer-acc-row ${acc.is_active ? 'active' : ''}`}
                      onClick={() => {
                        setDrawerOpen(false);
                        if (!acc.is_active) onSwitchAccount(acc.id);
                      }}
                    >
                      <span className={`td-drawer-acc-avatar-wrap ${acc.is_active ? 'is-active' : ''}`}>
                        <Avatar
                          src={
                            acc.is_active
                              ? selfAvatarUrl
                              : apiClient?.getAccountAvatarUrl(acc.id, 'small')
                          }
                          placeholderThumb={acc.is_active ? profile?.avatar_stripped_thumb : undefined}
                          idSeed={acc.user_id || acc.display_name.charCodeAt(0) * 19}
                          title={acc.display_name}
                          size={30}
                          refreshKey={avatarRefreshKey}
                        />
                      </span>
                      <span className="td-drawer-acc-name">{acc.display_name}</span>
                      {formattedUnread && (
                        <span className="td-drawer-acc-unread">{formattedUnread}</span>
                      )}
                    </button>
                  );
                })}
                <button
                  type="button"
                  className="td-drawer-acc-row"
                  onClick={() => {
                    setDrawerOpen(false);
                    setAccountMenuOpen(true);
                  }}
                >
                  <span className="td-drawer-plus-badge">
                    <IconPlus size={14} />
                  </span>
                  <span className="td-drawer-acc-name">Добавить аккаунт</span>
                </button>
              </div>
            )}

            <div className="td-drawer-list ios-scroll">
              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  onOpenInspector();
                }}
              >
                <span className="td-drawer-ico"><IconContacts size={18} /></span>
                <span>{t('my_profile')}</span>
              </button>

              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  setCreateChatTitle('');
                  setCreateChatAbout('');
                  setCreateMemberIds([]);
                  setCreateChatMode('group');
                }}
              >
                <span className="td-drawer-ico"><IconUsers size={18} /></span>
                <span>Создать группу</span>
              </button>

              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  setCreateChatTitle('');
                  setCreateChatAbout('');
                  setCreateMemberIds([]);
                  setCreateChatMode('channel');
                }}
              >
                <span className="td-drawer-ico"><IconBroadcast size={18} /></span>
                <span>Создать канал</span>
              </button>

              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  if (onOpenContactsModal) onOpenContactsModal();
                  else onSelectDockTab('contacts');
                }}
              >
                <span className="td-drawer-ico"><IconContacts size={18} /></span>
                <span>{t('contacts')}</span>
              </button>

              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  if (onOpenCallsModal) onOpenCallsModal();
                  else onSelectDockTab('calls');
                }}
              >
                <span className="td-drawer-ico"><IconPhone size={18} /></span>
                <span>{t('calls')}</span>
              </button>

              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  onOpenSavedMessages();
                }}
              >
                <span className="td-drawer-ico"><IconBookmark size={18} /></span>
                <span>{t('favorites')}</span>
              </button>

              {onMarkAllRead && (
                <button
                  type="button"
                  className="td-drawer-item"
                  onClick={() => {
                    setDrawerOpen(false);
                    onMarkAllRead();
                  }}
                >
                  <span className="td-drawer-ico"><IconDoubleCheck size={17} /></span>
                  <span>Прочитать всё на сервере</span>
                </button>
              )}

              <button
                type="button"
                className="td-drawer-item"
                onClick={() => {
                  setDrawerOpen(false);
                  onSelectSettingsSection('profile');
                }}
              >
                <span className="td-drawer-ico"><IconSettings size={18} /></span>
                <span>{t('settings')}</span>
              </button>

              {onToggleThemeMode && (
                <div
                  className="td-drawer-item td-drawer-switch-row"
                  onClick={onToggleThemeMode}
                  role="button"
                  tabIndex={0}
                >
                  <span className="td-drawer-ico"><IconMoon size={18} /></span>
                  <span style={{ flex: 1 }}>{t('night_mode')}</span>
                  <div onClick={(e) => e.stopPropagation()}>
                    <GlassSwitch
                      checked={themeMode !== 'day'}
                      onChange={onToggleThemeMode}
                      ariaLabel={t('night_mode')}
                    />
                  </div>
                </div>
              )}

              <div
                className="td-drawer-item td-drawer-switch-row"
                onClick={onToggleGhostMode}
                role="button"
                tabIndex={0}
              >
                <span className="td-drawer-ico"><IconGhost size={18} /></span>
                <span style={{ flex: 1 }}>{t('ghost_mode')}</span>
                <div onClick={(e) => e.stopPropagation()}>
                  <GlassSwitch
                    checked={ghostModeActive}
                    onChange={onToggleGhostMode}
                    ariaLabel="Режим призрака"
                  />
                </div>
              </div>
            </div>

            <div className="td-drawer-footer">
              <div style={{ fontWeight: 700, color: '#ffffff', fontSize: 13 }}>
                Mirage Desktop
              </div>
              <div>
                <span>Версия {status?.version || '1.0.0'} x64 — </span>
                <button
                  type="button"
                  className="td-drawer-about-link"
                  onClick={() => {
                    setDrawerOpen(false);
                    onSelectSettingsSection('about');
                  }}
                >
                  О программе
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Account Switcher Modal */}
      <AccountMenuPopover
        isOpen={accountMenuOpen}
        onClose={() => setAccountMenuOpen(false)}
        accounts={accounts}
        activeAccount={activeAccount}
        apiClient={apiClient}
        selfAvatarUrl={selfAvatarUrl}
        avatarRefreshKey={avatarRefreshKey}
        onSwitchAccount={onSwitchAccount}
        onRemoveAccount={handleRemoveAccount}
        onAddAccount={handleAddAccount}
        onOpenSavedMessages={onOpenSavedMessages}
        onMarkAllRead={() => onMarkAllRead?.()}
        onLock={() => onLock?.()}
        passcodeEnabled={Boolean(onLock)}
      />

      {createChatMode && (
        <div
          className="td-box-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setCreateChatMode(null);
          }}
        >
          <form
            className="td-box-modal"
            role="dialog"
            aria-modal="true"
            aria-label={createChatMode === 'group' ? 'Создать группу' : 'Создать канал'}
            onSubmit={(e) => void handleCreateGroupOrChannel(e)}
            style={{ padding: 16, gap: 12 }}
          >
            <div className="td-box-header" style={{ padding: 0 }}>
              <span className="td-box-title">
                {createChatMode === 'group' ? 'Создать группу' : 'Создать канал'}
              </span>
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => setCreateChatMode(null)}
                aria-label="Закрыть"
              >
                <IconClose size={15} />
              </button>
            </div>
            <input
              type="text"
              className="ios-input"
              autoFocus
              placeholder={createChatMode === 'group' ? 'Название группы' : 'Название канала'}
              value={createChatTitle}
              onChange={(e) => setCreateChatTitle(e.target.value)}
            />
            {createChatMode === 'channel' ? (
              <input
                type="text"
                className="ios-input"
                placeholder="Описание канала (необязательно)"
                value={createChatAbout}
                onChange={(e) => setCreateChatAbout(e.target.value)}
              />
            ) : (
              <div className="td-box-list ios-scroll" style={{ maxHeight: 220 }}>
                {chats
                  .filter((c) => c.chat_type === 'private' && c.chat_id > 0 && c.chat_id !== profile?.user_id)
                  .slice(0, 60)
                  .map((c) => {
                    const checked = createMemberIds.includes(c.chat_id);
                    return (
                      <label
                        key={c.chat_id}
                        className="td-box-row"
                        style={{ cursor: 'pointer', gap: 10 }}
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() =>
                            setCreateMemberIds((prev) =>
                              checked ? prev.filter((id) => id !== c.chat_id) : [...prev, c.chat_id]
                            )
                          }
                        />
                        <Avatar
                          src={apiClient?.getChatAvatarUrl(c.chat_id, c.photo_id_str ?? c.photo_id, 'small')}
                          idSeed={c.chat_id}
                          title={c.title}
                          size={32}
                        />
                        <span className="td-chat-title-text">{c.title}</span>
                      </label>
                    );
                  })}
              </div>
            )}
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
              <button type="button" className="ios-btn-ghost" onClick={() => setCreateChatMode(null)}>
                Отмена
              </button>
              <button
                type="submit"
                className="ios-btn-primary"
                disabled={
                  creatingChat ||
                  !createChatTitle.trim() ||
                  (createChatMode === 'group' && createMemberIds.length === 0)
                }
              >
                {creatingChat ? 'Создание...' : 'Создать'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* New Chat / Global Telegram User Picker Modal */}
      {newChatModalOpen && (
        <div
          className="td-box-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setNewChatModalOpen(false);
          }}
        >
          <div className="td-box-modal" role="dialog" aria-modal="true" aria-label="Написать сообщение">
            <div className="td-box-header">
              <span className="td-box-title">Написать сообщение</span>
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => setNewChatModalOpen(false)}
                aria-label="Закрыть"
              >
                <IconClose size={15} />
              </button>
            </div>

            <div className="td-box-search-wrap">
              <IconSearch size={15} />
              <input
                type="text"
                autoFocus
                aria-label="Имя или @username"
                placeholder="Имя или @username..."
                value={newChatQuery}
                onChange={(e) => setNewChatQuery(e.target.value)}
              />
            </div>

            <div className="td-box-list ios-scroll" style={{ flex: 1, minHeight: 0, maxHeight: '62vh' }}>
              {newChatLoading ? (
                <div className="td-box-empty">Поиск...</div>
              ) : newChatResults.length === 0 ? (
                <div className="td-box-empty">Ничего не найдено</div>
              ) : (
                newChatResults.map((peer) => (
                  <div
                    key={peer.chat_id}
                    className="td-box-row"
                    onClick={() => {
                      if (chatsByIdMap.has(peer.chat_id)) {
                        onSelectChat(peer.chat_id);
                      } else if (onOpenExternalPeer) {
                        onOpenExternalPeer(peer);
                      } else {
                        onSelectChat(peer.chat_id);
                      }
                      onSelectDockTab('chats');
                      setNewChatModalOpen(false);
                    }}
                  >
                    <Avatar
                      src={apiClient?.getChatAvatarUrl(peer.chat_id, peer.photo_id_str ?? peer.photo_id, 'small')}
                      placeholderThumb={peer.avatar_stripped_thumb}
                      idSeed={peer.chat_id}
                      title={peer.title}
                      size={42}
                      isOnline={peer.chat_type === 'private' && Boolean(peer.is_online)}
                      refreshKey={avatarRefreshKey}
                    />
                    <div className="td-box-row-meta">
                      <div className="td-box-row-title">
                        <span>{renderTextWithAppleEmojis(peer.title, 15, `nc_${peer.chat_id}`)}</span>
                      </div>
                      <div className="td-box-row-sub">
                        {peer.username ? `@${peer.username}` : peer.last_seen_text || peer.chat_type}
                      </div>
                    </div>
                  </div>
                ))
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

export const IosLeftPane = React.memo(IosLeftPaneInner);
