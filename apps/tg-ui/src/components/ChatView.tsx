import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
  AvailableReactionRecord,
  ChatRecord,
  ChatScrollState,
  GifItem,
  MediaRecord,
  MessageEditRecord,
  MessageReactionRecord,
  MessageRecord,
  MirageSettings,
  MusicTrack,
  PeerInfoDetails,
  PinnedMessageSummary,
  ProfileBackdropInfo,
  StarGiftRecord,
  StickerItem,
} from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { CachedImg, useCachedMediaUrl } from './CachedImg';
import { CustomScrollbar } from './CustomScrollbar';
import { ActiveReactionEffect, ReactionsOverlayPortal } from './ReactionsOverlayPortal';
import { SpoilerOverlay } from './SpoilerOverlay';
import { StickerGifPicker } from './StickerGifPicker';
import { PanelErrorBoundary } from './PanelErrorBoundary';
import { LightboxMediaItem, MediaLightbox } from './MediaLightbox';
import { MediaSendModal } from './MediaSendModal';
import { ForwardModal } from './ForwardModal';
import { MessageContextMenu } from './MessageContextMenu';
import { GiftDetailModal } from './GiftDetailModal';
import { resolveGiftMediaUrls } from './GiftCardTile';
import { Avatar } from './Avatar';
import { StickerPlayer } from './StickerPlayer';
import { VoiceNotePlayer, VoiceTranscriptionViewState } from './VoiceNotePlayer';
import { RoundVideoPlayer } from './RoundVideoPlayer';
import { useToast } from './LiquidToast';
import { getCurrentUiLocale, useI18n } from '../utils/i18n';
import { markScrollActivity } from '../utils/scrollActivity';
import {
  getChatsByIdMap,
  getChatsSnapshot,
  getDraftForChat,
  removeUploadProgress,
  setDraftForChat,
  upsertUploadProgress,
  useBlockedPeerIds,
  useChatActiveUploads,
  useChatTypingLabel,
} from '../utils/uiStores';
import { startMicRecording, ActiveRecording } from '../audio/wavRecorder';
import {
  base64ToUint8Array,
  computeTelegramWaveform5Bit,
  decodeWavPcm16Mono,
  encodePcmToOggOpus,
  uint8ArrayToBase64,
} from '../audio/oggOpusEncoder';
import {
  computeLivePresence,
  pauseOtherMediaElements,
  usePresenceClock,
} from '../utils/presenceStatus';
import {
  IconArrowDown,
  IconBell,
  IconBellOff,
  IconCallArrowIn,
  IconCallArrowOut,
  IconCheck,
  IconCheckSquare,
  IconChevronDown,
  IconChevronUp,
  IconClose,
  IconContacts,
  IconDoubleCheck,
  IconDownload,
  IconEdit,
  IconEye,
  IconFile,
  IconForward,
  IconMic,
  IconMoreVertical,
  IconMusic,
  IconPalette,
  IconPanelRight,
  IconPaperclip,
  IconPhone,
  IconPin,
  IconPinnedList,
  IconPlay,
  IconPremiumBadge,
  IconReply,
  IconSearch,
  IconSend,
  IconSendPlane,
  IconSmile,
  IconTranscribe,
  IconTranslate,
  IconTrash,
  IconDeletedMark,
  IconVerifiedBadge,
  IconVideo,
  IconVideoNote,
} from './Icons';
import { AlbumMediaItem, MediaAlbumGrid, computeGroupedLayout } from './MediaAlbumGrid';
import { FormattedText } from './FormattedText';
import { AppleEmoji, renderTextWithAppleEmojis } from './AppleEmoji';
import { StickerPackModal } from './StickerPackModal';
import { RichEmojiComposer, RichEmojiComposerHandle } from './RichEmojiComposer';
import { isAllowedExternalUrl, normalizeExternalUrl, downloadMediaFileSafe, openExternalUrl } from '../utils/openExternal';
import {
  CHAT_THEME_PRESETS,
  ChatThemeWallpaperDrawer,
  PerChatWallpaperOverride,
  readPerChatThemes,
  readPerChatWallpapers,
  savePerChatTheme,
  savePerChatWallpaper,
} from './ChatThemeWallpaperDrawer';
import {
  NAME_COLOR_SWATCHES,
  buildReplyStripeBackground,
} from './ProfileColorEditorModal';
import { ChatExportModal } from './ChatExportModal';
import { compactStack, isScrollDiagEnabled, logScrollDiag } from '../utils/scrollDiag';

interface ChatViewProps {
  chat: ChatRecord | null;
  isSavedMessages?: boolean;
  telegramConnected?: boolean;
  messages: MessageRecord[];
  apiClient: MirageApiClient | null;
  availableReactions?: AvailableReactionRecord[];
  customIcons?: Record<string, string>;
  highlightMessageId?: number | null;
  pinnedEvent?: { chatId: number; messageId: number; unpinned: boolean; tick: number } | null;
  onMessageUpdated?: (msg: MessageRecord) => void;
  onChatUpdated?: (chat: ChatRecord) => void;
  onRefresh?: () => void;
  onLoadOlder?: () => Promise<boolean> | boolean | void;
  hasMoreOlder?: boolean;
  loadingOlder?: boolean;
  onLoadNewer?: () => Promise<boolean> | boolean | void;
  hasMoreNewer?: boolean;
  loadingNewer?: boolean;
  onJumpToLatestTail?: () => Promise<void> | void;
  onJumpToMessage?: (chatId: number, messageId: number) => Promise<boolean>;
  savedScrollState?: ChatScrollState | null;
  onSaveScrollState?: (state: ChatScrollState, immediate?: boolean) => void;
  onNavigateToChat?: (chatId: number, messageId?: number) => void;
  avatarRefreshKey?: number;
  searchTriggerTick?: number;
  settings: MirageSettings;
  wallpaperPreset?: string;
  customWallpaperUrl?: string | null;
  onGlobalWallpaperChange?: (preset: string, customUrl?: string | null) => void;
  onPlayTrack?: (track: MusicTrack, queue?: MusicTrack[]) => void;
  transcriptions?: Record<string, VoiceTranscriptionViewState>;
  onToggleTranscribe?: (chatId: number, messageId: number) => void;
  isInspectorOpen?: boolean;
  onOpenInspector?: () => void;
  onOpenPeerProfile?: (userId: number, title?: string | null) => void;
  onOpenMention?: (username: string) => void;
  onOpenWallpapers?: () => void;
  onLeaveChat?: (chatId: number, title: string, isChannel: boolean) => void;
  onBlockPeer?: (chatId: number, title: string) => void;
  onStartCall?: (peerId: number, peerTitle: string, isVideo?: boolean) => void;
  onVisibleMaxMessageId?: (chatId: number, maxMessageId: number) => void;
  onMarkMediaRead?: (chatId: number, messageId: number) => void;
  onJoinChannel?: (chat: ChatRecord) => Promise<void> | void;
  isSelfPremium?: boolean;
  selfNameColor?: ProfileBackdropInfo | null;
  selfUserId?: number | null;
  selfFullName?: string | null;
  onOpenSelfProfile?: () => void;
}

const SENDER_COLORS = ['#64d2ff', '#ff9f0a', '#30d158', '#bf5af2', '#ff375f', '#5e5ce6'];

function senderColorFor(id?: number | null): string {
  if (!id) return SENDER_COLORS[0];
  return SENDER_COLORS[Math.abs(id) % SENDER_COLORS.length];
}

function formatMessageTime(timestamp: number, showSeconds = false): string {
  const d = new Date(timestamp * 1000);
  return d.toLocaleTimeString(getCurrentUiLocale(), {
    hour: '2-digit',
    minute: '2-digit',
    ...(showSeconds ? { second: '2-digit' } : {}),
  });
}

function formatDateDay(timestamp: number): string {
  const d = new Date(timestamp * 1000);
  const now = new Date();
  if (d.toDateString() === now.toDateString()) return 'Сегодня';
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (d.toDateString() === yesterday.toDateString()) return 'Вчера';
  return d.toLocaleDateString(getCurrentUiLocale(), { day: 'numeric', month: 'long' });
}

function formatVoiceSubtitle(timestamp: number): string {
  const d = new Date(timestamp * 1000);
  const now = new Date();
  const locale = getCurrentUiLocale();
  const timeStr = d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === now.toDateString()) return `сегодня в ${timeStr}`;
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (d.toDateString() === yesterday.toDateString()) return `вчера в ${timeStr}`;
  const dateStr = d.toLocaleDateString(locale, { day: 'numeric', month: 'short' });
  return `${dateStr} в ${timeStr}`;
}

function cleanZalgo(text: string): string {
  return text.replace(/[\u0300-\u036f\u0483-\u0489\u1dc0-\u1dff\ufe20-\ufe2f]{3,}/g, '');
}

function pluralizeRu(n: number, one: string, few: string, many: string): string {
  const abs = Math.abs(n) % 100;
  const rem = abs % 10;
  if (abs > 10 && abs < 20) return many;
  if (rem > 1 && rem < 5) return few;
  if (rem === 1) return one;
  return many;
}

function formatViewsCount(views: number): string {
  if (views >= 1_000_000) {
    return `${(views / 1_000_000).toFixed(1).replace(/\.0$/, '')}M`;
  }
  if (views >= 1_000) {
    return `${(views / 1_000).toFixed(1).replace(/\.0$/, '')}K`;
  }
  return String(views);
}

function formatCallCardDuration(secs?: number | null): string | null {
  if (!secs || secs <= 0) return null;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return m > 0 ? `${m} мин ${s} с` : `${s} с`;
}

const PURE_EMOJI_RE =
  /^(?:[\p{Extended_Pictographic}\u2600-\u27BF](?:\uFE0F|\u200D[\p{Extended_Pictographic}\u2600-\u27BF])*|\s){1,6}$/u;

function countJumboEmojis(text: string): number {
  const trimmed = text.trim();
  if (!trimmed || trimmed.length > 24 || !PURE_EMOJI_RE.test(trimmed)) return 0;
  const intlAny = typeof Intl !== 'undefined' ? (Intl as unknown as {
    Segmenter?: new (
      locale: string,
      opts: { granularity: 'grapheme' }
    ) => { segment: (input: string) => Iterable<{ segment: string }> };
  }) : null;
  if (intlAny?.Segmenter) {
    const seg = new intlAny.Segmenter('ru', { granularity: 'grapheme' });
    const graphemes = Array.from(seg.segment(trimmed)).filter((s) => s.segment.trim().length > 0);
    return graphemes.length >= 1 && graphemes.length <= 3 ? graphemes.length : 0;
  }
  const cp = Array.from(trimmed).filter((ch) => ch.trim().length > 0);
  return cp.length >= 1 && cp.length <= 3 ? cp.length : 0;
}

type StreamEntry =
  | {
      kind: 'single';
      key: string;
      head: MessageRecord;
      captionMsg: MessageRecord;
      items: MessageRecord[];
    }
  | {
      kind: 'album';
      key: string;
      head: MessageRecord;
      captionMsg: MessageRecord;
      items: MessageRecord[];
      views: number | null;
      postAuthor: string | null;
      reactions: MessageReactionRecord[];
    };

interface GroupedDaySection {
  dayId: string;
  dateKey: string;
  dateLabel: string;
  entries: StreamEntry[];
}

type FeedRow =
  | {
      type: 'date';
      key: string;
      dateLabel: string;
    }
  | {
      type: 'entry';
      key: string;
      entry: StreamEntry;
      groupClass: string;
      isFirstInRun: boolean;
      isLastInRun: boolean;
      hasGroupGap: boolean;
    };

function isCenteredServiceEntry(msg: MessageRecord): boolean {
  const k = msg.service_action?.kind;
  return Boolean(k && k !== 'phone_call');
}

function buildFlatFeedRows(sections: GroupedDaySection[]): {
  rows: FeedRow[];
  msgIdToIndex: Map<number, number>;
} {
  const rows: FeedRow[] = [];
  const msgIdToIndex = new Map<number, number>();
  for (const sec of sections) {
    rows.push({
      type: 'date',
      key: `date_${sec.dateKey}`,
      dateLabel: sec.dateLabel,
    });
    for (let idx = 0; idx < sec.entries.length; idx++) {
      const entry = sec.entries[idx];
      const msg = entry.head;
      const prevEntry = idx > 0 ? sec.entries[idx - 1] : null;
      const nextEntry = idx < sec.entries.length - 1 ? sec.entries[idx + 1] : null;
      const curCentered = isCenteredServiceEntry(msg);
      const sameSenderAsPrev =
        !curCentered &&
        Boolean(prevEntry) &&
        !isCenteredServiceEntry(prevEntry!.head) &&
        prevEntry!.head.is_outgoing === msg.is_outgoing &&
        (prevEntry!.head.sender_id ?? null) === (msg.sender_id ?? null) &&
        Math.abs(msg.sent_at - prevEntry!.head.sent_at) <= 600;
      const sameSenderAsNext =
        !curCentered &&
        Boolean(nextEntry) &&
        !isCenteredServiceEntry(nextEntry!.head) &&
        nextEntry!.head.is_outgoing === msg.is_outgoing &&
        (nextEntry!.head.sender_id ?? null) === (msg.sender_id ?? null) &&
        Math.abs(nextEntry!.head.sent_at - msg.sent_at) <= 600;
      const isFirstInRun = !sameSenderAsPrev;
      const isLastInRun = !sameSenderAsNext;
      const groupClass =
        isFirstInRun && isLastInRun
          ? 'group-single'
          : isFirstInRun
            ? 'group-first'
            : isLastInRun
              ? 'group-last'
              : 'group-mid';
      const rowIdx = rows.length;
      rows.push({
        type: 'entry',
        key: entry.key,
        entry,
        groupClass,
        isFirstInRun,
        isLastInRun,
        hasGroupGap: isFirstInRun && idx > 0,
      });
      for (const item of entry.items) {
        msgIdToIndex.set(item.message_id, rowIdx);
      }
    }
  }
  return { rows, msgIdToIndex };
}

function estimateFeedRowHeight(row: FeedRow | undefined): number {
  if (!row) return 54;
  if (row.type === 'date') return 38;
  const { entry } = row;
  const msg = entry.head;
  const captionMsg = entry.captionMsg;
  if (msg.service_action) {
    if (msg.service_action.kind === 'phone_call') return 68;
    if (msg.service_action.kind === 'star_gift' || msg.service_action.kind === 'gift_premium') return 224;
    return 36;
  }
  let h = row.hasGroupGap ? 20 : 10;
  if (entry.kind === 'album') {
    const layout = computeGroupedLayout(
      entry.items.map((it) => ({
        width: it.media_width ?? null,
        height: it.media_height ?? null,
      }))
    );
    h += layout.totalHeight + 6;
  } else if (msg.has_media && !msg.web_page) {
    if (msg.media_kind === 'sticker') h += 184;
    else if (msg.media_kind === 'round_video') h += 250;
    else if (msg.media_kind === 'voice') h += 64;
    else if (msg.media_width && msg.media_height && msg.media_width > 0 && msg.media_height > 0) {
      const ratio = Math.max(0.45, Math.min(2.4, msg.media_width / msg.media_height));
      const boxW = Math.min(408, Math.max(220, msg.media_width));
      h += Math.min(420, Math.max(120, Math.round(boxW / ratio))) + 8;
    } else if (msg.media_kind === 'photo' || msg.media_kind === 'video' || msg.media_kind === 'gif') {
      h += 250;
    } else {
      h += 60;
    }
  }
  if (msg.reply_to_msg_id) h += 50;
  if (msg.web_page) h += msg.web_page.is_small_media ? 88 : 210;
  const textLen = captionMsg.text?.length ?? 0;
  if (textLen > 0 && msg.media_kind !== 'sticker') {
    h += Math.max(24, Math.ceil(textLen / 42) * 19 + 8);
  }
  if ((entry.kind === 'album' ? entry.reactions.length : msg.reactions?.length || 0) > 0) {
    h += 28;
  }
  return Math.max(42, h);
}

function isAlbumMediaKind(kind?: string | null): boolean {
  return kind === 'photo' || kind === 'video' || kind === 'gif';
}

function buildDaySections(messages: MessageRecord[]): GroupedDaySection[] {
  const stream: StreamEntry[] = [];
  let i = 0;
  while (i < messages.length) {
    const first = messages[i];
    const gid = first.grouped_id_str?.trim() || (first.grouped_id ? String(first.grouped_id) : '');
    if (gid && first.has_media && isAlbumMediaKind(String(first.media_kind || ''))) {
      const group: MessageRecord[] = [first];
      let j = i + 1;
      while (j < messages.length) {
        const cand = messages[j];
        const cgid = cand.grouped_id_str?.trim() || (cand.grouped_id ? String(cand.grouped_id) : '');
        if (
          cgid === gid &&
          cand.is_outgoing === first.is_outgoing &&
          cand.has_media &&
          isAlbumMediaKind(String(cand.media_kind || '')) &&
          formatDateDay(cand.sent_at) === formatDateDay(first.sent_at)
        ) {
          group.push(cand);
          j++;
        } else {
          break;
        }
      }
      if (group.length >= 2) {
        const captionMsg = group.find((m) => m.text.trim().length > 0) || group[0];
        let bestViews: number | null = null;
        let postAuthor: string | null = null;
        let bestReactions: MessageReactionRecord[] = [];
        for (const m of group) {
          if (m.views != null && (bestViews === null || m.views > bestViews)) {
            bestViews = m.views;
          }
          if (!postAuthor && m.post_author) {
            postAuthor = m.post_author;
          }
          if (bestReactions.length === 0 && m.reactions && m.reactions.length > 0) {
            bestReactions = m.reactions;
          }
        }
        stream.push({
          kind: 'album',
          key: `alb_${gid}_${first.message_id}`,
          head: first,
          captionMsg,
          items: group,
          views: bestViews,
          postAuthor,
          reactions: bestReactions,
        });
        i = j;
        continue;
      }
    }
    stream.push({
      kind: 'single',
      key: `msg_${first.message_id}`,
      head: first,
      captionMsg: first,
      items: [first],
    });
    i++;
  }

  const sections: GroupedDaySection[] = [];
  for (const entry of stream) {
    const label = formatDateDay(entry.head.sent_at);
    const dayId = new Date(entry.head.sent_at * 1000).toDateString();
    const last = sections[sections.length - 1];
    if (!last || last.dayId !== dayId) {
      sections.push({ dayId, dateKey: `${dayId}_${entry.head.message_id}`, dateLabel: label, entries: [entry] });
    } else {
      last.entries.push(entry);
    }
  }
  return sections;
}

function formatSizeHuman(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function computeOptimisticReactions(
  existing: MessageReactionRecord[] | undefined,
  emoji: string | null | undefined,
  customEmojiId: number | string | null | undefined,
  remove: boolean,
  maxReactions = 3
): MessageReactionRecord[] {
  const out = (existing || []).map((r) => ({ ...r }));
  const ceStr =
    customEmojiId !== null && customEmojiId !== undefined ? String(customEmojiId) : null;
  const matchIdx = (r: MessageReactionRecord) =>
    ceStr
      ? (r.custom_emoji_id_str || (r.custom_emoji_id ? String(r.custom_emoji_id) : null)) === ceStr
      : !r.custom_emoji_id && !r.custom_emoji_id_str && r.emoji === emoji;
  const idx = out.findIndex(matchIdx);
  if (remove) {
    if (idx >= 0 && out[idx].chosen) {
      out[idx].chosen = false;
      out[idx].count = Math.max(0, out[idx].count - 1);
    }
    return out.filter((r) => r.count > 0);
  }
  const willAdd = idx < 0 || !out[idx].chosen;
  if (willAdd) {
    // Telegram official limit: 3 chosen reactions for Premium, 1 for regular user.
    const chosenIndices = out
      .map((r, i) => (r.chosen ? i : -1))
      .filter((i) => i >= 0);
    while (chosenIndices.length >= Math.max(1, maxReactions)) {
      const oldestIdx = chosenIndices.shift()!;
      out[oldestIdx].chosen = false;
      out[oldestIdx].count = Math.max(0, out[oldestIdx].count - 1);
    }
  }
  if (idx >= 0) {
    if (out[idx].chosen) {
      out[idx].chosen = false;
      out[idx].count = Math.max(0, out[idx].count - 1);
    } else {
      out[idx].chosen = true;
      out[idx].count += 1;
    }
  } else if (emoji || ceStr) {
    out.push({
      emoji: emoji || '✨',
      custom_emoji_id: typeof customEmojiId === 'number' ? customEmojiId : null,
      custom_emoji_id_str: ceStr,
      count: 1,
      chosen: true,
    });
  }
  return out.filter((r) => r.count > 0);
}

const ProgressivePhoto = React.memo<{
  mediaUrl: string;
  thumbUrl?: string;
  alt: string;
  width?: number | null;
  height?: number | null;
  fullBleed?: boolean;
  onRetry: () => void;
  onOpen: () => void;
}>(({ mediaUrl, thumbUrl, alt, width, height, fullBleed = false, onRetry, onOpen }) => {
  const full = useCachedMediaUrl(mediaUrl, { negativeOn404: false });
  const thumb = useCachedMediaUrl(thumbUrl, {
    negativeOn404: true,
    enabled: Boolean(thumbUrl) && !full.resolvedUrl,
  });

  const frameStyle = useMemo<React.CSSProperties | undefined>(() => {
    if (width && height && width > 0 && height > 0) {
      const ratio = Math.max(0.45, Math.min(2.4, width / height));
      const maxBoxW = 408;
      const boxW = fullBleed ? maxBoxW : Math.min(maxBoxW, Math.max(220, width));
      const boxH = Math.round(boxW / ratio);
      return {
        width: fullBleed ? '100%' : boxW,
        maxWidth: '100%',
        aspectRatio: `${width} / ${height}`,
        maxHeight: Math.min(430, Math.max(120, boxH)),
      };
    }
    if (!full.resolvedUrl) {
      return {
        width: fullBleed ? '100%' : 280,
        maxWidth: '100%',
        aspectRatio: '4 / 3',
      };
    }
    return fullBleed ? { width: '100%' } : undefined;
  }, [width, height, fullBleed, full.resolvedUrl]);

  if (full.errored && !thumb.resolvedUrl && (!thumbUrl || thumb.errored)) {
    return (
      <button
        type="button"
        className="ios-media-fallback-tile"
        onClick={(e) => {
          e.stopPropagation();
          full.retry();
          thumb.retry();
          onRetry();
        }}
      >
        <span>Загрузить фото повторно</span>
      </button>
    );
  }

  const hasContent = Boolean(full.resolvedUrl || thumb.resolvedUrl);

  return (
    <div
      className={`ios-photo-frame ${hasContent ? 'has-content' : 'is-pending'}`}
      style={frameStyle}
      onClick={(e) => {
        e.stopPropagation();
        onOpen();
      }}
    >
      {thumb.resolvedUrl && !full.resolvedUrl && (
        <img
          src={thumb.resolvedUrl}
          alt={alt}
          decoding="async"
          className={`ios-media-photo-thumb ${full.errored ? 'sharp' : ''}`}
        />
      )}
      {full.resolvedUrl && (
        <img
          src={full.resolvedUrl}
          alt={alt}
          decoding="async"
          className="ios-media-photo-full is-loaded"
        />
      )}
      {full.errored && thumb.resolvedUrl && (
        <button
          type="button"
          className="ios-photo-retry-chip"
          onClick={(e) => {
            e.stopPropagation();
            full.retry();
            onRetry();
          }}
        >
          HD
        </button>
      )}
    </div>
  );
});

const CachedVideoPlayer: React.FC<{
  src: string;
  thumbUrl?: string;
  preload: 'metadata' | 'none';
  width?: number | null;
  height?: number | null;
  onOpenLightbox: () => void;
}> = ({ src, thumbUrl, preload, width, height, onOpenLightbox }) => {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const poster = useCachedMediaUrl(thumbUrl, {
    negativeOn404: true,
    enabled: Boolean(thumbUrl),
  });
  const mediaBoxStyle = useMemo<React.CSSProperties>(() => {
    if (width && height && width > 0 && height > 0) {
      return {
        width: Math.min(408, Math.max(220, width)),
        maxWidth: '100%',
        aspectRatio: `${width} / ${height}`,
        maxHeight: 430,
      };
    }
    return { width: '100%', aspectRatio: '16 / 9' };
  }, [width, height]);
  useEffect(() => {
    return () => {
      const el = videoRef.current;
      if (el) {
        try {
          el.pause();
          el.removeAttribute('src');
          el.load();
        } catch {
          // ignore cleanup errors
        }
      }
    };
  }, []);
  return (
    <div style={{ width: '100%' }} onClick={(e) => e.stopPropagation()}>
      <video
        ref={videoRef}
        src={src}
        poster={poster.resolvedUrl || undefined}
        controls
        preload={preload}
        playsInline
        onPlay={(e) => pauseOtherMediaElements(e.currentTarget)}
        className="ios-media-video"
        style={mediaBoxStyle}
      />
      <button
        type="button"
        style={{
          border: 'none',
          background: 'transparent',
          color: 'rgba(255,255,255,0.68)',
          fontSize: 11,
          cursor: 'pointer',
          padding: 0,
          marginBottom: 2,
        }}
        onClick={() => {
          if (videoRef.current && !videoRef.current.paused) {
            try {
              videoRef.current.pause();
            } catch {
              // ignore
            }
          }
          onOpenLightbox();
        }}
      >
        На весь экран
      </button>
    </div>
  );
};

const CachedRoundVideo: React.FC<{
  src: string;
  thumbUrl?: string;
  durationSecs?: number | null;
  trackId?: string;
  onPlayGlobal?: (trackId: string) => void;
  outgoing?: boolean;
  mediaUnread?: boolean;
}> = ({ src, thumbUrl, durationSecs, trackId, onPlayGlobal, outgoing = false, mediaUnread = false }) => {
  const poster = useCachedMediaUrl(thumbUrl, {
    negativeOn404: true,
    enabled: Boolean(thumbUrl),
  });
  return (
    <RoundVideoPlayer
      src={src}
      poster={poster.resolvedUrl || undefined}
      durationSecs={durationSecs}
      trackId={trackId}
      onPlayGlobal={onPlayGlobal}
      outgoing={outgoing}
      mediaUnread={mediaUnread}
    />
  );
};

const gifObserverCallbacks = new Map<Element, (inView: boolean) => void>();
let sharedGifObserver: IntersectionObserver | null = null;

function observeGifVisibility(el: Element, cb: (inView: boolean) => void): () => void {
  gifObserverCallbacks.set(el, cb);
  if (!sharedGifObserver && typeof IntersectionObserver !== 'undefined') {
    sharedGifObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const fn = gifObserverCallbacks.get(entry.target);
          if (fn) fn(entry.isIntersecting);
        }
      },
      { threshold: 0.05 }
    );
  }
  sharedGifObserver?.observe(el);
  return () => {
    gifObserverCallbacks.delete(el);
    sharedGifObserver?.unobserve(el);
  };
}

const GifVideoLoop = React.memo<{
  src: string;
  poster?: string;
  width?: number | null;
  height?: number | null;
  onClick: () => void;
}>(({ src, poster, width, height, onClick }) => {
  const ref = useRef<HTMLVideoElement | null>(null);
  const inViewRef = useRef(true);

  const gifBoxStyle = useMemo<React.CSSProperties>(() => {
    if (width && height && width > 0 && height > 0) {
      return {
        width: Math.min(408, Math.max(180, width)),
        maxWidth: '100%',
        aspectRatio: `${width} / ${height}`,
        maxHeight: 380,
      };
    }
    return { width: '100%', aspectRatio: '4 / 3' };
  }, [width, height]);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const syncPlayback = () => {
      if (document.hidden || !inViewRef.current) {
        if (!el.paused) el.pause();
      } else if (el.paused) {
        void el.play().catch(() => {});
      }
    };
    const unobserve = observeGifVisibility(el, (visible) => {
      inViewRef.current = visible;
      syncPlayback();
    });
    document.addEventListener('visibilitychange', syncPlayback);
    return () => {
      unobserve();
      document.removeEventListener('visibilitychange', syncPlayback);
      if (!el.paused) el.pause();
      el.removeAttribute('src');
      el.load();
    };
  }, [src]);

  return (
    <video
      ref={ref}
      src={src}
      poster={poster}
      preload="metadata"
      autoPlay
      loop
      muted
      playsInline
      className="ios-media-video"
      style={gifBoxStyle}
      onClick={onClick}
    />
  );
});

interface FeedRowItemProps {
  row: Extract<FeedRow, { type: 'entry' }>;
  chat: ChatRecord;
  rowMedia?: MediaRecord[] | null;
  albumMediaList?: (MediaRecord[] | undefined)[] | null;
  mediaRetryCount?: number;
  replyTarget?: MessageRecord | null;
  rowTranscription?: VoiceTranscriptionViewState | null;
  senderChat?: ChatRecord;
  fwdChatTitle?: string | null;
  apiClient: MirageApiClient | null;
  isGroupChat: boolean;
  isBroadcastChannel: boolean;
  isSavedMessages: boolean;
  selectionMode: boolean;
  isChecked: boolean;
  isHighlighted: boolean;
  isReplyFlash: boolean;
  isSpoilerRevealed: boolean;
  freshMsgIdsRef: React.MutableRefObject<Set<number>>;
  onRevealSpoiler: (messageId: number) => void;
  settings: MirageSettings;
  avatarRefreshKey: number;
  selfNameColor?: ProfileBackdropInfo | null;
  selfUserId?: number | null;
  selfFullName?: string | null;
  onOpenSelfProfile?: () => void;
  activeBurstSlug: string | null;
  translatedEntry?: { text: string; lang: string } | null;
  isTranslating?: boolean;
  onToggleSelect: (msgId: number) => void;
  onContextMenu: (x: number, y: number, msg: MessageRecord) => void;
  onForwardMsg: (msg: MessageRecord) => void;
  onScrollToMessage: (messageId: number) => void;
  onNavigateToChat?: (chatId: number, messageId?: number) => void;
  onRetryMedia: (messageId: number) => void;
  onOpenLightbox: (state: LightboxMediaItem) => void;
  onOpenGiftModal: (gift: StarGiftRecord) => void;
  onOpenStickerPack: (target: {
    documentId: string;
    chatId?: number | null;
    messageId?: number | null;
    emoji?: string;
  }) => void;
  onOpenPeerProfile?: (userId: number, title?: string | null) => void;
  onOpenMention?: (username: string) => void;
  onStartCall?: (peerId: number, peerTitle: string, isVideo?: boolean) => void;
  onPlayTrack?: (track: MusicTrack, queue?: MusicTrack[]) => void;
  onPlayVoiceMsg?: (msg: MessageRecord) => void;
  onPlayRoundVideoMsg?: (msg: MessageRecord) => void;
  onToggleTranscribe?: (chatId: number, messageId: number) => void;
  onToggleReaction: (
    msg: MessageRecord,
    target: { emoji?: string | null; custom_emoji_id?: number | string | null },
    currentlyChosen: boolean,
    anchorEl?: HTMLElement | null
  ) => void;
  onOpenEditHistory: (msg: MessageRecord) => void;
}

function areFeedRowPropsEqual(prev: FeedRowItemProps, next: FeedRowItemProps): boolean {
  if (prev.row !== next.row) {
    if (
      prev.row.entry.head !== next.row.entry.head ||
      prev.row.groupClass !== next.row.groupClass ||
      prev.row.isFirstInRun !== next.row.isFirstInRun ||
      prev.row.isLastInRun !== next.row.isLastInRun ||
      prev.row.hasGroupGap !== next.row.hasGroupGap ||
      prev.row.entry.items.length !== next.row.entry.items.length
    ) {
      return false;
    }
    for (let i = 0; i < prev.row.entry.items.length; i++) {
      if (prev.row.entry.items[i] !== next.row.entry.items[i]) return false;
    }
  }
  if (prev.albumMediaList !== next.albumMediaList) {
    if (!prev.albumMediaList || !next.albumMediaList || prev.albumMediaList.length !== next.albumMediaList.length) {
      return false;
    }
    for (let i = 0; i < prev.albumMediaList.length; i++) {
      if (prev.albumMediaList[i] !== next.albumMediaList[i]) return false;
    }
  }
  return (
    prev.chat.chat_id === next.chat.chat_id &&
    prev.chat.chat_type === next.chat.chat_type &&
    prev.chat.title === next.chat.title &&
    prev.chat.read_outbox_max_id === next.chat.read_outbox_max_id &&
    prev.chat.read_inbox_max_id === next.chat.read_inbox_max_id &&
    prev.chat.photo_id_str === next.chat.photo_id_str &&
    prev.chat.photo_id === next.chat.photo_id &&
    prev.chat.can_send_messages === next.chat.can_send_messages &&
    prev.rowMedia === next.rowMedia &&
    prev.mediaRetryCount === next.mediaRetryCount &&
    prev.replyTarget === next.replyTarget &&
    prev.rowTranscription === next.rowTranscription &&
    prev.senderChat === next.senderChat &&
    prev.fwdChatTitle === next.fwdChatTitle &&
    prev.isChecked === next.isChecked &&
    prev.isHighlighted === next.isHighlighted &&
    prev.isReplyFlash === next.isReplyFlash &&
    prev.isSpoilerRevealed === next.isSpoilerRevealed &&
    prev.selectionMode === next.selectionMode &&
    prev.activeBurstSlug === next.activeBurstSlug &&
    prev.translatedEntry === next.translatedEntry &&
    prev.isTranslating === next.isTranslating &&
    prev.avatarRefreshKey === next.avatarRefreshKey &&
    prev.selfNameColor === next.selfNameColor &&
    prev.settings === next.settings &&
    prev.apiClient === next.apiClient
  );
}

function resolveMessageMediaUrls(
  apiClient: MirageApiClient | null,
  m: MessageRecord,
  records: MediaRecord[] | undefined,
  retryN: number
) {
  const rawMediaUrl = apiClient
    ? records && records.length > 0
      ? apiClient.getMediaUrl(records[0].id)
      : apiClient.getMessageMediaUrl(m.chat_id, m.message_id)
    : null;
  const mediaUrl =
    rawMediaUrl && retryN > 0
      ? `${rawMediaUrl}${rawMediaUrl.includes('?') ? '&' : '?'}_r=${retryN}`
      : rawMediaUrl;
  const streamUrl = apiClient && mediaUrl ? apiClient.resolveStreamUrl(mediaUrl) : mediaUrl;
  const thumbUrl = apiClient
    ? apiClient.getMessageThumbUrl(m.chat_id, m.message_id)
    : undefined;
  return { records, mediaUrl, streamUrl, thumbUrl };
}

const FeedRowItem = React.memo<FeedRowItemProps>(({
  row,
  chat,
  rowMedia = null,
  albumMediaList = null,
  mediaRetryCount = 0,
  replyTarget = null,
  rowTranscription = null,
  senderChat,
  fwdChatTitle = null,
  apiClient,
  isGroupChat,
  isBroadcastChannel,
  isSavedMessages,
  selectionMode,
  isChecked,
  isHighlighted,
  isReplyFlash,
  isSpoilerRevealed,
  freshMsgIdsRef,
  onRevealSpoiler,
  settings,
  avatarRefreshKey,
  selfNameColor,
  selfUserId = null,
  selfFullName = null,
  onOpenSelfProfile,
  activeBurstSlug,
  translatedEntry,
  isTranslating = false,
  onToggleSelect,
  onContextMenu,
  onForwardMsg,
  onScrollToMessage,
  onNavigateToChat,
  onRetryMedia,
  onOpenLightbox,
  onOpenGiftModal,
  onOpenStickerPack,
  onOpenPeerProfile,
  onOpenMention,
  onStartCall,
  onPlayTrack,
  onPlayVoiceMsg,
  onPlayRoundVideoMsg,
  onToggleTranscribe,
  onToggleReaction,
  onOpenEditHistory,
}) => {
  const { showToast } = useToast();
  const { entry, groupClass, isFirstInRun, isLastInRun, hasGroupGap } = row;
  const msg = entry.head;
  const captionMsg = entry.captionMsg;
  const svc = msg.service_action;
  const isAlbum = entry.kind === 'album';

  // Hooks MUST run unconditionally at the top of FeedRowItem before any early returns!
  const albumItems = useMemo<AlbumMediaItem[]>(() => {
    if (!isAlbum) return [];
    return entry.items
      .map((it, idx) => {
        const recs = idx === 0 ? rowMedia ?? undefined : albumMediaList?.[idx];
        const resolved = resolveMessageMediaUrls(apiClient, it, recs, mediaRetryCount);
        if (!resolved.mediaUrl) return null;
        return {
          msg: it,
          mediaUrl: resolved.mediaUrl,
          thumbUrl: resolved.thumbUrl,
          isVideo: it.media_kind === 'video' || it.media_kind === 'gif',
          durationSecs: it.media_duration_secs ?? null,
          width: it.media_width ?? null,
          height: it.media_height ?? null,
        } as AlbumMediaItem;
      })
      .filter((x): x is AlbumMediaItem => x !== null);
  }, [isAlbum, entry.items, rowMedia, albumMediaList, apiClient, mediaRetryCount]);

  const handleOpenAlbumItem = useCallback(
    (it: AlbumMediaItem) => {
      onOpenLightbox({
        url: it.mediaUrl,
        thumbUrl: it.thumbUrl,
        kind: it.isVideo ? 'video' : 'photo',
        fileName: it.msg.media_file_name || undefined,
        caption: it.msg.text || undefined,
        date: it.msg.sent_at,
        messageId: it.msg.message_id,
      });
    },
    [onOpenLightbox]
  );

  const handleContextMenuAlbumItem = useCallback(
    (e: React.MouseEvent, m: MessageRecord) => {
      onContextMenu(e.clientX, e.clientY, m);
    },
    [onContextMenu]
  );

  // 1. Centered Service Action Cards (StarGift, GiftPremium, PinMessage, GroupCall, Service)
  if (svc && svc.kind !== 'phone_call') {
    if ((svc.kind === 'star_gift' || svc.kind === 'gift_premium' || svc.kind === 'gift_stars') && svc.gift) {
      const g = svc.gift;
      const gm = resolveGiftMediaUrls(g, apiClient);
      return (
        <div
          id={`msg-bubble-${msg.message_id}`}
          data-msg-id={msg.message_id}
          className="td-service-row"
        >
          <div
            className="td-service-gift-card"
            onClick={() => onOpenGiftModal(g)}
            role="button"
            tabIndex={0}
          >
            <StickerPlayer
              src={gm.stickerSrc}
              fallbackSrc={gm.stickerThumbSrc}
              format="auto"
              emoji={g.emoji || '🎁'}
              size={92}
              lazy
              playMode="once"
            />
            <div className="td-service-gift-title">
              {msg.is_outgoing ? `Вы отправили подарок` : `${g.from_name || chat.title} прислал(а) подарок`}
            </div>
            {g.message && <div className="td-service-gift-sub">«{g.message}»</div>}
            <span className="td-service-gift-btn">Посмотреть</span>
          </div>
        </div>
      );
    }

    const pillLabel =
      svc.kind === 'pin_message'
        ? `${msg.sender_name || (msg.is_outgoing ? 'Вы' : chat.title)} закрепил(а) сообщение`
        : msg.text || 'Сервисное уведомление';
    return (
      <div
        id={`msg-bubble-${msg.message_id}`}
        data-msg-id={msg.message_id}
        className="td-service-row"
      >
        <span className="td-service-pill">{pillLabel}</span>
      </div>
    );
  }

  // 2. tdesktop PhoneCall Bubble Card (240px)
  if (svc && svc.kind === 'phone_call') {
    const dur = formatCallCardDuration(svc.duration_secs);
    const titleStr = svc.is_missed
      ? msg.is_outgoing
        ? 'Отменённый звонок'
        : 'Пропущенный звонок'
      : svc.is_video
        ? msg.is_outgoing
          ? 'Исходящий видеозвонок'
          : 'Входящий видеозвонок'
        : msg.is_outgoing
          ? 'Исходящий звонок'
          : 'Входящий звонок';

    return (
      <div
        id={`msg-bubble-${msg.message_id}`}
        data-msg-id={msg.message_id}
        className={`ios-msg-row ${msg.is_outgoing ? 'outgoing' : 'incoming'} ${hasGroupGap ? 'has-group-gap' : ''}`}
      >
        <div className={`ios-bubble ${msg.is_outgoing ? 'outgoing' : 'incoming'} ${groupClass} td-call-bubble`}>
          <div className="td-call-bubble-left">
            <div className="td-call-bubble-title">{titleStr}</div>
            <div className="td-call-bubble-sub">
              <span style={{ color: svc.is_missed ? 'var(--tg-red)' : 'var(--tg-green)', display: 'inline-flex' }}>
                {msg.is_outgoing ? <IconCallArrowOut size={13} /> : <IconCallArrowIn size={13} />}
              </span>
              <span>
                {formatMessageTime(msg.sent_at)}
                {dur ? `, ${dur}` : ''}
              </span>
            </div>
          </div>
          <button
            type="button"
            className="td-call-bubble-btn"
            title="Перезвонить"
            onClick={(e) => {
              e.stopPropagation();
              onStartCall?.(chat.chat_id, chat.title, Boolean(svc.is_video));
            }}
          >
            {svc.is_video ? <IconVideo size={18} /> : <IconPhone size={18} />}
          </button>
        </div>
      </div>
    );
  }

  const { records, mediaUrl, streamUrl, thumbUrl } = resolveMessageMediaUrls(
    apiClient,
    msg,
    rowMedia ?? undefined,
    mediaRetryCount
  );
  const rawDisplayText = settings.privacy.filter_zalgo_text
    ? cleanZalgo(captionMsg.text)
    : captionMsg.text;
  const safeBubbleText =
    rawDisplayText.trim().length > 0
      ? rawDisplayText
      : !msg.has_media && !isAlbum && !msg.web_page
        ? 'Сообщение'
        : '';
  const replySwatch: string[] | null = (() => {
    const useSelf = Boolean(replyTarget?.is_outgoing && selfNameColor?.color_id != null);
    if (useSelf && selfNameColor) {
      if (selfNameColor.bg_colors && selfNameColor.bg_colors.length > 0) {
        return selfNameColor.bg_colors;
      }
      return NAME_COLOR_SWATCHES.find((s) => s.id === selfNameColor.color_id)?.colors ?? null;
    }
    if (replyTarget?.sender_id != null) {
      const idx = 7 + (Math.abs(replyTarget.sender_id) % 14);
      return NAME_COLOR_SWATCHES[idx]?.colors ?? null;
    }
    return null;
  })();
  const replyColor = replySwatch?.[0] || senderColorFor(replyTarget?.sender_id ?? msg.reply_to_msg_id);
  const replyStripeBg = buildReplyStripeBackground(replySwatch || [replyColor]);
  const replyThumbUrl =
    replyTarget &&
    replyTarget.has_media &&
    (replyTarget.media_kind === 'photo' ||
      replyTarget.media_kind === 'video' ||
      replyTarget.media_kind === 'gif' ||
      replyTarget.media_kind === 'round_video') &&
    apiClient
      ? apiClient.getMessageThumbUrl(replyTarget.chat_id, replyTarget.message_id)
      : null;

  const isSticker = !isAlbum && msg.has_media && msg.media_kind === 'sticker';
  const isRoundVideo = !isAlbum && msg.has_media && msg.media_kind === 'round_video';
  const isFresh = freshMsgIdsRef.current.has(msg.message_id);
  const spoilerLocked = Boolean(msg.has_media_spoiler && !isSpoilerRevealed);

  // Sticker shared document fast-path (avoids slow per-message media semaphore & blank shimmers!)
  const stickerDocUrl =
    isSticker && msg.document_id_str && apiClient
      ? apiClient.getDocumentUrl(msg.document_id_str)
      : mediaUrl;
  const stickerThumbUrl =
    isSticker && msg.document_id_str && apiClient
      ? apiClient.getDocumentThumbUrl(msg.document_id_str)
      : thumbUrl;

  const reactions = isAlbum ? entry.reactions : msg.reactions || [];
  const viewsCount = isAlbum ? entry.views : msg.views ?? null;
  const postAuthor = isAlbum ? entry.postAuthor : msg.post_author ?? null;
  const fwdName = entry.items.find((it) => it.fwd_from_name || it.fwd_from_chat_id);
  const showWebPageInsteadOfTopPhoto = Boolean(
    !isAlbum && msg.web_page && !msg.web_page.has_document
  );

  const jumboCount =
    !msg.has_media &&
    !isAlbum &&
    !msg.web_page &&
    !msg.reply_to_msg_id &&
    !fwdName &&
    !isBroadcastChannel &&
    (captionMsg.entities?.length ?? 0) === 0
      ? countJumboEmojis(safeBubbleText)
      : 0;
  const isJumboEmoji = jumboCount > 0;

  const hasBlockEntity = Boolean(
    captionMsg.entities?.some((ent) => ent.kind === 'blockquote' || ent.kind === 'pre')
  );
  const hasWebPage = Boolean(!isAlbum && msg.web_page);
  const voiceTranscriptionState = rowTranscription;
  const isVoiceInlineMeta =
    msg.media_kind === 'voice' &&
    Boolean(mediaUrl) &&
    !safeBubbleText &&
    reactions.length === 0 &&
    !voiceTranscriptionState?.expanded;
  const isDocFileImage =
    msg.media_kind === 'document' &&
    (/\.(png|jpe?g|webp|gif)$/i.test(msg.media_file_name || '') ||
      (records?.[0]?.mime_type || '').startsWith('image/'));
  const isDocInlineMeta =
    msg.media_kind === 'document' &&
    Boolean(mediaUrl) &&
    !isDocFileImage &&
    !safeBubbleText &&
    reactions.length === 0 &&
    !msg.web_page;
  const inlineFooterAllowed =
    Boolean(safeBubbleText) &&
    !isSticker &&
    !isJumboEmoji &&
    reactions.length === 0 &&
    !isBroadcastChannel &&
    !hasBlockEntity &&
    !hasWebPage &&
    !isTranslating &&
    !translatedEntry;

  const isBareVisualOverlay =
    !inlineFooterAllowed &&
    (isSticker ||
      isJumboEmoji ||
      (!safeBubbleText &&
        reactions.length === 0 &&
        !hasWebPage &&
        (isAlbum ||
          msg.media_kind === 'photo' ||
          msg.media_kind === 'gif' ||
          (isRoundVideo && !voiceTranscriptionState?.expanded))));

  // tdesktop inline lowercase "изменено" (normalizes old verbose "Изменено" default)
  const rawEditedCfg = settings.theme.edited_label?.trim() || 'изменено';
  const cleanEditedLabel = rawEditedCfg === 'Изменено' ? 'изменено' : rawEditedCfg;

  const footerContent = (
    <>
      {postAuthor && <span className="ios-post-author">{postAuthor},</span>}
      {viewsCount != null && viewsCount >= 0 && (
        <span className="ios-views-meta" title={`${viewsCount.toLocaleString('ru-RU')} просмотров`}>
          <IconEye size={13} />
          <span>{formatViewsCount(viewsCount)}</span>
        </span>
      )}
      {msg.is_deleted && (
        <span
          className="ios-deleted-mark"
          title="Сообщение удалено собеседником (сохранено Mirage)"
          aria-label="Удалено"
        >
          <IconDeletedMark size={11} />
        </span>
      )}
      {msg.edited_at && (
        <button
          type="button"
          className="ios-badge-edited"
          onClick={(e) => {
            e.stopPropagation();
            onOpenEditHistory(captionMsg);
          }}
        >
          {cleanEditedLabel}
        </button>
      )}
      <span>{formatMessageTime(msg.sent_at, settings.theme.show_seconds_in_time)}</span>
      {msg.is_outgoing &&
        (isSavedMessages ||
        (chat.read_outbox_max_id != null && msg.message_id <= chat.read_outbox_max_id) ? (
          <IconDoubleCheck size={13} />
        ) : (
          <IconCheck size={13} />
        ))}
    </>
  );

  const hasEdgeVisual =
    isAlbum ||
    (!showWebPageInsteadOfTopPhoto &&
      msg.has_media &&
      (msg.media_kind === 'photo' || msg.media_kind === 'video' || msg.media_kind === 'gif'));
  const isFramelessVisual = Boolean(
    hasEdgeVisual &&
      !safeBubbleText &&
      !msg.reply_to_msg_id &&
      !fwdName &&
      !(isGroupChat && !msg.is_outgoing && isFirstInRun && msg.sender_name) &&
      !(isBroadcastChannel && !msg.is_outgoing && isFirstInRun) &&
      !(captionMsg.reactions && captionMsg.reactions.length > 0) &&
      !msg.web_page
  );

  return (
    <div
      id={`msg-bubble-${msg.message_id}`}
      data-msg-id={msg.message_id}
      className={`ios-msg-row ${msg.is_outgoing ? 'outgoing' : 'incoming'} ${hasGroupGap ? 'has-group-gap' : ''}`}
      onContextMenu={(e) => {
        e.preventDefault();
        onContextMenu(e.clientX, e.clientY, captionMsg);
      }}
      onClick={() => {
        if (selectionMode) {
          onToggleSelect(msg.message_id);
        }
      }}
    >
      {selectionMode && (
        <span
          style={{
            width: 20,
            height: 20,
            borderRadius: '50%',
            border: isChecked ? 'none' : '1.5px solid var(--text-tertiary)',
            background: isChecked ? 'var(--tg-accent)' : 'transparent',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: '#fff',
            alignSelf: 'center',
            flexShrink: 0,
          }}
        >
          {isChecked && <IconCheck size={12} />}
        </span>
      )}

      {/* Sender Avatar (groups + private chats + own avatar in wide-feed mode, clickable -> opens profile) */}
      {!isBroadcastChannel && !isSavedMessages && (
        <span className={`td-msg-avatar-slot ${msg.is_outgoing ? 'is-outgoing-slot' : ''}`}>
          {isLastInRun ? (
            msg.is_outgoing ? (
              <button
                type="button"
                className="td-msg-avatar-btn"
                title={selfFullName || 'Мой профиль'}
                onClick={(e) => {
                  e.stopPropagation();
                  onOpenSelfProfile?.();
                }}
              >
                <Avatar
                  src={apiClient?.getProfileAvatarUrl('small')}
                  idSeed={selfUserId ?? 1}
                  title={selfFullName || 'Вы'}
                  size={32}
                  refreshKey={avatarRefreshKey}
                />
              </button>
            ) : (isGroupChat ? msg.sender_id : chat.chat_id) ? (
              <button
                type="button"
                className="td-msg-avatar-btn"
                title={(isGroupChat ? msg.sender_name : chat.title) || 'Открыть профиль'}
                onClick={(e) => {
                  e.stopPropagation();
                  const pid = isGroupChat ? msg.sender_id : chat.chat_id;
                  const pname = isGroupChat ? msg.sender_name : chat.title;
                  if (pid && onOpenPeerProfile) {
                    onOpenPeerProfile(pid, pname);
                  }
                }}
              >
                <Avatar
                  src={apiClient?.getChatAvatarUrl(
                    (isGroupChat ? msg.sender_id : chat.chat_id)!,
                    isGroupChat
                      ? senderChat?.photo_id_str ?? senderChat?.photo_id
                      : chat.photo_id_str ?? chat.photo_id,
                    'small'
                  )}
                  placeholderThumb={
                    isGroupChat ? senderChat?.avatar_stripped_thumb : chat.avatar_stripped_thumb
                  }
                  idSeed={(isGroupChat ? msg.sender_id : chat.chat_id)!}
                  title={(isGroupChat ? msg.sender_name : chat.title) || 'User'}
                  size={32}
                  refreshKey={avatarRefreshKey}
                />
              </button>
            ) : (
              <div className="ios-msg-avatar-spacer" />
            )
          ) : (
            <div className="ios-msg-avatar-spacer" />
          )}
        </span>
      )}

      <div
        className={[
          'ios-bubble',
          msg.is_outgoing ? 'outgoing' : 'incoming',
          groupClass,
          settings.theme.hide_bubble_tails ? 'no-tails' : '',
          isSticker ? 'sticker-bubble' : '',
          isRoundVideo ? 'round-bubble' : '',
          isJumboEmoji ? 'jumbo-emoji-bubble' : '',
          isAlbum ? 'album-bubble' : '',
          hasEdgeVisual ? 'has-visual-media' : '',
          isFramelessVisual ? 'media-only-frameless' : '',
          isHighlighted ? 'search-highlight' : '',
          isReplyFlash ? 'is-reply-flash' : '',
          isFresh ? 'is-fresh' : '',
        ]
          .filter(Boolean)
          .join(' ')}
      >
        {isAlbum &&
          entry.items.slice(1).map((sub) => (
            <span
              key={sub.message_id}
              id={`msg-bubble-${sub.message_id}`}
              style={{ position: 'absolute', top: 0, left: 0 }}
            />
          ))}

        {isBroadcastChannel && !msg.is_outgoing && isFirstInRun && !isSticker && !isRoundVideo && (
          <div className="ios-channel-post-title">{chat.title}</div>
        )}

        {isGroupChat && !msg.is_outgoing && isFirstInRun && msg.sender_name && !isSticker && !isRoundVideo && (
          <button
            type="button"
            className="ios-sender-name td-sender-name-btn"
            style={{ color: senderColorFor(msg.sender_id) }}
            onClick={(e) => {
              e.stopPropagation();
              if (msg.sender_id && onOpenPeerProfile) {
                onOpenPeerProfile(msg.sender_id, msg.sender_name);
              }
            }}
          >
            {renderTextWithAppleEmojis(msg.sender_name, 13, `sn_${msg.message_id}`)}
          </button>
        )}

        {fwdName && !isSticker && (
          <button
            type="button"
            className="ios-fwd-header"
            title={
              fwdName.fwd_from_chat_id
                ? `Перейти к ${fwdName.fwd_from_name || fwdChatTitle || 'источнику'}`
                : 'Пользователь скрыл ссылку на свой профиль при пересылке'
            }
            onClick={(e) => {
              e.stopPropagation();
              if (fwdName.fwd_from_chat_id) {
                if (fwdName.fwd_from_chat_id > 0 && onOpenPeerProfile) {
                  onOpenPeerProfile(
                    fwdName.fwd_from_chat_id,
                    fwdName.fwd_from_name || fwdChatTitle || null
                  );
                } else if (onNavigateToChat) {
                  onNavigateToChat(fwdName.fwd_from_chat_id, fwdName.fwd_from_msg_id ?? undefined);
                }
              } else {
                showToast('Пользователь скрыл ссылку на свой профиль при пересылке', 'info');
              }
            }}
          >
            <IconForward size={12} />
            <span>
              Переслано от{' '}
              {fwdName.fwd_from_name || fwdChatTitle || 'источника'}
            </span>
          </button>
        )}

        {/* Reply Quote Block */}
        {msg.reply_to_msg_id && !isSticker && (
          <div
            className="bubble-reply-quote"
            style={
              {
                '--reply-accent': replyColor,
                '--reply-stripe': replyStripeBg,
              } as React.CSSProperties
            }
            onClick={(e) => {
              e.stopPropagation();
              if (msg.reply_to_msg_id) onScrollToMessage(msg.reply_to_msg_id);
            }}
          >
            {replyThumbUrl && (
              <CachedImg
                src={replyThumbUrl}
                alt=""
                negativeOn404
                className="bubble-reply-thumb"
              />
            )}
            <div className="bubble-reply-meta">
              <div className="bubble-reply-author" style={{ color: replyColor }}>
                {renderTextWithAppleEmojis(
                  replyTarget?.sender_name || `Ответ на #${msg.reply_to_msg_id}`,
                  13,
                  `ra_${msg.message_id}`
                )}
              </div>
              <div className="bubble-reply-text">
                {renderTextWithAppleEmojis(
                  replyTarget?.text || (replyTarget?.has_media ? 'Медиавложение' : 'Сообщение'),
                  13,
                  `rt_${msg.message_id}`
                )}
              </div>
            </div>
          </div>
        )}

        {/* Album Grid OR Single Media */}
        {isAlbum && albumItems.length > 0 ? (
          <MediaAlbumGrid
            items={albumItems}
            hasCaption={Boolean(safeBubbleText)}
            onOpenItem={handleOpenAlbumItem}
            onContextMenuItem={handleContextMenuAlbumItem}
          />
        ) : (
          msg.has_media &&
          (mediaUrl || stickerDocUrl) &&
          !showWebPageInsteadOfTopPhoto && (
            <div className="tg-media-wrap">
              {msg.media_kind === 'photo' && mediaUrl && (
                <ProgressivePhoto
                  mediaUrl={mediaUrl}
                  thumbUrl={thumbUrl}
                  alt={msg.media_file_name || 'Фотография'}
                  width={msg.media_width}
                  height={msg.media_height}
                  fullBleed={isBroadcastChannel || Boolean(safeBubbleText)}
                  onRetry={() => onRetryMedia(msg.message_id)}
                  onOpen={() =>
                    onOpenLightbox({
                      url: mediaUrl,
                      thumbUrl,
                      kind: 'photo',
                      fileName: msg.media_file_name || undefined,
                      caption: safeBubbleText || undefined,
                      date: msg.sent_at,
                      messageId: msg.message_id,
                    })
                  }
                />
              )}

              {msg.media_kind === 'video' && mediaUrl && (
                <CachedVideoPlayer
                  src={streamUrl || mediaUrl}
                  thumbUrl={thumbUrl}
                  preload={records && records.length > 0 ? 'metadata' : 'none'}
                  width={msg.media_width}
                  height={msg.media_height}
                  onOpenLightbox={() =>
                    onOpenLightbox({
                      url: mediaUrl,
                      thumbUrl,
                      kind: 'video',
                      fileName: msg.media_file_name || undefined,
                      caption: safeBubbleText || undefined,
                      date: msg.sent_at,
                      messageId: msg.message_id,
                    })
                  }
                />
              )}

              {msg.media_kind === 'round_video' && mediaUrl && (() => {
                const trState = rowTranscription;
                return (
                  <div className="round-video-wrap">
                    <div className="round-video-stage">
                      <CachedRoundVideo
                        src={streamUrl || mediaUrl}
                        thumbUrl={thumbUrl}
                        durationSecs={msg.media_duration_secs}
                        trackId={`round_${msg.chat_id}_${msg.message_id}`}
                        outgoing={msg.is_outgoing}
                        mediaUnread={Boolean(msg.media_unread)}
                        onPlayGlobal={onPlayRoundVideoMsg ? () => onPlayRoundVideoMsg(msg) : undefined}
                      />
                      {onToggleTranscribe && (
                        <button
                          type="button"
                          className={`round-transcribe-btn ${trState?.expanded ? 'is-expanded' : ''}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            onToggleTranscribe(msg.chat_id, msg.message_id);
                          }}
                          title={trState?.expanded ? 'Свернуть расшифровку' : 'Расшифровать видеосообщение'}
                          aria-label={trState?.expanded ? 'Свернуть расшифровку' : 'Расшифровать видеосообщение'}
                        >
                          {trState?.loading ? (
                            <span className="td-mini-spinner" aria-hidden="true" />
                          ) : trState?.expanded ? (
                            <IconChevronUp size={13} />
                          ) : (
                            <IconTranscribe size={14} />
                          )}
                        </button>
                      )}
                    </div>
                    {trState?.expanded && (
                      <div className={`voice-transcription-box round-transcribe-box ${trState.error ? 'is-error' : ''}`}>
                        {trState.error
                          ? trState.error
                          : trState.text
                            ? (
                                <>
                                  <span>{trState.text}</span>
                                  {trState.pending && (
                                    <span className="voice-transcribe-pending"> ...</span>
                                  )}
                                </>
                              )
                            : trState.loading || trState.pending
                              ? 'Расшифровка аудио...'
                              : 'Текст не распознан'}
                      </div>
                    )}
                  </div>
                );
              })()}

              {msg.media_kind === 'voice' && mediaUrl && (
                <VoiceNotePlayer
                  src={streamUrl || mediaUrl}
                  seedId={msg.message_id}
                  trackId={`voice_${msg.chat_id}_${msg.message_id}`}
                  outgoing={msg.is_outgoing}
                  mediaUnread={Boolean(msg.media_unread)}
                  durationSecs={msg.media_duration_secs}
                  sizeBytes={msg.media_size_bytes ?? records?.[0]?.size_bytes}
                  waveform={msg.voice_waveform}
                  onPlayGlobal={onPlayVoiceMsg ? () => onPlayVoiceMsg(msg) : undefined}
                  transcription={voiceTranscriptionState}
                  onToggleTranscribe={
                    onToggleTranscribe
                      ? () => onToggleTranscribe(msg.chat_id, msg.message_id)
                      : undefined
                  }
                  inlineMeta={isVoiceInlineMeta ? footerContent : undefined}
                />
              )}

              {msg.media_kind === 'audio' && mediaUrl && (
                <button
                  type="button"
                  className="ios-media-doc-card"
                  style={{ border: '1px solid rgba(255,255,255,0.12)', cursor: 'pointer' }}
                  onClick={(e) => {
                    e.stopPropagation();
                    onPlayTrack?.({
                      id: `msg_${msg.chat_id}_${msg.message_id}`,
                      title: msg.media_file_name || 'Аудиозапись',
                      artist: msg.sender_name || chat.title,
                      duration_secs: msg.media_duration_secs || 0,
                      url: streamUrl || mediaUrl,
                      chat_id: msg.chat_id,
                      message_id: msg.message_id,
                      is_profile_track: false,
                    });
                  }}
                >
                  <span className="ios-media-doc-icon">
                    <IconMusic size={17} />
                  </span>
                  <div style={{ minWidth: 0, flex: 1, textAlign: 'left' }}>
                    <div
                      style={{
                        fontSize: 13,
                        fontWeight: 600,
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {msg.media_file_name || 'Аудиофайл'}
                    </div>
                    <div style={{ fontSize: 11, color: 'rgba(255,255,255,0.68)' }}>
                      Нажмите для воспроизведения
                    </div>
                  </div>
                  <IconPlay size={15} />
                </button>
              )}

              {msg.media_kind === 'sticker' && (
                <StickerPlayer
                  src={stickerDocUrl}
                  fallbackSrc={
                    mediaUrl && mediaUrl !== stickerDocUrl ? mediaUrl : stickerThumbUrl
                  }
                  format="auto"
                  emoji={rawDisplayText || '✨'}
                  size={176}
                  onClick={() => {
                    onOpenStickerPack({
                      documentId: msg.document_id_str || '0',
                      chatId: msg.chat_id,
                      messageId: msg.message_id,
                      emoji: rawDisplayText || undefined,
                    });
                  }}
                />
              )}

              {msg.media_kind === 'gif' && mediaUrl && (
                <div style={{ position: 'relative', width: '100%' }} onClick={(e) => e.stopPropagation()}>
                  <GifVideoLoop
                    src={streamUrl || mediaUrl}
                    poster={thumbUrl && apiClient ? apiClient.resolveStreamUrl(thumbUrl) : undefined}
                    width={msg.media_width}
                    height={msg.media_height}
                    onClick={() =>
                      onOpenLightbox({
                        url: mediaUrl,
                        thumbUrl,
                        kind: 'gif',
                        fileName: msg.media_file_name || undefined,
                        caption: safeBubbleText || undefined,
                        date: msg.sent_at,
                        messageId: msg.message_id,
                      })
                    }
                  />
                  <span
                    style={{
                      position: 'absolute',
                      top: 6,
                      left: 6,
                      padding: '2px 6px',
                      borderRadius: 6,
                      background: 'rgba(0,0,0,0.62)',
                      fontSize: 10,
                      fontWeight: 700,
                    }}
                  >
                    GIF
                  </span>
                </div>
              )}

              {msg.media_kind === 'document' &&
                mediaUrl &&
                (/\.(png|jpe?g|webp|gif)$/i.test(msg.media_file_name || '') ||
                (records?.[0]?.mime_type || '').startsWith('image/') ? (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <ProgressivePhoto
                      mediaUrl={mediaUrl}
                      thumbUrl={thumbUrl}
                      alt={msg.media_file_name || 'Изображение'}
                      width={msg.media_width}
                      height={msg.media_height}
                      onRetry={() => onRetryMedia(msg.message_id)}
                      onOpen={() =>
                        onOpenLightbox({
                          url: mediaUrl,
                          thumbUrl,
                          kind: 'photo',
                          fileName: msg.media_file_name || undefined,
                          caption: safeBubbleText || undefined,
                          date: msg.sent_at,
                          messageId: msg.message_id,
                        })
                      }
                    />
                    <button
                      type="button"
                      style={{
                        border: 'none',
                        background: 'transparent',
                        padding: 0,
                        textAlign: 'left',
                        cursor: 'pointer',
                        fontSize: 11.5,
                        color: 'rgba(255,255,255,0.72)',
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        void downloadMediaFileSafe(
                          mediaUrl,
                          msg.media_file_name || `image_${msg.message_id}.jpg`
                        );
                      }}
                    >
                      {msg.media_file_name || 'Скачать оригинал'}
                      {records?.[0]?.size_bytes || msg.media_size_bytes
                        ? ` · ${formatSizeHuman((records?.[0]?.size_bytes || msg.media_size_bytes) ?? 0)}`
                        : ''}
                    </button>
                  </div>
                ) : (
                  <button
                    type="button"
                    className={`ios-media-doc-card ${isDocInlineMeta ? 'is-inline-bubble' : ''}`}
                    style={{ border: 'none', textAlign: 'left', cursor: 'pointer', width: '100%' }}
                    onClick={(e) => {
                      e.stopPropagation();
                      void downloadMediaFileSafe(
                        mediaUrl,
                        msg.media_file_name || `file_${msg.message_id}`
                      );
                    }}
                  >
                    <span className="ios-media-doc-icon">
                      <IconFile size={17} />
                    </span>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div
                        style={{
                          fontSize: 13,
                          fontWeight: 600,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                      >
                        {msg.media_file_name || 'Документ'}
                      </div>
                      <div style={{ fontSize: 11, opacity: 0.76 }}>
                        {records?.[0]?.size_bytes || msg.media_size_bytes
                          ? `${formatSizeHuman((records?.[0]?.size_bytes || msg.media_size_bytes) ?? 0)} · Скачать`
                          : 'Нажмите для скачивания'}
                      </div>
                    </div>
                    {isDocInlineMeta && (
                      <div className="msg-meta is-doc-inline">{footerContent}</div>
                    )}
                  </button>
                ))}

              {!['photo', 'video', 'round_video', 'voice', 'audio', 'sticker', 'gif', 'document'].includes(
                String(msg.media_kind || '')
              ) && (
                <div className="ios-media-doc-card">
                  <span className="ios-media-doc-icon">
                    <IconFile size={17} />
                  </span>
                  <div
                    style={{
                      fontSize: 12.5,
                      color: 'var(--text-secondary)',
                      minWidth: 0,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {msg.media_file_name || 'Вложение Telegram'}
                  </div>
                </div>
              )}

              {spoilerLocked && (
                <SpoilerOverlay
                  powerSaving={settings.advanced.power_saving_disable_animations}
                  onReveal={() => onRevealSpoiler(msg.message_id)}
                />
              )}
            </div>
          )
        )}

        {/* Standalone Jumbo Emoji OR Formatted Text with Exact-Width Invisible Meta Spacer */}
        {isJumboEmoji ? (
          <div
            className="td-jumbo-emoji-text"
            style={{ fontSize: jumboCount === 1 ? 46 : jumboCount === 2 ? 38 : 32 }}
          >
            {renderTextWithAppleEmojis(
              safeBubbleText.trim(),
              jumboCount === 1 ? 46 : jumboCount === 2 ? 38 : 32,
              `je_${msg.message_id}`
            )}
          </div>
        ) : (
          safeBubbleText &&
          !isSticker && (
            <div className={`ios-bubble-text-block ${inlineFooterAllowed ? 'has-inline-meta' : ''}`}>
              <FormattedText
                text={safeBubbleText}
                entities={captionMsg.entities}
                apiClient={apiClient}
                onNavigateToChat={onNavigateToChat}
                onOpenMention={onOpenMention}
              />
              {inlineFooterAllowed && (
                <span
                  className="msg-meta-spacer ios-bubble-footer-inline"
                  aria-hidden="true"
                >
                  {footerContent}
                </span>
              )}
            </div>
          )
        )}

        {(isTranslating || translatedEntry) && (
          <div className="ios-msg-translation">
            <div className="ios-msg-translation-label">
              <IconTranslate size={11} />
              <span>
                {isTranslating
                  ? 'Перевод...'
                  : `Перевод (${translatedEntry?.lang.toUpperCase()})`}
              </span>
            </div>
            {translatedEntry && (
              <div className="ios-msg-translation-body">
                {renderTextWithAppleEmojis(translatedEntry.text, 14, `tr_${msg.message_id}`)}
              </div>
            )}
          </div>
        )}

        {/* WebPage Link Preview Card */}
        {msg.web_page && !isSticker && (() => {
          const normalizedWebUrl = msg.web_page.url ? normalizeExternalUrl(msg.web_page.url) : '';
          const safeWebHref =
            normalizedWebUrl && isAllowedExternalUrl(normalizedWebUrl) ? normalizedWebUrl : undefined;
          return (
          <a
            href={safeWebHref}
            target="_blank"
            rel="noopener noreferrer"
            className={`tg-webpage-card ${msg.web_page.is_small_media ? 'is-small-media' : 'is-large-media'}`}
            onClick={(e) => {
              e.preventDefault();
              e.stopPropagation();
              if (safeWebHref) {
                void openExternalUrl(safeWebHref);
              }
            }}
          >
            <div className="tg-webpage-body">
              <div className="tg-webpage-text-col">
                {msg.web_page.site_name && (
                  <div className="tg-webpage-site">{msg.web_page.site_name}</div>
                )}
                {msg.web_page.title && (
                  <div className="tg-webpage-title">{msg.web_page.title}</div>
                )}
                {msg.web_page.description && (
                  <div className="tg-webpage-desc">{msg.web_page.description}</div>
                )}
              </div>
              {msg.web_page.is_small_media && (msg.web_page.media_url || msg.web_page.stripped_thumb) && (
                <div className="tg-webpage-thumb-small">
                  {msg.web_page.media_url ? (
                    <CachedImg
                      src={msg.web_page.media_url}
                      alt=""
                      className="tg-webpage-thumb-img"
                    />
                  ) : (
                    msg.web_page.stripped_thumb && (
                      <img src={msg.web_page.stripped_thumb} alt="" decoding="async" className="tg-webpage-thumb-img" />
                    )
                  )}
                </div>
              )}
            </div>
            {!msg.web_page.is_small_media && (msg.web_page.media_url || msg.web_page.stripped_thumb) && (
              <div
                className="tg-webpage-banner"
                onClick={(e) => {
                  if (msg.web_page?.media_url) {
                    e.preventDefault();
                    e.stopPropagation();
                    onOpenLightbox({
                      url: msg.web_page.media_url,
                      kind: 'photo',
                      fileName: msg.web_page.title || msg.web_page.site_name || 'Предпросмотр',
                      caption: msg.web_page.description || undefined,
                      date: msg.sent_at,
                      messageId: msg.message_id,
                    });
                  }
                }}
              >
                {msg.web_page.media_url ? (
                  <CachedImg src={msg.web_page.media_url} alt="" className="tg-webpage-banner-img" />
                ) : (
                  msg.web_page.stripped_thumb && (
                    <img src={msg.web_page.stripped_thumb} alt="" decoding="async" className="tg-webpage-banner-img" />
                  )
                )}
              </div>
            )}
          </a>
          );
        })()}

        {/* Compact Telegram-aligned Bottom Row: Reactions + Timestamp/Edited/Checkmarks on ONE row */}
        {reactions.length > 0 ? (
          <div className="ios-bubble-bottom-row">
            <div className="ios-reactions-row">
              {reactions.map((reaction) => {
                const ceRef =
                  reaction.custom_emoji_id_str ||
                  (reaction.custom_emoji_id ? String(reaction.custom_emoji_id) : null);
                const keySlug = ceRef ? `ce_${ceRef}` : `em_${reaction.emoji}`;
                const isBursting = activeBurstSlug === keySlug;
                const ceUrl = apiClient
                  ? reaction.custom_emoji_url
                    ? apiClient.resolveResourceUrl(reaction.custom_emoji_url)
                    : ceRef
                      ? apiClient.getDocumentUrl(ceRef)
                      : null
                  : null;
                const ceThumb = apiClient && ceRef ? apiClient.getDocumentThumbUrl(ceRef) : null;
                return (
                  <button
                    key={keySlug}
                    type="button"
                    data-reaction-pill={`${msg.message_id}_${keySlug}`}
                    className={`ios-reaction-pill ${reaction.chosen ? 'active' : ''} ${isBursting ? 'rx-pop' : ''}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleReaction(
                        msg,
                        {
                          emoji: ceRef ? null : reaction.emoji,
                          custom_emoji_id: ceRef ?? null,
                        },
                        reaction.chosen,
                        e.currentTarget
                      );
                    }}
                  >
                    {ceUrl ? (
                      <StickerPlayer
                        src={ceUrl}
                        fallbackSrc={ceThumb}
                        format="auto"
                        emoji={reaction.emoji || '✨'}
                        size={16}
                        playMode="once"
                      />
                    ) : (
                      <AppleEmoji emoji={reaction.emoji} size={15} />
                    )}
                    <span style={{ fontVariantNumeric: 'tabular-nums' }}>{reaction.count}</span>
                  </button>
                );
              })}
            </div>
            <div className="msg-meta is-with-reactions">{footerContent}</div>
          </div>
        ) : !isVoiceInlineMeta && !isDocInlineMeta ? (
          <div
            className={`msg-meta ${
              inlineFooterAllowed
                ? 'is-inline-abs'
                : isBareVisualOverlay
                  ? 'is-media-overlay'
                  : 'is-static'
            }`}
          >
            {footerContent}
          </div>
        ) : null}
      </div>

      {/* Channel Fast Share Button beside post bubble */}
      {isBroadcastChannel && !msg.is_outgoing && !selectionMode && (
        <button
          type="button"
          className="ios-fast-share-btn"
          title="Переслать пост"
          aria-label="Переслать пост"
          onClick={(e) => {
            e.stopPropagation();
            onForwardMsg(captionMsg);
          }}
        >
          <IconForward size={15} />
        </button>
      )}
    </div>
  );
}, areFeedRowPropsEqual);

interface ChatHeaderInfoBlockProps {
  chat: ChatRecord;
  peerInfo: PeerInfoDetails | null;
  apiClient: MirageApiClient | null;
  isSavedMessages: boolean;
  isPrivateUser: boolean;
  isBroadcastChannel: boolean;
  isGroupChat: boolean;
  effectiveParticipants: number | null;
  avatarRefreshKey: number;
  showChatId: boolean;
  onOpenInspector?: () => void;
}

const ChatHeaderInfoBlock = React.memo<ChatHeaderInfoBlockProps>(({
  chat,
  peerInfo,
  apiClient,
  isSavedMessages,
  isPrivateUser,
  isBroadcastChannel,
  isGroupChat,
  effectiveParticipants,
  avatarRefreshKey,
  showChatId,
  onOpenInspector,
}) => {
  const nowSec = usePresenceClock(30000);
  const typingLabel = useChatTypingLabel(chat.chat_id);
  const liveHeaderPresence = computeLivePresence(
    {
      chat_id: chat.chat_id,
      chat_type: chat.chat_type,
      is_bot: peerInfo?.is_bot ?? chat.is_bot,
      is_online: peerInfo?.is_online ?? chat.is_online,
      last_seen_text: peerInfo?.last_seen_text ?? chat.last_seen_text,
      status_was_online_at: peerInfo?.status_was_online_at ?? chat.status_was_online_at,
      status_online_expires_at:
        peerInfo?.status_online_expires_at ?? chat.status_online_expires_at,
    },
    nowSec,
    isSavedMessages ? chat.chat_id : null
  );
  const isUserOnline = isPrivateUser && liveHeaderPresence.isOnline;
  const peerHasPremium = !isSavedMessages && Boolean(peerInfo?.is_premium ?? chat.is_premium);
  const headerEmojiDoc = peerHasPremium
    ? (peerInfo?.emoji_status_doc_id_str || chat.emoji_status_doc_id_str || null)
    : null;
  const locale = getCurrentUiLocale();

  return (
    <button type="button" className="ios-chat-header-left" onClick={onOpenInspector}>
      <Avatar
        src={apiClient?.getChatAvatarUrl(
          chat.chat_id,
          chat.photo_id_str ?? chat.photo_id,
          'small'
        )}
        placeholderThumb={chat.avatar_stripped_thumb}
        idSeed={chat.chat_id}
        title={isSavedMessages ? 'Избранное' : chat.title}
        size={40}
        isSaved={isSavedMessages}
        isOnline={isUserOnline}
        refreshKey={avatarRefreshKey}
      />
      <div className="ios-chat-header-info">
        <div className="ios-chat-header-title">
          <span>
            {isSavedMessages ? 'Избранное' : renderTextWithAppleEmojis(chat.title, 15, `ch_${chat.chat_id}`)}
          </span>
          {!isSavedMessages && (peerInfo?.verified || chat.is_verified) && <IconVerifiedBadge size={15} />}
          {!isSavedMessages &&
            (headerEmojiDoc && apiClient ? (
              <StickerPlayer
                src={apiClient.getDocumentUrl(headerEmojiDoc)}
                fallbackSrc={apiClient.getDocumentThumbUrl(headerEmojiDoc)}
                format="auto"
                emoji="✨"
                size={16}
                playMode="once"
              />
            ) : (
              (peerInfo?.is_premium || chat.is_premium) && <IconPremiumBadge size={14} />
            ))}
          {!isSavedMessages && chat.is_muted && (
            <span style={{ color: 'var(--text-tertiary)', display: 'inline-flex' }}>
              <IconBellOff size={12} />
            </span>
          )}
        </div>
        <div className="ios-chat-header-sub">
          {typingLabel ? (
            <span className="td-header-typing">
              <span>{typingLabel}</span>
              <span className="td-typing-dots" aria-hidden="true">
                <i />
                <i />
                <i />
              </span>
            </span>
          ) : isSavedMessages ? (
            <span>облачное хранилище сообщений</span>
          ) : isUserOnline ? (
            <span style={{ color: 'var(--tg-accent)' }}>в сети</span>
          ) : effectiveParticipants !== null && effectiveParticipants > 0 ? (
            isBroadcastChannel ? (
              `${effectiveParticipants.toLocaleString(locale)} ${pluralizeRu(effectiveParticipants, 'подписчик', 'подписчика', 'подписчиков')}`
            ) : (
              `${effectiveParticipants.toLocaleString(locale)} ${pluralizeRu(effectiveParticipants, 'участник', 'участника', 'участников')}${peerInfo?.online_count ? `, ${peerInfo.online_count} в сети` : ''}`
            )
          ) : liveHeaderPresence.text ? (
            liveHeaderPresence.text
          ) : chat.is_bot ? (
            'бот'
          ) : chat.username ? (
            `@${chat.username}`
          ) : showChatId ? (
            `ID ${chat.chat_id}`
          ) : isBroadcastChannel ? (
            'канал'
          ) : isGroupChat ? (
            'группа'
          ) : (
            'был(а) недавно'
          )}
        </div>
      </div>
    </button>
  );
});

const ChatUploadDock = React.memo<{ chatId: number }>(({ chatId }) => {
  const uploads = useChatActiveUploads(chatId);
  if (uploads.length === 0) return null;
  return (
    <div className="td-upload-progress-dock" role="status" aria-live="polite">
      {uploads.map((up) => {
        const total = Math.max(1, up.total_bytes || 1);
        const sentBytes = up.uploaded_bytes ?? up.sent_bytes ?? 0;
        const pct = Math.max(2, Math.min(100, Math.round((sentBytes / total) * 100)));
        const speedBps = up.speed_bps ?? 0;
        const speedMb = speedBps > 1024 ? `${(speedBps / (1024 * 1024)).toFixed(1)} MB/s` : null;
        const phaseLabel =
          up.phase === 'uploading_telegram'
            ? 'Отправка в Telegram'
            : up.phase === 'uploading_daemon'
              ? 'Отправка в Mirage'
              : 'Подготовка файла';
        return (
          <div key={up.upload_id} className="td-upload-progress-card">
            <div className="td-upload-progress-spinner" aria-hidden="true" />
            <div className="td-upload-progress-body">
              <div className="td-upload-progress-top">
                <span className="td-upload-progress-name">{up.file_name || up.filename || 'Файл'}</span>
                <span className="td-upload-progress-meta">
                  {pct}% · {formatSizeHuman(sentBytes)} / {formatSizeHuman(total)}
                  {speedMb ? ` · ${speedMb}` : ''}
                </span>
              </div>
              <div className="td-upload-progress-track">
                <div className="td-upload-progress-fill" style={{ width: `${pct}%` }} />
              </div>
              <div className="td-upload-progress-phase">{phaseLabel}...</div>
            </div>
          </div>
        );
      })}
    </div>
  );
});

interface ComposerPickerBridge {
  insertEmoji: (emojiText: string) => void;
  selectSticker: (sticker: StickerItem) => Promise<void>;
  selectGif: (gif: GifItem) => Promise<void>;
}

interface ChatComposerBarProps {
  chat: ChatRecord;
  apiClient: MirageApiClient | null;
  telegramConnected: boolean;
  settings: MirageSettings;
  replyToMsg: MessageRecord | null;
  editingMsg: MessageRecord | null;
  composerReplyThumb: string | null;
  dockedPickerOpen?: boolean;
  onToggleDockedPicker?: () => void;
  pickerBridgeRef?: React.MutableRefObject<ComposerPickerBridge | null>;
  onClearReply: () => void;
  onClearEdit: () => void;
  onEditLastMessage?: () => void;
  onOpenFilePicker: () => void;
  onRefresh?: () => void;
  onMessageUpdated?: (msg: MessageRecord) => void;
  onJumpToBottom: () => void;
  isSelfPremium?: boolean;
}

const ChatComposerBar = React.memo<ChatComposerBarProps>(({
  chat,
  apiClient,
  telegramConnected,
  settings,
  isSelfPremium = false,
  replyToMsg,
  editingMsg,
  composerReplyThumb,
  dockedPickerOpen = false,
  onToggleDockedPicker,
  pickerBridgeRef,
  onClearReply,
  onClearEdit,
  onEditLastMessage,
  onOpenFilePicker,
  onRefresh,
  onMessageUpdated,
  onJumpToBottom,
}) => {
  const { showToast } = useToast();
  const { t } = useI18n();
  const composerInputRef = useRef<RichEmojiComposerHandle | null>(null);
  const activeChatIdRef = useRef(chat.chat_id);
  activeChatIdRef.current = chat.chat_id;
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const [inputText, setInputText] = useState<string>(() => getDraftForChat(chat.chat_id));
  const [isSending, setIsSending] = useState(false);
  const [isPickerOpen, setIsPickerOpen] = useState(false);
  const [pickerPinned, setPickerPinned] = useState(false);
  const pickerHoverOpenRef = useRef<number | null>(null);
  const pickerHoverCloseRef = useRef<number | null>(null);
  const focusRafRef = useRef<number | null>(null);

  const [recordingSession, setRecordingSession] = useState<ActiveRecording | null>(null);
  const recordingSessionRef = useRef<ActiveRecording | null>(null);
  recordingSessionRef.current = recordingSession;
  const isStartingRecRef = useRef(false);
  const isSendingVoiceRef = useRef(false);
  const [isRecording, setIsRecording] = useState(false);
  const [recSeconds, setRecSeconds] = useState(0);
  const [voiceInputMode, setVoiceInputMode] = useState<'mic' | 'video'>('mic');
  const voiceHoldTimerRef = useRef<number | null>(null);
  const voiceHoldTriggeredRef = useRef(false);
  const lastTypingSentRef = useRef<number>(0);

  const clearPickerTimers = useCallback(() => {
    if (pickerHoverOpenRef.current !== null) {
      window.clearTimeout(pickerHoverOpenRef.current);
      pickerHoverOpenRef.current = null;
    }
    if (pickerHoverCloseRef.current !== null) {
      window.clearTimeout(pickerHoverCloseRef.current);
      pickerHoverCloseRef.current = null;
    }
  }, []);

  useEffect(() => {
    return () => {
      clearPickerTimers();
      if (focusRafRef.current !== null) {
        window.cancelAnimationFrame(focusRafRef.current);
        focusRafRef.current = null;
      }
      if (voiceHoldTimerRef.current !== null) {
        window.clearTimeout(voiceHoldTimerRef.current);
      }
      recordingSessionRef.current?.cancel();
      recordingSessionRef.current = null;
    };
  }, [clearPickerTimers]);

  useLayoutEffect(() => {
    setInputText(getDraftForChat(chat.chat_id));
    setIsPickerOpen(false);
    setPickerPinned(false);
    clearPickerTimers();
    if (recordingSessionRef.current) {
      recordingSessionRef.current.cancel();
      recordingSessionRef.current = null;
      setRecordingSession(null);
      setIsRecording(false);
    }
  }, [chat.chat_id, clearPickerTimers]);

  useEffect(() => {
    if (editingMsg) {
      setInputText(editingMsg.text || '');
      if (focusRafRef.current !== null) window.cancelAnimationFrame(focusRafRef.current);
      focusRafRef.current = window.requestAnimationFrame(() => {
        focusRafRef.current = null;
        composerInputRef.current?.focus();
      });
    }
  }, [editingMsg]);

  useEffect(() => {
    if (replyToMsg) {
      if (focusRafRef.current !== null) window.cancelAnimationFrame(focusRafRef.current);
      focusRafRef.current = window.requestAnimationFrame(() => {
        focusRafRef.current = null;
        composerInputRef.current?.focus();
      });
    }
  }, [replyToMsg]);

  useEffect(() => {
    if (!isRecording) {
      setRecSeconds(0);
      return;
    }
    const id = window.setInterval(() => setRecSeconds((s) => s + 1), 1000);
    return () => window.clearInterval(id);
  }, [isRecording]);

  const handlePickerHoverEnter = useCallback(() => {
    if (pickerHoverCloseRef.current !== null) {
      window.clearTimeout(pickerHoverCloseRef.current);
      pickerHoverCloseRef.current = null;
    }
    if (!isPickerOpen && pickerHoverOpenRef.current === null) {
      pickerHoverOpenRef.current = window.setTimeout(() => {
        pickerHoverOpenRef.current = null;
        setIsPickerOpen(true);
      }, 120);
    }
  }, [isPickerOpen]);

  const handlePickerHoverLeave = useCallback(() => {
    if (pickerHoverOpenRef.current !== null) {
      window.clearTimeout(pickerHoverOpenRef.current);
      pickerHoverOpenRef.current = null;
    }
    if (!pickerPinned) {
      pickerHoverCloseRef.current = window.setTimeout(() => {
        pickerHoverCloseRef.current = null;
        setIsPickerOpen(false);
      }, 260);
    }
  }, [pickerPinned]);

  const updateComposerText = useCallback(
    (val: string) => {
      setInputText(val);
      if (!editingMsg) {
        setDraftForChat(chat.chat_id, val);
        if (apiClient && !settings.ghost.hide_typing && val.trim().length > 0) {
          const now = Date.now();
          if (now - lastTypingSentRef.current >= 4500) {
            lastTypingSentRef.current = now;
            void apiClient.sendTyping(chat.chat_id, false).catch(() => {});
          }
        }
      }
    },
    [apiClient, chat.chat_id, editingMsg, settings.ghost.hide_typing]
  );

  const handleSendText = async () => {
    if (!apiClient || isSending) return;
    const text = inputText.trim();
    if (!text) return;
    const targetCid = chat.chat_id;

    setIsSending(true);
    try {
      if (editingMsg) {
        const updated = await apiClient.editMessage(targetCid, editingMsg.message_id, text);
        onMessageUpdated?.(updated);
        if (activeChatIdRef.current === targetCid) {
          onClearEdit();
          setInputText(getDraftForChat(targetCid));
          onRefresh?.();
        }
        return;
      }

      const resp = await apiClient.sendMessage(targetCid, {
        text,
        reply_to_msg_id: replyToMsg?.message_id ?? null,
      });
      if (!resp.delivered_to_telegram) {
        showToast(
          'Сообщение не подтверждено серверами Telegram. Проверьте подключение/VPN и повторите отправку.',
          'danger'
        );
        return;
      }
      setDraftForChat(targetCid, '');
      if (activeChatIdRef.current === targetCid) {
        setInputText('');
        onClearReply();
        onRefresh?.();
        onJumpToBottom();
      }
    } catch (err) {
      const status = (err as { status?: number })?.status;
      if (status === 403) {
        showToast(
          'Отправка запрещена (для премиум-эмодзи требуется Telegram Premium)',
          'danger'
        );
      } else if (status === 503 || status === 504) {
        showToast(
          'Нет подтверждения от серверов Telegram — проверьте сеть или VPN и повторите',
          'danger'
        );
      } else {
        showToast(
          editingMsg ? 'Не удалось изменить сообщение' : 'Не удалось доставить сообщение в Telegram',
          'danger'
        );
      }
    } finally {
      setIsSending(false);
    }
  };

  const handleSelectSticker = async (sticker: StickerItem) => {
    if (!apiClient) return;
    if (sticker.is_premium && !isSelfPremium) {
      showToast('Премиум-стикеры доступны только с Telegram Premium', 'info');
      return;
    }
    const targetCid = chat.chat_id;
    setIsPickerOpen(false);
    try {
      const resp = await apiClient.sendDocument(targetCid, {
        document_id: sticker.document_id_str || sticker.document_id,
        kind: 'sticker',
        emoji: sticker.emoji,
        reply_to_msg_id: replyToMsg?.message_id ?? null,
      });
      if (!resp.delivered_to_telegram) {
        showToast('Стикер не доставлен в Telegram — проверьте подключение/VPN', 'danger');
        return;
      }
      if (activeChatIdRef.current === targetCid) {
        onClearReply();
        onRefresh?.();
        onJumpToBottom();
      }
    } catch {
      showToast('Не удалось отправить стикер в Telegram', 'danger');
    }
  };

  const handleSelectGif = async (gif: GifItem) => {
    if (!apiClient) return;
    setIsPickerOpen(false);
    try {
      await apiClient.sendDocument(chat.chat_id, {
        document_id: gif.document_id_str || gif.document_id,
        kind: 'gif',
        mime_type: gif.mime_type,
        reply_to_msg_id: replyToMsg?.message_id ?? null,
      });
      onClearReply();
      onRefresh?.();
      onJumpToBottom();
    } catch {
      showToast('Не удалось отправить GIF', 'danger');
    }
  };

  const startVoiceRecord = async () => {
    if (isStartingRecRef.current || recordingSessionRef.current) return;
    isStartingRecRef.current = true;
    const startedCid = chat.chat_id;
    try {
      const rec = await startMicRecording({
        deviceId: settings.advanced.preferred_mic_id,
        disableBrowserNs: settings.audio.rnnoise_level !== 'off',
      });
      if (!mountedRef.current || activeChatIdRef.current !== startedCid) {
        rec.cancel();
        return;
      }
      recordingSessionRef.current = rec;
      setRecordingSession(rec);
      setIsRecording(true);
    } catch {
      showToast('Микрофон недоступен в этой среде', 'danger');
    } finally {
      isStartingRecRef.current = false;
    }
  };

  const cancelVoiceRecord = () => {
    recordingSessionRef.current?.cancel();
    recordingSessionRef.current = null;
    setRecordingSession(null);
    setIsRecording(false);
  };

  const sendVoiceRecord = async () => {
    const activeRec = recordingSessionRef.current;
    if (!activeRec || !apiClient || isSendingVoiceRef.current) return;
    isSendingVoiceRef.current = true;
    const targetCid = chat.chat_id;
    setIsRecording(false);
    recordingSessionRef.current = null;
    setRecordingSession(null);
    try {
      const result = await activeRec.stop();
      if (result.blobUrl) URL.revokeObjectURL(result.blobUrl);

      let workingWavB64 = result.wavBase64;
      if (settings.audio.rnnoise_level !== 'off') {
        try {
          const denoised = await apiClient.denoiseAudio({
            wav_base64: result.wavBase64,
            level: settings.audio.rnnoise_level,
          });
          if (denoised.wav_base64) {
            workingWavB64 = denoised.wav_base64;
          }
        } catch {
          // fallback to raw WAV
        }
      }

      const durationSecs = Math.max(1, Math.round(result.durationSecs || recSeconds));
      const wavBytes = base64ToUint8Array(workingWavB64);
      const parsedPcm = decodeWavPcm16Mono(wavBytes);

      let waveformBase64: string | undefined;
      let oggBytes: Uint8Array | null = null;
      if (parsedPcm && parsedPcm.samples.length > 0) {
        waveformBase64 = computeTelegramWaveform5Bit(parsedPcm.samples, 63).packedBase64;
        const bitrate = settings.audio.high_bitrate_voice ? 48000 : 32000;
        oggBytes = await encodePcmToOggOpus(parsedPcm.samples, parsedPcm.sampleRate, bitrate);
      }

      if (oggBytes && oggBytes.length > 0) {
        await apiClient.sendVoice(targetCid, {
          ogg_base64: uint8ArrayToBase64(oggBytes),
          waveform_5bit_base64: waveformBase64,
          duration_secs: durationSecs,
        });
      } else {
        await apiClient.sendVoice(targetCid, {
          wav_base64: workingWavB64,
          waveform_5bit_base64: waveformBase64,
          duration_secs: durationSecs,
        });
      }
      onRefresh?.();
    } catch {
      showToast('Ошибка отправки голосового', 'danger');
    } finally {
      isSendingVoiceRef.current = false;
    }
  };

  if (pickerBridgeRef) {
    pickerBridgeRef.current = {
      insertEmoji: (em: string) => {
        if (composerInputRef.current) {
          composerInputRef.current.insertToken(em);
        } else {
          updateComposerText(`${inputText}${em}`);
        }
      },
      selectSticker: handleSelectSticker,
      selectGif: handleSelectGif,
    };
  }

  return (
    <div className="ios-composer-bar">
      {editingMsg ? (
        <div className="reply-preview-banner">
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
            <IconEdit size={16} />
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 12, fontWeight: 700, color: 'var(--tg-accent)' }}>
                Редактирование
              </div>
              <div
                style={{
                  fontSize: 12,
                  color: 'var(--text-secondary)',
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                }}
              >
                {editingMsg.text}
              </div>
            </div>
          </div>
          <button
            type="button"
            className="ios-composer-action"
            onClick={() => {
              onClearEdit();
              setInputText(getDraftForChat(chat.chat_id));
            }}
            aria-label="Отменить редактирование"
          >
            <IconClose size={14} />
          </button>
        </div>
      ) : (
        replyToMsg && (
          <div className="reply-preview-banner">
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
              <span className="ios-pinned-bar-accent" style={{ height: 28 }} />
              {composerReplyThumb ? (
                <CachedImg src={composerReplyThumb} alt="" negativeOn404 className="bubble-reply-thumb" />
              ) : (
                <IconReply size={16} />
              )}
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: 12, fontWeight: 700, color: 'var(--tg-accent)' }}>
                  В ответ {replyToMsg.sender_name || (replyToMsg.is_outgoing ? 'себе' : chat.title)}
                </div>
                <div
                  style={{
                    fontSize: 12,
                    color: 'var(--text-secondary)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {replyToMsg.text || replyToMsg.media_file_name || 'Медиавложение'}
                </div>
              </div>
            </div>
            <button
              type="button"
              className="ios-composer-action"
              onClick={onClearReply}
              aria-label="Отменить ответ"
            >
              <IconClose size={14} />
            </button>
          </div>
        )
      )}

      <div
        className="td-picker-anchor"
        onMouseEnter={handlePickerHoverEnter}
        onMouseLeave={handlePickerHoverLeave}
      >
        {!dockedPickerOpen && (
          <PanelErrorBoundary panelName="StickerGifPicker">
            <StickerGifPicker
              isOpen={isPickerOpen}
              onClose={() => {
                clearPickerTimers();
                setPickerPinned(false);
                setIsPickerOpen(false);
              }}
              onSelectEmoji={(em) => {
                if (composerInputRef.current) {
                  composerInputRef.current.insertToken(em);
                } else {
                  updateComposerText(`${inputText}${em}`);
                }
              }}
              onSelectSticker={handleSelectSticker}
              onSelectGif={handleSelectGif}
              client={apiClient}
              telegramConnected={telegramConnected}
              localPremiumEnabled={false}
              isSelfPremium={isSelfPremium}
              onRequirePremium={(msg) => showToast(msg || 'Доступно только с Telegram Premium', 'info')}
              powerSaving={settings.advanced.power_saving_disable_animations}
            />
          </PanelErrorBoundary>
        )}
      </div>

      <form
        className="ios-composer-row"
        onSubmit={(e) => {
          e.preventDefault();
          void handleSendText();
        }}
      >
        {isRecording ? (
          <>
            <div className="ios-recording-pill">
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <span className="ios-rec-dot" />
                <span style={{ fontSize: 13.5, fontWeight: 600 }}>
                  Запись · {Math.floor(recSeconds / 60)}:
                  {recSeconds % 60 < 10 ? '0' : ''}
                  {recSeconds % 60}
                </span>
              </div>
              <button
                type="button"
                className="ios-btn-ghost"
                style={{ height: 28, fontSize: 12 }}
                onClick={cancelVoiceRecord}
              >
                Отмена
              </button>
            </div>
            <button
              type="button"
              className="ios-send-circle recording"
              onClick={() => void sendVoiceRecord()}
              title="Отправить голосовое сообщение"
            >
              <IconSend size={18} />
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              className="td-composer-ico-btn"
              onClick={onOpenFilePicker}
              title="Прикрепить фото, видео или файл"
              aria-label="Прикрепить файл"
            >
              <IconPaperclip size={20} />
            </button>

            <div className="ios-composer-pill">
              <RichEmojiComposer
                id="mirage-chat-composer"
                ref={composerInputRef}
                value={inputText}
                placeholder={editingMsg ? t('msg_edit_placeholder') : t('msg_placeholder')}
                apiClient={apiClient}
                onChange={updateComposerText}
                onSubmit={() => void handleSendText()}
                onEditLastMessage={onEditLastMessage}
                onEscape={() => {
                  if (editingMsg) {
                    onClearEdit();
                    setInputText(getDraftForChat(chat.chat_id));
                  } else if (replyToMsg) {
                    onClearReply();
                  }
                }}
              />
            </div>

            <button
              type="button"
              data-picker-toggle="true"
              className={`td-composer-ico-btn ${isPickerOpen || dockedPickerOpen ? 'active' : ''}`}
              onMouseEnter={() => {
                if (!dockedPickerOpen) handlePickerHoverEnter();
              }}
              onMouseLeave={handlePickerHoverLeave}
              onClick={() => {
                clearPickerTimers();
                if (onToggleDockedPicker && typeof window !== 'undefined' && window.innerWidth >= 1160) {
                  setPickerPinned(false);
                  setIsPickerOpen(false);
                  onToggleDockedPicker();
                  return;
                }
                if (isPickerOpen && pickerPinned) {
                  setPickerPinned(false);
                  setIsPickerOpen(false);
                } else {
                  setPickerPinned(true);
                  setIsPickerOpen(true);
                }
              }}
              title="Эмодзи, стикеры и GIF (нажмите, чтобы открыть справа)"
              aria-label="Эмодзи, стикеры и GIF"
            >
              <IconSmile size={20} />
            </button>

            {inputText.trim() || editingMsg ? (
              <button
                type="submit"
                className="td-send-icon-btn"
                disabled={isSending || !inputText.trim()}
                title={editingMsg ? 'Сохранить (Enter)' : 'Отправить (Enter)'}
                aria-label={editingMsg ? 'Сохранить изменения' : 'Отправить сообщение'}
              >
                {editingMsg ? <IconCheck size={19} /> : <IconSendPlane size={19} />}
              </button>
            ) : (
              <button
                type="button"
                className="td-composer-ico-btn td-voice-toggle-ico"
                onPointerDown={(e) => {
                  if (e.button !== 0) return;
                  voiceHoldTriggeredRef.current = false;
                  if (voiceHoldTimerRef.current !== null) {
                    window.clearTimeout(voiceHoldTimerRef.current);
                  }
                  voiceHoldTimerRef.current = window.setTimeout(() => {
                    voiceHoldTriggeredRef.current = true;
                    if (voiceInputMode !== 'mic') {
                      setVoiceInputMode('mic');
                    }
                    void startVoiceRecord();
                  }, 180);
                }}
                onPointerUp={() => {
                  if (voiceHoldTimerRef.current !== null) {
                    window.clearTimeout(voiceHoldTimerRef.current);
                    voiceHoldTimerRef.current = null;
                  }
                  if (!voiceHoldTriggeredRef.current) {
                    setVoiceInputMode((prev) => (prev === 'mic' ? 'video' : 'mic'));
                  }
                }}
                onPointerLeave={() => {
                  if (voiceHoldTimerRef.current !== null) {
                    window.clearTimeout(voiceHoldTimerRef.current);
                    voiceHoldTimerRef.current = null;
                  }
                }}
                onPointerCancel={() => {
                  if (voiceHoldTimerRef.current !== null) {
                    window.clearTimeout(voiceHoldTimerRef.current);
                    voiceHoldTimerRef.current = null;
                  }
                }}
                title={
                  voiceInputMode === 'mic'
                    ? 'Клик — переключить на кружок · Удержание — запись голоса'
                    : 'Клик — переключить на микрофон · Удержание — запись кружка'
                }
                aria-label="Голосовое / видеосообщение"
              >
                {voiceInputMode === 'mic' ? <IconMic size={20} /> : <IconVideoNote size={20} />}
              </button>
            )}
          </>
        )}
      </form>
    </div>
  );
});

const ChatViewInner: React.FC<ChatViewProps> = ({
  chat,
  isSavedMessages = false,
  telegramConnected = false,
  messages,
  apiClient,
  availableReactions = [],
  highlightMessageId,
  pinnedEvent,
  onMessageUpdated,
  onChatUpdated,
  onRefresh,
  onLoadOlder,
  hasMoreOlder = true,
  loadingOlder = false,
  onLoadNewer,
  hasMoreNewer = false,
  loadingNewer = false,
  onJumpToLatestTail,
  onJumpToMessage,
  savedScrollState = null,
  onSaveScrollState,
  onNavigateToChat,
  avatarRefreshKey = 0,
  searchTriggerTick = 0,
  settings,
  wallpaperPreset = 'obsidian',
  customWallpaperUrl = null,
  onGlobalWallpaperChange,
  onPlayTrack,
  transcriptions,
  onToggleTranscribe,
  isInspectorOpen = false,
  onOpenInspector,
  onOpenPeerProfile,
  onOpenMention,
  onOpenWallpapers: _onOpenWallpapers,
  onLeaveChat,
  onBlockPeer,
  onStartCall,
  onVisibleMaxMessageId,
  onMarkMediaRead,
  onJoinChannel,
  isSelfPremium = false,
  selfNameColor = null,
  selfUserId = null,
  selfFullName = null,
  onOpenSelfProfile,
}) => {
  const { showToast } = useToast();
  const { t } = useI18n();
  const blockedPeerIds = useBlockedPeerIds();
  const activeChatIdRef = useRef<number | null>(chat?.chat_id ?? null);
  activeChatIdRef.current = chat?.chat_id ?? null;
  const chatByIdMap = getChatsByIdMap();
  const [peerInfo, setPeerInfo] = useState<PeerInfoDetails | null>(() =>
    chat && apiClient ? apiClient.peekCachedChatInfo(chat.chat_id) : null
  );
  const peerInfoCacheRef = useRef<Map<number, PeerInfoDetails>>(new Map());
  const [headerMenuOpen, setHeaderMenuOpen] = useState(false);
  const [themeDrawerOpen, setThemeDrawerOpen] = useState(false);
  const [exportModalOpen, setExportModalOpen] = useState(false);
  const [perChatThemes, setPerChatThemes] = useState<Record<string, string>>(readPerChatThemes);
  const [perChatWallpapers, setPerChatWallpapers] =
    useState<Record<string, PerChatWallpaperOverride>>(readPerChatWallpapers);
  const [serviceGiftModal, setServiceGiftModal] = useState<StarGiftRecord | null>(null);
  const [stickerPackTarget, setStickerPackTarget] = useState<{
    documentId: string;
    chatId?: number | null;
    messageId?: number | null;
    emoji?: string;
  } | null>(null);
  const pendingJumpRef = useRef<{ chatId: number; messageId: number; flash: boolean } | null>(null);

  useEffect(() => {
    if (!apiClient || !chat) {
      setPeerInfo(null);
      return;
    }
    const reqChatId = chat.chat_id;
    const swrCached =
      peerInfoCacheRef.current.get(reqChatId) ?? apiClient.peekCachedChatInfo(reqChatId);
    setPeerInfo(swrCached ?? null);
    if (!isSavedMessages && (chat.chat_type === 'private' || chat.chat_type === 'channel')) {
      apiClient.prefetchPeerProfile(reqChatId);
    }
    const ac = new AbortController();
    apiClient
      .getChatInfo(reqChatId, ac.signal)
      .then((info) => {
        if (ac.signal.aborted) return;
        peerInfoCacheRef.current.set(reqChatId, info);
        if (peerInfoCacheRef.current.size > 40) {
          const oldest = peerInfoCacheRef.current.keys().next().value;
          if (oldest !== undefined) peerInfoCacheRef.current.delete(oldest);
        }
        setPeerInfo(info);
      })
      .catch(() => {
        // keep cached or null on abort/error
      });
    return () => {
      ac.abort();
    };
  }, [apiClient, chat?.chat_id, isSavedMessages]);

  // Apply real-time pin/unpin events from SSE
  useEffect(() => {
    if (!pinnedEvent || !chat || pinnedEvent.chatId !== chat.chat_id) return;
    setPeerInfo((prev) => {
      if (!prev) return prev;
      if (pinnedEvent.unpinned) {
        return { ...prev, pinned_message_id: null, pinned_message_preview: null };
      }
      const target = messages.find((m) => m.message_id === pinnedEvent.messageId);
      const preview = target?.text?.trim() || (target?.has_media ? 'Медиавложение' : null);
      return {
        ...prev,
        pinned_message_id: pinnedEvent.messageId,
        pinned_message_preview: preview || prev.pinned_message_preview,
      };
    });
  }, [pinnedEvent, chat?.chat_id]);

  const mainRef = useRef<HTMLElement | null>(null);
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const messagesScrollRef = useRef<HTMLDivElement | null>(null);
  const virtualBoxRef = useRef<HTMLDivElement | null>(null);
  const bottomAnchorRef = useRef<HTMLDivElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const prevChatIdRef = useRef<number | null>(null);
  const scrolledChatIdRef = useRef<number | null>(null);
  const stickToBottomRef = useRef<boolean>(true);
  const userScrolledUpRef = useRef<boolean>(false);
  const prevTailMsgIdRef = useRef<number>(0);
  const mediaMapCacheRef = useRef<Map<number, Record<number, MediaRecord[]>>>(new Map());

  useEffect(() => {
    const onRamTrim = (ev: Event) => {
      const aggressive = Boolean((ev as CustomEvent<{ aggressive?: boolean }>).detail?.aggressive);
      if (aggressive) {
        mediaMapCacheRef.current.clear();
        peerInfoCacheRef.current.clear();
      } else {
        while (mediaMapCacheRef.current.size > 6) {
          const oldest = mediaMapCacheRef.current.keys().next().value;
          if (oldest === undefined) break;
          mediaMapCacheRef.current.delete(oldest);
        }
      }
    };
    window.addEventListener('mirage:ram-trim', onRamTrim);
    return () => window.removeEventListener('mirage:ram-trim', onRamTrim);
  }, []);
  const exactScrollTopCacheRef = useRef<
    Map<number, { scrollTop: number; scrollHeight: number; atBottom: boolean; lastMsgId: number }>
  >(new Map());
  const fetchedMediaIdsRef = useRef<Set<number>>(new Set());
  const seenChatRef = useRef<number | null>(null);
  const seenMsgIdsRef = useRef<Set<number>>(new Set());
  const maxSeenMsgIdRef = useRef<number>(0);
  const freshMsgIdsRef = useRef<Set<number>>(new Set());
  const prevScrollHeightRef = useRef<number | null>(null);
  const prevOldestIdRef = useRef<number | null>(null);
  const loadingOlderLocalRef = useRef<boolean>(false);
  const loadingNewerLocalRef = useRef<boolean>(false);
  const latestScrollSnapshotRef = useRef<ChatScrollState | null>(null);
  const userJumpedBottomChatRef = useRef<number | null>(null);
  const cancelSettleGuardRef = useRef<(() => void) | null>(null);
  const dragDepthRef = useRef<number>(0);

  const [replyToMsg, setReplyToMsg] = useState<MessageRecord | null>(null);
  const [editingMsg, setEditingMsg] = useState<MessageRecord | null>(null);

  const [mediaMap, setMediaMap] = useState<Record<number, MediaRecord[]>>({});
  const [mediaRetryMap, setMediaRetryMap] = useState<Record<number, number>>({});
  const [_failedImages, setFailedImages] = useState<Record<number, boolean>>({});

  const [lightboxState, setLightboxState] = useState<LightboxMediaItem | null>(null);

  // Selection & Context Menu & Modals
  const [dockedPickerOpen, setDockedPickerOpen] = useState(false);
  const [rightPickerWidth, setRightPickerWidth] = useState<number>(() => {
    try {
      const n = Number(localStorage.getItem('mirage_right_picker_width_v1'));
      if (Number.isFinite(n) && n >= 260 && n <= 440) return n;
    } catch {
      // ignore
    }
    return 320;
  });
  const rightPickerRef = useRef<HTMLElement | null>(null);
  const rightPickerWidthRef = useRef(rightPickerWidth);
  rightPickerWidthRef.current = rightPickerWidth;
  const rightResizingRef = useRef(false);
  const composerPickerBridgeRef = useRef<ComposerPickerBridge | null>(null);
  const [selectionMode, setSelectionMode] = useState(false);
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [isDeletingBatch, setIsDeletingBatch] = useState(false);
  const [deleteConfirm, setDeleteConfirm] = useState<{
    messageIds: number[];
    fromLightbox?: boolean;
  } | null>(null);
  const [deleteRevokeForAll, setDeleteRevokeForAll] = useState(true);
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; msg: MessageRecord } | null>(null);
  const [forwardMsg, setForwardMsg] = useState<MessageRecord | null>(null);
  const [editHistoryModal, setEditHistoryModal] = useState<{
    msg: MessageRecord;
    edits: MessageEditRecord[];
  } | null>(null);

  // Inline chat search
  const [chatSearchOpen, setChatSearchOpen] = useState(false);
  const [chatSearchQuery, setChatSearchQuery] = useState('');
  const [activeMatchIdx, setActiveMatchIdx] = useState(0);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const jumpRafRef = useRef<number | null>(null);
  const loadOlderRafRef = useRef<number | null>(null);
  const reactionBurstRafRef = useRef<number | null>(null);

  // Multi-file Attachment Staging Modal
  const [pendingFiles, setPendingFiles] = useState<File[]>([]);
  const [pendingCompress, setPendingCompress] = useState<boolean>(true);
  const [pendingCaption, setPendingCaption] = useState<string>('');
  const [isSendingFiles, setIsSendingFiles] = useState(false);
  const [isDraggingFile, setIsDraggingFile] = useState(false);

  // Scroll state & throttled handlers for 240+ FPS scrolling
  const [showScrollBottom, setShowScrollBottom] = useState(false);
  const showScrollBottomRef = useRef<boolean>(false);
  const scrollRafRef = useRef<number | null>(null);
  const scrollSnapTimerRef = useRef<number | null>(null);
  const prevScrollTopRef = useRef<number>(0);
  const lastUserUpIntentAtRef = useRef<number>(0);
  const [isTogglingMute, setIsTogglingMute] = useState(false);
  const [isJoiningChannel, setIsJoiningChannel] = useState(false);
  const [burstTargetMsgId, setBurstTargetMsgId] = useState<number | null>(null);
  const [burstTargetSlug, setBurstTargetSlug] = useState<string | null>(null);
  const [translatedTexts, setTranslatedTexts] = useState<
    Record<number, { text: string; lang: string }>
  >({});
  const [translatingMsgId, setTranslatingMsgId] = useState<number | null>(null);
  const [chatTranslateActive, setChatTranslateActive] = useState(false);
  const [chatTranslatingAll, setChatTranslatingAll] = useState(false);
  const [portalBurst, setPortalBurst] = useState<{ id: number; x: number; y: number; emoji: string } | null>(null);
  const burstTimerRef = useRef<number | null>(null);
  const [activeEffects, setActiveEffects] = useState<ActiveReactionEffect[]>([]);
  const [pinnedIdx, setPinnedIdx] = useState(0);
  const [pinnedMenuOpen, setPinnedMenuOpen] = useState(false);
  const [flashReplyMsgId, setFlashReplyMsgId] = useState<number | null>(null);
  const flashReplyTimerRef = useRef<number | null>(null);
  const [revealedSpoilers, setRevealedSpoilers] = useState<Record<number, boolean>>({});

  useEffect(() => {
    return () => {
      if (burstTimerRef.current !== null) window.clearTimeout(burstTimerRef.current);
      if (flashReplyTimerRef.current !== null) window.clearTimeout(flashReplyTimerRef.current);
      if (scrollSnapTimerRef.current !== null) window.clearTimeout(scrollSnapTimerRef.current);
      if (jumpRafRef.current !== null) window.cancelAnimationFrame(jumpRafRef.current);
      if (loadOlderRafRef.current !== null) window.cancelAnimationFrame(loadOlderRafRef.current);
      if (reactionBurstRafRef.current !== null) window.cancelAnimationFrame(reactionBurstRafRef.current);
      cancelSettleGuardRef.current?.();
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        if (!chat || document.querySelector('dialog[open], [role="dialog"][aria-modal="true"]')) return;
        e.preventDefault();
        setChatSearchOpen(true);
        window.setTimeout(() => searchInputRef.current?.focus(), 0);
        return;
      }
      if (e.key === 'Escape') {
        if (contextMenu) {
          setContextMenu(null);
        } else if (chatSearchOpen) {
          setChatSearchOpen(false);
          setChatSearchQuery('');
        } else if (selectionMode) {
          setSelectionMode(false);
          setSelectedIds([]);
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [chat, contextMenu, chatSearchOpen, selectionMode]);

  useEffect(() => {
    if (!headerMenuOpen) return;
    const onDocClick = () => setHeaderMenuOpen(false);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setHeaderMenuOpen(false);
    };
    window.addEventListener('click', onDocClick);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('click', onDocClick);
      window.removeEventListener('keydown', onKey);
    };
  }, [headerMenuOpen]);

  const setShowScrollBottomSafe = useCallback((next: boolean) => {
    if (showScrollBottomRef.current !== next) {
      showScrollBottomRef.current = next;
      setShowScrollBottom(next);
    }
  }, []);

  // Open inline search if triggered externally (from ProfileInspector)
  useEffect(() => {
    if (searchTriggerTick > 0) {
      setChatSearchOpen(true);
    }
  }, [searchTriggerTick]);

  // Reset per-chat state cleanly on chat change (preserving per-chat mediaMap & exact scrollTop in RAM for zero-shake re-entry!)
  useLayoutEffect(() => {
    const cid = chat?.chat_id ?? null;
    if (prevChatIdRef.current !== cid) {
      const prevCid = prevChatIdRef.current;
      const el = messagesScrollRef.current;
      // Save exact pixel scrollTop of outgoing chat synchronously BEFORE switching
      if (prevCid !== null && el && el.scrollHeight > 0) {
        const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
        const lastMsg = messages.length > 0 && messages[0]?.chat_id === prevCid
          ? messages[messages.length - 1].message_id
          : 0;
        exactScrollTopCacheRef.current.set(prevCid, {
          scrollTop: el.scrollTop,
          scrollHeight: el.scrollHeight,
          atBottom: !hasMoreNewer && distFromBottom <= 36,
          lastMsgId: lastMsg,
        });
        if (exactScrollTopCacheRef.current.size > 60) {
          const oldest = exactScrollTopCacheRef.current.keys().next().value;
          if (oldest !== undefined) exactScrollTopCacheRef.current.delete(oldest);
        }
      }

      prevChatIdRef.current = cid;
      const shouldStartMidHistory = Boolean(
        savedScrollState && !savedScrollState.at_bottom && savedScrollState.anchor_message_id
      );
      stickToBottomRef.current = !shouldStartMidHistory;
      userScrolledUpRef.current = shouldStartMidHistory;
      prevScrollTopRef.current = 0;
      lastUserUpIntentAtRef.current = 0;
      prevTailMsgIdRef.current = 0;
      fetchedMediaIdsRef.current.clear();
      seenChatRef.current = cid;
      seenMsgIdsRef.current.clear();
      maxSeenMsgIdRef.current = 0;
      freshMsgIdsRef.current.clear();
      prevScrollHeightRef.current = null;
      prevOldestIdRef.current = null;
      loadingOlderLocalRef.current = false;
      loadingNewerLocalRef.current = false;
      userJumpedBottomChatRef.current = null;
      cancelSettleGuardRef.current?.();
      cancelSettleGuardRef.current = null;
      latestScrollSnapshotRef.current = null;

      // Restore cached mediaMap synchronously so media heights NEVER jump on chat re-entry!
      const cachedMedia = cid !== null ? mediaMapCacheRef.current.get(cid) : undefined;
      if (cachedMedia) {
        setMediaMap(cachedMedia);
        for (const midStr of Object.keys(cachedMedia)) {
          fetchedMediaIdsRef.current.add(Number(midStr));
        }
      } else {
        setMediaMap({});
      }
      setMediaRetryMap({});
      setFailedImages({});
      setSelectionMode(false);
      setSelectedIds([]);
      setReplyToMsg(null);
      setEditingMsg(null);
      setForwardMsg(null);
      setContextMenu(null);
      setHeaderMenuOpen(false);
      setThemeDrawerOpen(false);
      setExportModalOpen(false);
      setServiceGiftModal(null);
      setStickerPackTarget(null);
      pendingJumpRef.current = null;
      setPendingFiles([]);
      setPendingCaption('');
      setChatSearchOpen(false);
      setChatSearchQuery('');
      setPinnedIdx(0);
      setPinnedMenuOpen(false);
      setFlashReplyMsgId(null);
      setRevealedSpoilers({});
      setActiveEffects([]);
      setTranslatedTexts({});
      setTranslatingMsgId(null);
      setChatTranslateActive(false);
      setChatTranslatingAll(false);
      setShowScrollBottomSafe(false);
      if (scrollRafRef.current !== null) {
        window.cancelAnimationFrame(scrollRafRef.current);
        scrollRafRef.current = null;
      }
      if (scrollSnapTimerRef.current !== null) {
        window.clearTimeout(scrollSnapTimerRef.current);
        scrollSnapTimerRef.current = null;
      }
      scrolledChatIdRef.current = null;
    }
  }, [chat?.chat_id, setShowScrollBottomSafe]);

  const effectiveMessages = useMemo(() => {
    const shadowBan = Boolean(settings.privacy.shadow_ban_blocked_users && blockedPeerIds.size > 0);
    const filtered = shadowBan
      ? messages.filter((m) => !(m.sender_id && !m.is_outgoing && blockedPeerIds.has(m.sender_id)))
      : messages;
    if (!isSavedMessages) return filtered;
    let needsFix = false;
    for (const m of filtered) {
      if (!m.is_outgoing) {
        needsFix = true;
        break;
      }
    }
    if (!needsFix) return filtered;
    return filtered.map((m) => (m.is_outgoing ? m : { ...m, is_outgoing: true }));
  }, [messages, isSavedMessages, settings.privacy.shadow_ban_blocked_users, blockedPeerIds]);

  const daySections = useMemo(() => buildDaySections(effectiveMessages), [effectiveMessages]);
  const { rows: feedRows, msgIdToIndex } = useMemo(
    () => buildFlatFeedRows(daySections),
    [daySections]
  );

  const availableReactionMap = useMemo(() => {
    const map = new Map<string, AvailableReactionRecord>();
    for (const item of availableReactions) {
      if (item.emoji) map.set(item.emoji, item);
    }
    return map;
  }, [availableReactions]);

  const pinnedList = useMemo<PinnedMessageSummary[]>(() => {
    if (peerInfo?.pinned_messages && peerInfo.pinned_messages.length > 0) {
      return [...peerInfo.pinned_messages].sort((a, b) => b.message_id - a.message_id);
    }
    if (peerInfo?.pinned_message_id) {
      return [
        {
          message_id: peerInfo.pinned_message_id,
          preview: peerInfo.pinned_message_preview || `Сообщение #${peerInfo.pinned_message_id}`,
        },
      ];
    }
    return [];
  }, [peerInfo]);

  const feedRowsRef = useRef(feedRows);
  feedRowsRef.current = feedRows;
  const estimateFeedRowSizeCb = useCallback(
    (index: number) => estimateFeedRowHeight(feedRowsRef.current[index]),
    []
  );
  const getFeedItemKeyCb = useCallback(
    (index: number) => feedRowsRef.current[index]?.key ?? index,
    []
  );

  const virtualizer = useVirtualizer({
    count: feedRows.length,
    getScrollElement: () => messagesScrollRef.current,
    estimateSize: estimateFeedRowSizeCb,
    overscan: 4,
    getItemKey: getFeedItemKeyCb,
  });

  // When pinned to bottom, ResizeObserver keeps scrollTop === scrollHeight in one shot;
  // disable TanStack per-item scrollTo adjustments so row measurements NEVER fight bottom-lock!
  virtualizer.shouldAdjustScrollPositionOnItemSizeChange = (item, _delta, instance) => {
    if (Math.abs(_delta) < 1) {
      return false;
    }
    if (stickToBottomRef.current && !userScrolledUpRef.current && !hasMoreNewer) {
      return false;
    }
    return item.start < (instance.scrollOffset ?? 0);
  };

  const composerReplyThumb = useMemo(() => {
    if (!apiClient || !replyToMsg || !replyToMsg.has_media) return null;
    if (
      replyToMsg.media_kind === 'photo' ||
      replyToMsg.media_kind === 'video' ||
      replyToMsg.media_kind === 'gif' ||
      replyToMsg.media_kind === 'round_video'
    ) {
      return apiClient.getMessageThumbUrl(replyToMsg.chat_id, replyToMsg.message_id);
    }
    return null;
  }, [apiClient, replyToMsg]);

  const galleryItems = useMemo<LightboxMediaItem[]>(() => {
    if (!lightboxState || !apiClient) return [];
    const out: LightboxMediaItem[] = [];
    for (const m of messages) {
      if (!m.has_media) continue;
      const k = String(m.media_kind || '');
      const records = mediaMap[m.message_id];
      const isDocImage =
        k === 'document' &&
        (/\.(png|jpe?g|webp|gif)$/i.test(m.media_file_name || '') ||
          (records?.[0]?.mime_type || '').startsWith('image/'));
      if (k !== 'photo' && k !== 'video' && k !== 'gif' && !isDocImage) continue;
      const retryN = mediaRetryMap[m.message_id] || 0;
      const rawUrl =
        records && records.length > 0
          ? apiClient.getMediaUrl(records[0].id)
          : apiClient.getMessageMediaUrl(m.chat_id, m.message_id);
      const url =
        retryN > 0 ? `${rawUrl}${rawUrl.includes('?') ? '&' : '?'}_r=${retryN}` : rawUrl;
      out.push({
        url,
        thumbUrl: apiClient.getMessageThumbUrl(m.chat_id, m.message_id),
        kind: isDocImage ? 'photo' : k,
        fileName: m.media_file_name || undefined,
        caption: m.text || undefined,
        date: m.sent_at,
        messageId: m.message_id,
      });
    }
    return out;
  }, [lightboxState, apiClient, messages, mediaMap, mediaRetryMap]);

  const handleRevealSpoiler = useCallback((msgId: number) => {
    setRevealedSpoilers((prev) => ({ ...prev, [msgId]: true }));
  }, []);

  const computeScrollSnapshot = useCallback((): ChatScrollState | null => {
    const cid = chat?.chat_id ?? null;
    const el = messagesScrollRef.current;
    if (!cid || !el || messages.length === 0 || messages[0]?.chat_id !== cid) {
      return null;
    }
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    const nowSec = Math.floor(Date.now() / 1000);
    // STRICT: Only persist a mid-history anchor when user genuinely scrolled up > 240px away from bottom
    if (
      !hasMoreNewer &&
      (stickToBottomRef.current || !userScrolledUpRef.current || distFromBottom <= 240)
    ) {
      return {
        chat_id: cid,
        anchor_message_id: null,
        anchor_offset_px: 0,
        at_bottom: true,
        updated_at: nowSec,
      };
    }

    const vItems = virtualizer.getVirtualItems();
    const targetY = el.scrollTop + el.clientHeight * 0.42;
    let chosenId: number | null = null;
    let chosenOffset = 0;
    for (const vRow of vItems) {
      if (vRow.end >= targetY) {
        const row = feedRowsRef.current[vRow.index];
        if (row && row.type === 'entry') {
          chosenId = row.entry.head.message_id;
          chosenOffset = Math.round(vRow.start - el.scrollTop);
          break;
        }
      }
    }
    if (chosenId === null) {
      for (const vRow of vItems) {
        if (vRow.end > el.scrollTop + 4) {
          const row = feedRowsRef.current[vRow.index];
          if (row && row.type === 'entry') {
            chosenId = row.entry.head.message_id;
            chosenOffset = Math.round(vRow.start - el.scrollTop);
            break;
          }
        }
      }
    }
    if (chosenId === null) {
      return null;
    }
    return {
      chat_id: cid,
      anchor_message_id: chosenId,
      anchor_offset_px: chosenOffset,
      at_bottom: false,
      updated_at: nowSec,
    };
  }, [chat?.chat_id, messages, hasMoreNewer, virtualizer]);

  // Opt-in diagnostic interceptor on scroll container (0 overhead unless localStorage.mirage_scroll_diag === '1')
  useEffect(() => {
    if (!isScrollDiagEnabled()) return;
    const el = messagesScrollRef.current;
    if (!el) return;
    const protoDesc =
      Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop') ||
      Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollTop');
    if (!protoDesc?.get || !protoDesc?.set) return;
    const origGet = protoDesc.get;
    const origSet = protoDesc.set;
    const origScrollTo = el.scrollTo.bind(el);
    let writeCount = 0;

    try {
      Object.defineProperty(el, 'scrollTop', {
        configurable: true,
        get() {
          return origGet.call(this);
        },
        set(val: number) {
          const before = origGet.call(this);
          const sh = this.scrollHeight;
          const ch = this.clientHeight;
          origSet.call(this, val);
          const after = origGet.call(this);
          writeCount++;
          if (Math.abs(after - before) >= 1 || val === 0 || writeCount <= 40) {
            logScrollDiag('dom.setScrollTop', {
              cid: prevChatIdRef.current,
              n: writeCount,
              before: Math.round(before),
              val: Math.round(val),
              after: Math.round(after),
              sh: Math.round(sh),
              ch: Math.round(ch),
              dist: Math.round(sh - after - ch),
              stick: stickToBottomRef.current,
              userUp: userScrolledUpRef.current,
              stack: compactStack(2, 5),
            });
          }
        },
      });
      (el as unknown as { scrollTo: typeof el.scrollTo }).scrollTo = ((
        arg1: ScrollToOptions | number,
        arg2?: number
      ) => {
        const before = origGet.call(el);
        const sh = el.scrollHeight;
        const ch = el.clientHeight;
        if (typeof arg1 === 'object' && arg1 !== null) {
          origScrollTo(arg1);
        } else {
          origScrollTo(arg1, arg2 ?? 0);
        }
        const after = origGet.call(el);
        logScrollDiag('dom.scrollTo', {
          cid: prevChatIdRef.current,
          arg: typeof arg1 === 'object' ? arg1 : { x: arg1, y: arg2 },
          before: Math.round(before),
          after: Math.round(after),
          sh: Math.round(sh),
          ch: Math.round(ch),
          dist: Math.round(sh - after - ch),
          stick: stickToBottomRef.current,
          userUp: userScrolledUpRef.current,
          stack: compactStack(2, 5),
        });
      }) as typeof el.scrollTo;
    } catch {
      // ignore if non-configurable
    }

    return () => {
      try {
        delete (el as unknown as Record<string, unknown>).scrollTop;
        (el as unknown as { scrollTo: typeof el.scrollTo }).scrollTo = origScrollTo;
      } catch {
        // ignore
      }
    };
  }, [chat?.chat_id]);

  // Continuous zero-jerk bottom lock across virtualizer row measurement & image decode
  // Respects user upward scroll intent so ResizeObserver NEVER fights the user!
  useEffect(() => {
    const box = virtualBoxRef.current;
    const scrollEl = messagesScrollRef.current;
    if (!box || !scrollEl || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      const blocked =
        !stickToBottomRef.current ||
        userScrolledUpRef.current ||
        hasMoreNewer ||
        performance.now() - lastUserUpIntentAtRef.current < 500;
      if (isScrollDiagEnabled()) {
        logScrollDiag('chat.resizeObserver', {
          cid: chat?.chat_id ?? null,
          st: Math.round(scrollEl.scrollTop),
          sh: Math.round(scrollEl.scrollHeight),
          ch: Math.round(scrollEl.clientHeight),
          boxH: Math.round(box.getBoundingClientRect().height),
          stick: stickToBottomRef.current,
          userUp: userScrolledUpRef.current,
          hasMoreNewer,
          blocked,
        });
      }
      if (blocked) {
        return;
      }
      scrollEl.scrollTop = scrollEl.scrollHeight;
      prevScrollTopRef.current = scrollEl.scrollTop;
    });
    ro.observe(box);
    return () => ro.disconnect();
  }, [chat?.chat_id, hasMoreNewer]);

  // Defer scroll-state persistence until scrolling genuinely settles via native `scrollend` (with fallback)
  useEffect(() => {
    const el = messagesScrollRef.current;
    if (!el || !chat?.chat_id) return;
    const persistSettled = () => {
      const snap = computeScrollSnapshot();
      if (snap) {
        latestScrollSnapshotRef.current = snap;
        onSaveScrollState?.(snap, false);
      }
    };
    if ('onscrollend' in window) {
      el.addEventListener('scrollend', persistSettled, { passive: true });
      return () => {
        el.removeEventListener('scrollend', persistSettled);
      };
    }
    return undefined;
  }, [chat?.chat_id, computeScrollSnapshot, onSaveScrollState]);

  const startScrollSettleGuard = useCallback(
    (
      mode: 'bottom' | 'anchor',
      anchorTarget: { messageId: number; offsetPx: number } | null,
      durationMs = 520
    ) => {
      cancelSettleGuardRef.current?.();
      const el = messagesScrollRef.current;
      if (!el) return;

      let stopped = false;
      let rafId = 0;
      const startTime = performance.now();

      const stop = () => {
        if (stopped) return;
        stopped = true;
        window.cancelAnimationFrame(rafId);
        el.removeEventListener('wheel', stop);
        el.removeEventListener('pointerdown', stop);
        el.removeEventListener('touchstart', stop);
        el.removeEventListener('keydown', stop);
        if (cancelSettleGuardRef.current === stop) {
          cancelSettleGuardRef.current = null;
        }
      };

      el.addEventListener('wheel', stop, { passive: true });
      el.addEventListener('pointerdown', stop, { passive: true });
      el.addEventListener('touchstart', stop, { passive: true });
      el.addEventListener('keydown', stop);

      const tick = () => {
        if (stopped) return;
        if (mode === 'bottom') {
          el.scrollTop = el.scrollHeight;
        } else if (anchorTarget) {
          const targetEl = document.getElementById(`msg-bubble-${anchorTarget.messageId}`);
          if (targetEl) {
            const delta =
              targetEl.getBoundingClientRect().top -
              el.getBoundingClientRect().top -
              anchorTarget.offsetPx;
            if (Math.abs(delta) > 1) {
              el.scrollTop += delta;
            }
          }
        }
        if (performance.now() - startTime < durationMs) {
          rafId = window.requestAnimationFrame(tick);
        } else {
          stop();
        }
      };

      cancelSettleGuardRef.current = stop;
      rafId = window.requestAnimationFrame(tick);
    },
    []
  );

  // Flush saved scroll snapshot on chat switch, unmount, and window hide/close
  useEffect(() => {
    const outgoingChatId = chat?.chat_id ?? null;
    const flushNow = () => {
      const snap = latestScrollSnapshotRef.current;
      if (snap && outgoingChatId && snap.chat_id === outgoingChatId) {
        onSaveScrollState?.(snap, true);
      }
    };
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') {
        const fresh = computeScrollSnapshot();
        if (fresh) latestScrollSnapshotRef.current = fresh;
        flushNow();
      }
    };
    window.addEventListener('beforeunload', flushNow);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('beforeunload', flushNow);
      document.removeEventListener('visibilitychange', onVisibility);
      flushNow();
    };
  }, [chat?.chat_id, computeScrollSnapshot, onSaveScrollState]);

  // Preserve upward infinite-scroll anchor OR restore persisted mid-history anchor OR snap to bottom before paint
  useLayoutEffect(() => {
    const cid = chat?.chat_id ?? null;
    const el = messagesScrollRef.current;
    if (!cid || !el || messages.length === 0) return;
    if (messages[0]?.chat_id !== cid) return;

    const diagOn = isScrollDiagEnabled();
    const baseDiag = diagOn
      ? (() => {
          const vItems = virtualizer.getVirtualItems();
          const vRange = vItems.length > 0 ? `${vItems[0].index}..${vItems[vItems.length - 1].index}` : 'empty';
          return {
            cid,
            msgsLen: messages.length,
            firstId: messages[0]?.message_id ?? null,
            lastId: messages[messages.length - 1]?.message_id ?? null,
            rowsLen: feedRows.length,
            totalSize: Math.round(virtualizer.getTotalSize()),
            vRange,
            st: Math.round(el.scrollTop),
            sh: Math.round(el.scrollHeight),
            ch: Math.round(el.clientHeight),
            scrolledCid: scrolledChatIdRef.current,
            stick: stickToBottomRef.current,
            userUp: userScrolledUpRef.current,
            hasMoreNewer,
            hl: highlightMessageId ?? null,
            savedAnchor: savedScrollState?.anchor_message_id ?? null,
            savedAtBottom: savedScrollState?.at_bottom ?? null,
          };
        })()
      : {};

    if (prevScrollHeightRef.current !== null && prevOldestIdRef.current !== null) {
      if (messages[0].message_id < prevOldestIdRef.current) {
        const delta = el.scrollHeight - prevScrollHeightRef.current;
        logScrollDiag('chat.layout.prependAnchor', { ...baseDiag, delta: Math.round(delta), prevOldest: prevOldestIdRef.current });
        if (delta > 0) {
          el.scrollTop += delta;
        }
        prevScrollHeightRef.current = null;
        prevOldestIdRef.current = null;
      }
    }

    if (scrolledChatIdRef.current !== cid && !highlightMessageId) {
      const forceBottom = userJumpedBottomChatRef.current === cid;
      const exactCached = exactScrollTopCacheRef.current.get(cid);
      const latestMsgId = messages[messages.length - 1]?.message_id ?? 0;

      // Fast-path 1: Returning to a chat already cached in RAM -> restore EXACT scrollTop synchronously with ZERO shake!
      if (!forceBottom && exactCached && exactCached.lastMsgId === latestMsgId && !exactCached.atBottom) {
        logScrollDiag('chat.layout.firstOpen.ramCache', { ...baseDiag, exactCached });
        scrolledChatIdRef.current = cid;
        el.scrollTop = exactCached.scrollTop;
        const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
        setShowScrollBottomSafe(distFromBottom > 200 || hasMoreNewer);
        return;
      }

      if (
        !forceBottom &&
        savedScrollState &&
        !savedScrollState.at_bottom &&
        savedScrollState.anchor_message_id
      ) {
        const targetRowIdx = msgIdToIndex.get(savedScrollState.anchor_message_id);
        if (targetRowIdx !== undefined) {
          logScrollDiag('chat.layout.firstOpen.savedAnchor', { ...baseDiag, targetRowIdx });
          virtualizer.scrollToIndex(targetRowIdx, { align: 'start', behavior: 'auto' });
          scrolledChatIdRef.current = cid;
          setShowScrollBottomSafe(true);
          latestScrollSnapshotRef.current = savedScrollState;
          startScrollSettleGuard(
            'anchor',
            {
              messageId: savedScrollState.anchor_message_id,
              offsetPx: savedScrollState.anchor_offset_px,
            },
            140
          );
          return;
        }
      }

      logScrollDiag('chat.layout.firstOpen.bottom', baseDiag);
      scrolledChatIdRef.current = cid;
      stickToBottomRef.current = !hasMoreNewer;
      userScrolledUpRef.current = Boolean(hasMoreNewer);
      prevTailMsgIdRef.current = latestMsgId;
      if (feedRows.length > 0) {
        virtualizer.scrollToIndex(feedRows.length - 1, { align: 'end', behavior: 'auto' });
      }
      el.scrollTop = el.scrollHeight;
      prevScrollTopRef.current = el.scrollTop;
      setShowScrollBottomSafe(hasMoreNewer);
      return;
    }

    // Stage 2 / MTProto tail fill / live incoming message sync:
    // Whenever pinned at bottom (user has NOT scrolled up), ALWAYS stay glued to the latest message
    // even if Stage 2 prepended older messages (e.g. 5 msgs -> 60 msgs with the same latestMsgId)!
    const latestMsgId = messages[messages.length - 1]?.message_id ?? 0;
    if (
      stickToBottomRef.current &&
      !userScrolledUpRef.current &&
      !hasMoreNewer &&
      !highlightMessageId &&
      performance.now() - lastUserUpIntentAtRef.current > 500
    ) {
      logScrollDiag('chat.layout.stage2PinBottom', baseDiag);
      prevTailMsgIdRef.current = latestMsgId;
      if (feedRows.length > 0) {
        virtualizer.scrollToIndex(feedRows.length - 1, { align: 'end', behavior: 'auto' });
      }
      el.scrollTop = el.scrollHeight;
      prevScrollTopRef.current = el.scrollTop;
      setShowScrollBottomSafe(false);
    } else {
      logScrollDiag('chat.layout.noop', baseDiag);
      if (latestMsgId > prevTailMsgIdRef.current) {
        prevTailMsgIdRef.current = latestMsgId;
      }
    }
  }, [
    chat?.chat_id,
    messages,
    feedRows.length,
    msgIdToIndex,
    virtualizer,
    highlightMessageId,
    savedScrollState,
    hasMoreNewer,
    startScrollSettleGuard,
    setShowScrollBottomSafe,
  ]);

  // Track which message IDs arrived live while already viewing this chat
  useMemo(() => {
    const cid = chat?.chat_id ?? null;
    if (!cid || messages.length === 0 || messages[0]?.chat_id !== cid) return;
    if (seenChatRef.current !== cid) {
      seenChatRef.current = cid;
      seenMsgIdsRef.current.clear();
      maxSeenMsgIdRef.current = 0;
      freshMsgIdsRef.current.clear();
    }
    if (seenMsgIdsRef.current.size === 0) {
      let maxId = 0;
      for (const m of messages) {
        seenMsgIdsRef.current.add(m.message_id);
        if (m.message_id > maxId) maxId = m.message_id;
      }
      maxSeenMsgIdRef.current = maxId;
      return;
    }
    for (const m of messages) {
      if (!seenMsgIdsRef.current.has(m.message_id)) {
        seenMsgIdsRef.current.add(m.message_id);
        if (m.message_id > maxSeenMsgIdRef.current) {
          freshMsgIdsRef.current.add(m.message_id);
          maxSeenMsgIdRef.current = m.message_id;
        }
      }
    }
  }, [chat?.chat_id, messages]);

  // Tail-first lazy media metadata fetch: ONLY fetch metadata for rows currently inside
  // the visible virtualizer window (newest/bottom first!) — NEVER iterates top-down from messages[0]!
  const visibleRowRangeKey = (() => {
    const items = virtualizer.getVirtualItems();
    if (items.length === 0) return '';
    return `${items[0].index}:${items[items.length - 1].index}`;
  })();

  useEffect(() => {
    if (!apiClient || !chat || feedRows.length === 0) return;
    let cancelled = false;
    const ac = new AbortController();
    const timer = window.setTimeout(() => {
      if (cancelled) return;
      const items = virtualizer.getVirtualItems();
      const preloadMargin = settings.network.preload_media_on_scroll ? 6 : 0;
      const startIdx =
        items.length > 0 ? Math.max(0, items[0].index - preloadMargin) : Math.max(0, feedRows.length - 24);
      const endIdx =
        items.length > 0
          ? Math.min(feedRows.length - 1, items[items.length - 1].index + preloadMargin)
          : feedRows.length - 1;

      const toFetch: MessageRecord[] = [];
      // Walk newest -> oldest (bottom -> top) so visible latest photos/videos resolve FIRST!
      for (let i = endIdx; i >= startIdx; i--) {
        const row = feedRows[i];
        if (!row || row.type !== 'entry') continue;
        for (const m of row.entry.items) {
          if (
            m.has_media &&
            m.media_kind !== 'sticker' &&
            !fetchedMediaIdsRef.current.has(m.message_id)
          ) {
            toFetch.push(m);
          }
        }
      }
      if (toFetch.length === 0) return;

      const batchTargets = toFetch.slice(0, 14);
      batchTargets.forEach((m) => fetchedMediaIdsRef.current.add(m.message_id));

      const targetCid = chat.chat_id;
      const batchIds = Array.from(new Set(batchTargets.map((m) => m.message_id)));
      void apiClient
        .listMediaBatch(targetCid, batchIds, ac.signal)
        .then((byId) => {
          if (cancelled || ac.signal.aborted) {
            batchTargets.forEach((m) => fetchedMediaIdsRef.current.delete(m.message_id));
            return;
          }
          const merged: Record<number, MediaRecord[]> = {};
          let hasAny = false;
          for (const m of batchTargets) {
            const recs = byId[String(m.message_id)] || [];
            if (recs.length > 0) {
              merged[m.message_id] = recs;
              hasAny = true;
            }
          }
          if (!hasAny) return;
          setMediaMap((prev) => {
            const next = { ...prev, ...merged };
            mediaMapCacheRef.current.set(targetCid, next);
            while (mediaMapCacheRef.current.size > 6) {
              const oldest = mediaMapCacheRef.current.keys().next().value;
              if (oldest === undefined) break;
              mediaMapCacheRef.current.delete(oldest);
            }
            return next;
          });
        })
        .catch(() => {
          if (cancelled || ac.signal.aborted) {
            batchTargets.forEach((m) => fetchedMediaIdsRef.current.delete(m.message_id));
            return;
          }
          void Promise.allSettled(
            batchTargets.map((m) =>
              apiClient.listMedia(m.chat_id, m.message_id, ac.signal).then((records) => ({
                messageId: m.message_id,
                chatId: m.chat_id,
                records,
              }))
            )
          ).then((results) => {
            if (cancelled || ac.signal.aborted) {
              batchTargets.forEach((m) => fetchedMediaIdsRef.current.delete(m.message_id));
              return;
            }
            const merged: Record<number, MediaRecord[]> = {};
            let hasAny = false;
            results.forEach((res, idx) => {
              const m = batchTargets[idx];
              if (res.status === 'fulfilled') {
                if (res.value.records.length > 0) {
                  merged[res.value.messageId] = res.value.records;
                  hasAny = true;
                }
              } else {
                fetchedMediaIdsRef.current.delete(m.message_id);
              }
            });
            if (!hasAny) return;
            setMediaMap((prev) => {
              const next = { ...prev, ...merged };
              mediaMapCacheRef.current.delete(targetCid);
              mediaMapCacheRef.current.set(targetCid, next);
              if (mediaMapCacheRef.current.size > 6) {
                const oldest = mediaMapCacheRef.current.keys().next().value;
                if (oldest !== undefined) mediaMapCacheRef.current.delete(oldest);
              }
              return next;
            });
          });
        });
    }, 150);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
      ac.abort();
    };
  }, [chat, apiClient, feedRows, visibleRowRangeKey, virtualizer, settings.network.preload_media_on_scroll]);

  // Highlight jump target (supports jumping to older pinned/replied messages outside current window!)
  const scrollToMessage = useCallback(
    (messageId: number, flash = false) => {
      const triggerFlash = () => {
        if (!flash) return;
        setFlashReplyMsgId(messageId);
        if (flashReplyTimerRef.current !== null) window.clearTimeout(flashReplyTimerRef.current);
        flashReplyTimerRef.current = window.setTimeout(() => {
          setFlashReplyMsgId(null);
        }, 1600);
      };

      const rowIdx = msgIdToIndex.get(messageId);
      logScrollDiag('chat.scrollToMessage', {
        cid: chat?.chat_id ?? null,
        messageId,
        rowIdx: rowIdx ?? null,
        flash,
        stack: compactStack(2, 5),
      }, true);
      if (rowIdx !== undefined) {
        pendingJumpRef.current = null;
        virtualizer.scrollToIndex(rowIdx, { align: 'center', behavior: 'auto' });
        triggerFlash();
        if (jumpRafRef.current !== null) window.cancelAnimationFrame(jumpRafRef.current);
        jumpRafRef.current = window.requestAnimationFrame(() => {
          jumpRafRef.current = null;
          const el = document.getElementById(`msg-bubble-${messageId}`);
          if (el) {
            el.scrollIntoView({ behavior: 'smooth', block: 'center' });
          }
        });
        return;
      }

      if (chat && onJumpToMessage) {
        pendingJumpRef.current = { chatId: chat.chat_id, messageId, flash };
        void onJumpToMessage(chat.chat_id, messageId).then((loaded) => {
          if (!loaded && pendingJumpRef.current?.messageId === messageId) {
            pendingJumpRef.current = null;
            showToast('Сообщение не найдено в истории чата', 'info');
          }
        });
      }
    },
    [msgIdToIndex, virtualizer, chat, onJumpToMessage, showToast]
  );

  // Fulfill pending jump once the fetched around_id message window mounts
  useEffect(() => {
    const pending = pendingJumpRef.current;
    if (!pending || !chat || pending.chatId !== chat.chat_id) return;
    const rowIdx = msgIdToIndex.get(pending.messageId);
    if (rowIdx === undefined) return;
    pendingJumpRef.current = null;
    virtualizer.scrollToIndex(rowIdx, { align: 'center', behavior: 'auto' });
    if (pending.flash) {
      setFlashReplyMsgId(pending.messageId);
      if (flashReplyTimerRef.current !== null) window.clearTimeout(flashReplyTimerRef.current);
      flashReplyTimerRef.current = window.setTimeout(() => {
        setFlashReplyMsgId(null);
      }, 1600);
    }
    if (jumpRafRef.current !== null) window.cancelAnimationFrame(jumpRafRef.current);
    jumpRafRef.current = window.requestAnimationFrame(() => {
      jumpRafRef.current = null;
      const el = document.getElementById(`msg-bubble-${pending.messageId}`);
      if (el) {
        el.scrollIntoView({ behavior: 'smooth', block: 'center' });
      }
    });
  }, [chat?.chat_id, msgIdToIndex, virtualizer]);

  const handleReplyJump = useCallback(
    (targetId: number) => {
      scrollToMessage(targetId, true);
    },
    [scrollToMessage]
  );

  useEffect(() => {
    if (highlightMessageId) {
      const timer = window.setTimeout(() => scrollToMessage(highlightMessageId, true), 120);
      return () => window.clearTimeout(timer);
    }
  }, [highlightMessageId, messages.length, scrollToMessage]);

  const stageFiles = useCallback(
    (incoming: File[]) => {
      if (incoming.length === 0) return;
      setPendingFiles((prev) => {
        const next = [...prev, ...incoming];
        if (prev.length === 0) {
          const hasImg = incoming.some((f) => f.type.startsWith('image/') && !f.type.includes('gif'));
          setPendingCompress(hasImg && !settings.network.send_photos_uncompressed);
          setPendingCaption('');
        }
        return next;
      });
    },
    [settings.network.send_photos_uncompressed]
  );

  // Global Ctrl+V clipboard handler
  useEffect(() => {
    if (!chat) return;
    const onWindowPaste = (e: ClipboardEvent) => {
      const cd = e.clipboardData;
      if (!cd) return;
      const extracted: File[] = [];
      if (cd.files && cd.files.length > 0) {
        for (const f of Array.from(cd.files)) {
          extracted.push(f);
        }
      } else if (cd.items) {
        for (const item of Array.from(cd.items)) {
          if (item.kind === 'file') {
            const f = item.getAsFile();
            if (f) extracted.push(f);
          }
        }
      }
      if (extracted.length > 0) {
        e.preventDefault();
        stageFiles(extracted);
      }
    };
    window.addEventListener('paste', onWindowPaste);
    return () => window.removeEventListener('paste', onWindowPaste);
  }, [chat?.chat_id, stageFiles]);

  const msgById = useMemo(() => {
    const map = new Map<number, MessageRecord>();
    effectiveMessages.forEach((m) => map.set(m.message_id, m));
    return map;
  }, [effectiveMessages]);

  const searchMatches = useMemo(() => {
    const q = chatSearchQuery.trim().toLowerCase();
    if (!q) return [];
    return messages
      .filter((m) => m.text.toLowerCase().includes(q) || (m.sender_name || '').toLowerCase().includes(q))
      .map((m) => m.message_id);
  }, [messages, chatSearchQuery]);

  useEffect(() => {
    if (searchMatches.length > 0) {
      const idx = Math.min(activeMatchIdx, searchMatches.length - 1);
      scrollToMessage(searchMatches[idx]);
    }
  }, [searchMatches, activeMatchIdx, scrollToMessage]);

  const triggerLoadOlder = useCallback(async () => {
    const el = messagesScrollRef.current;
    if (
      !el ||
      !onLoadOlder ||
      !hasMoreOlder ||
      loadingOlder ||
      loadingOlderLocalRef.current ||
      messages.length === 0
    ) {
      return;
    }
    loadingOlderLocalRef.current = true;
    prevScrollHeightRef.current = el.scrollHeight;
    prevOldestIdRef.current = messages[0].message_id;
    logScrollDiag('chat.triggerLoadOlder', {
      cid: chat?.chat_id ?? null,
      oldestId: messages[0].message_id,
      st: Math.round(el.scrollTop),
      sh: Math.round(el.scrollHeight),
      stick: stickToBottomRef.current,
      userUp: userScrolledUpRef.current,
    }, true);
    try {
      await onLoadOlder();
    } finally {
      loadingOlderLocalRef.current = false;
      if (loadOlderRafRef.current !== null) window.cancelAnimationFrame(loadOlderRafRef.current);
      loadOlderRafRef.current = window.requestAnimationFrame(() => {
        loadOlderRafRef.current = null;
        prevScrollHeightRef.current = null;
        prevOldestIdRef.current = null;
      });
    }
  }, [onLoadOlder, hasMoreOlder, loadingOlder, messages]);

  const triggerLoadNewer = useCallback(async () => {
    if (
      !onLoadNewer ||
      !hasMoreNewer ||
      loadingNewer ||
      loadingNewerLocalRef.current ||
      messages.length === 0
    ) {
      return;
    }
    loadingNewerLocalRef.current = true;
    try {
      await onLoadNewer();
    } finally {
      loadingNewerLocalRef.current = false;
    }
  }, [onLoadNewer, hasMoreNewer, loadingNewer, messages.length]);

  const jumpToBottomImmediate = useCallback(async () => {
    const cid = chat?.chat_id ?? null;
    const el = messagesScrollRef.current;
    if (!cid || !el) return;

    userJumpedBottomChatRef.current = cid;
    stickToBottomRef.current = true;
    userScrolledUpRef.current = false;
    loadingOlderLocalRef.current = false;
    prevScrollHeightRef.current = null;
    prevOldestIdRef.current = null;
    cancelSettleGuardRef.current?.();

    if (hasMoreNewer && onJumpToLatestTail) {
      scrolledChatIdRef.current = null;
      await onJumpToLatestTail();
    }

    const scrollNode = messagesScrollRef.current;
    if (scrollNode) {
      if (feedRows.length > 0) {
        virtualizer.scrollToIndex(feedRows.length - 1, { align: 'end', behavior: 'auto' });
      }
      scrollNode.scrollTop = scrollNode.scrollHeight;
      startScrollSettleGuard('bottom', null, 450);
    }
    setShowScrollBottomSafe(false);

    const bottomState: ChatScrollState = {
      chat_id: cid,
      anchor_message_id: null,
      anchor_offset_px: 0,
      at_bottom: true,
      updated_at: Math.floor(Date.now() / 1000),
    };
    latestScrollSnapshotRef.current = bottomState;
    onSaveScrollState?.(bottomState, true);
  }, [
    chat?.chat_id,
    feedRows.length,
    virtualizer,
    hasMoreNewer,
    onJumpToLatestTail,
    onSaveScrollState,
    startScrollSettleGuard,
    setShowScrollBottomSafe,
  ]);

  const reportVisibleMaxId = useCallback(() => {
    const cid = chat?.chat_id ?? null;
    const el = messagesScrollRef.current;
    if (!cid || !el || !onVisibleMaxMessageId || feedRowsRef.current.length === 0) return;
    const vItems = virtualizer.getVirtualItems();
    const viewTop = el.scrollTop;
    const viewBottom = viewTop + el.clientHeight;
    let maxId = 0;
    for (const vRow of vItems) {
      if (vRow.end > viewTop + 4 && vRow.start < viewBottom - 4) {
        const row = feedRowsRef.current[vRow.index];
        if (row && row.type === 'entry') {
          for (const it of row.entry.items) {
            if (it.message_id > maxId) maxId = it.message_id;
          }
        }
      }
    }
    if (maxId === 0 && el.scrollHeight - viewBottom <= 40) {
      const lastRow = feedRowsRef.current[feedRowsRef.current.length - 1];
      if (lastRow && lastRow.type === 'entry') {
        maxId = lastRow.entry.captionMsg.message_id;
      }
    }
    if (maxId > 0) {
      onVisibleMaxMessageId(cid, maxId);
    }
  }, [chat?.chat_id, onVisibleMaxMessageId, virtualizer]);

  useEffect(() => {
    reportVisibleMaxId();
  }, [reportVisibleMaxId, visibleRowRangeKey, messages.length]);

  const handleScroll = useCallback(() => {
    markScrollActivity();
    if (scrollRafRef.current === null) {
      scrollRafRef.current = window.requestAnimationFrame(() => {
        scrollRafRef.current = null;
        const el = messagesScrollRef.current;
        if (!el) return;
        const currentTop = el.scrollTop;
        const deltaTop = currentTop - prevScrollTopRef.current;
        prevScrollTopRef.current = currentTop;
        const distFromBottom = el.scrollHeight - currentTop - el.clientHeight;
        if (isScrollDiagEnabled()) {
          const vItems = virtualizer.getVirtualItems();
          const vRange = vItems.length > 0 ? `${vItems[0].index}..${vItems[vItems.length - 1].index}` : 'empty';
          logScrollDiag('chat.onScroll', {
            cid: chat?.chat_id ?? null,
            st: Math.round(currentTop),
            dt: Math.round(deltaTop),
            sh: Math.round(el.scrollHeight),
            ch: Math.round(el.clientHeight),
            dist: Math.round(distFromBottom),
            stick: stickToBottomRef.current,
            userUp: userScrolledUpRef.current,
            vRange,
          });
        }

        if (
          !hasMoreNewer &&
          userScrolledUpRef.current &&
          distFromBottom <= 16 &&
          deltaTop >= 0 &&
          performance.now() - lastUserUpIntentAtRef.current > 450
        ) {
          stickToBottomRef.current = true;
          userScrolledUpRef.current = false;
        }

        setShowScrollBottomSafe(
          (userScrolledUpRef.current && distFromBottom > 220) || hasMoreNewer
        );
        if (
          scrolledChatIdRef.current === (chat?.chat_id ?? null) &&
          userScrolledUpRef.current &&
          !stickToBottomRef.current &&
          currentTop < 260 &&
          hasMoreOlder &&
          !loadingOlder &&
          !loadingOlderLocalRef.current
        ) {
          void triggerLoadOlder();
        }
        if (distFromBottom < 260 && hasMoreNewer && !loadingNewer && !loadingNewerLocalRef.current) {
          void triggerLoadNewer();
        }
      });
    }

    // Debounced 250ms scroll position persistence + read receipt check after scroll settles
    if (scrollSnapTimerRef.current !== null) {
      globalThis.clearTimeout(scrollSnapTimerRef.current);
    }
    scrollSnapTimerRef.current = globalThis.setTimeout(() => {
      scrollSnapTimerRef.current = null;
      reportVisibleMaxId();
      const snap = computeScrollSnapshot();
      if (snap) {
        latestScrollSnapshotRef.current = snap;
        onSaveScrollState?.(snap, false);
      }
    }, 250) as unknown as number;
  }, [
    chat?.chat_id,
    hasMoreOlder,
    loadingOlder,
    hasMoreNewer,
    loadingNewer,
    triggerLoadOlder,
    triggerLoadNewer,
    computeScrollSnapshot,
    onSaveScrollState,
    setShowScrollBottomSafe,
    reportVisibleMaxId,
    virtualizer,
  ]);

  useEffect(() => {
    const el = messagesScrollRef.current;
    if (!el) return;
    const onWheelPassive = (e: WheelEvent) => {
      markScrollActivity();
      if (e.deltaY < 0) {
        userScrolledUpRef.current = true;
        stickToBottomRef.current = false;
        lastUserUpIntentAtRef.current = performance.now();
        cancelSettleGuardRef.current?.();
      }
    };
    const onTouchMovePassive = () => {
      markScrollActivity();
      userScrolledUpRef.current = true;
      stickToBottomRef.current = false;
      lastUserUpIntentAtRef.current = performance.now();
    };
    el.addEventListener('scroll', handleScroll, { passive: true });
    el.addEventListener('wheel', onWheelPassive, { passive: true });
    el.addEventListener('touchmove', onTouchMovePassive, { passive: true });
    return () => {
      el.removeEventListener('scroll', handleScroll);
      el.removeEventListener('wheel', onWheelPassive);
      el.removeEventListener('touchmove', onTouchMovePassive);
    };
  }, [handleScroll, chat?.chat_id]);

  const closeAttachmentModal = () => {
    setPendingFiles([]);
    setPendingCaption('');
  };

  const sendPendingAttachments = async () => {
    if (!chat || !apiClient || pendingFiles.length === 0 || isSendingFiles) return;
    const filesToSend = [...pendingFiles];
    const cap = pendingCaption.trim() || undefined;
    const compressFlag = pendingCompress;
    const replyId = replyToMsg?.message_id ?? null;
    const targetChatId = chat.chat_id;

    // Close preview modal immediately so live progress is visible right in the chat!
    closeAttachmentModal();
    setReplyToMsg(null);
    setIsSendingFiles(true);

    try {
      for (let i = 0; i < filesToSend.length; i++) {
        const file = filesToSend[i];
        const isImg =
          file.type.startsWith('image/') && !file.type.includes('gif') && !file.type.includes('webp');
        const uploadId = `up_${Date.now()}_${i}_${Math.random().toString(36).slice(2, 7)}`;
        upsertUploadProgress({
          upload_id: uploadId,
          chat_id: targetChatId,
          filename: file.name,
          phase: 'uploading_daemon',
          sent_bytes: 0,
          total_bytes: file.size || 1,
          speed_bps: 0,
        });
        try {
          await apiClient.uploadMediaFile(targetChatId, file, {
            caption: i === 0 ? cap : undefined,
            replyToId: i === 0 ? replyId : null,
            compress: isImg && compressFlag,
            uploadId,
            onProgress: (loadedBytes, totalBytes, speedBps) => {
              upsertUploadProgress({
                upload_id: uploadId,
                chat_id: targetChatId,
                filename: file.name,
                phase: 'uploading_daemon',
                sent_bytes: loadedBytes,
                total_bytes: Math.max(1, totalBytes),
                speed_bps: speedBps,
              });
            },
          });
        } finally {
          removeUploadProgress(uploadId);
        }
      }
      onRefresh?.();
      void jumpToBottomImmediate();
      showToast(filesToSend.length > 1 ? `Отправлено файлов: ${filesToSend.length}` : 'Файл отправлен', 'success');
    } catch {
      showToast('Ошибка загрузки файла', 'danger');
    } finally {
      setIsSendingFiles(false);
    }
  };

  const handleToggleReaction = async (
    msg: MessageRecord,
    target: { emoji?: string | null; custom_emoji_id?: number | string | null },
    currentlyChosen: boolean,
    anchorEl?: HTMLElement | null
  ) => {
    if (!chat || !apiClient) return;
    const keySlug = target.custom_emoji_id
      ? `ce_${target.custom_emoji_id}`
      : `em_${target.emoji || ''}`;
    const maxReactions = isSelfPremium ? 3 : 1;
    const prevReactions = msg.reactions || [];
    const optimistic = computeOptimisticReactions(
      prevReactions,
      target.emoji,
      target.custom_emoji_id,
      currentlyChosen,
      maxReactions
    );
    onMessageUpdated?.({ ...msg, reactions: optimistic });

    if (!currentlyChosen) {
      setBurstTargetMsgId(msg.message_id);
      setBurstTargetSlug(keySlug);
      const avail = target.emoji ? availableReactionMap.get(target.emoji) : undefined;
      const rawAround = avail?.around_url || avail?.effect_url || avail?.activate_url;
      const spawnAtPill = () => {
        const vp = viewportRef.current;
        if (!vp) return;
        const vpRect = vp.getBoundingClientRect();
        const pillEl =
          (vp.querySelector(
            `[data-reaction-pill="${msg.message_id}_${keySlug}"]`
          ) as HTMLElement | null) ||
          anchorEl ||
          (document.getElementById(`msg-bubble-${msg.message_id}`) as HTMLElement | null);
        if (!pillEl) return;
        const r = pillEl.getBoundingClientRect();
        const cx = r.left - vpRect.left + r.width / 2;
        const cy = r.top - vpRect.top + r.height / 2;
        if (rawAround) {
          const effId = `${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
          const initialScrollTop = messagesScrollRef.current?.scrollTop ?? 0;
          const docUrl = apiClient.resolveResourceUrl(rawAround);
          setActiveEffects((prev) => [...prev.slice(-4), { id: effId, docUrl, x: cx, y: cy, initialScrollTop }]);
        } else {
          setPortalBurst({
            id: Date.now(),
            x: cx,
            y: cy,
            emoji: target.emoji || '✨',
          });
        }
      };
      if (reactionBurstRafRef.current !== null) window.cancelAnimationFrame(reactionBurstRafRef.current);
      reactionBurstRafRef.current = requestAnimationFrame(() => {
        reactionBurstRafRef.current = null;
        spawnAtPill();
      });
      if (burstTimerRef.current !== null) window.clearTimeout(burstTimerRef.current);
      burstTimerRef.current = window.setTimeout(() => {
        setBurstTargetMsgId(null);
        setBurstTargetSlug(null);
        setPortalBurst(null);
      }, 1100);
    }

    try {
      const authoritative = await apiClient.sendReaction(chat.chat_id, msg.message_id, {
        emoji: target.emoji ?? null,
        custom_emoji_id: target.custom_emoji_id ?? null,
        remove: currentlyChosen,
      });
      onMessageUpdated?.({ ...msg, reactions: authoritative });
    } catch {
      onMessageUpdated?.({ ...msg, reactions: prevReactions });
      showToast('Не удалось поставить реакцию', 'danger');
    }
  };

  const handlePinToggle = async (msg: MessageRecord, unpin: boolean) => {
    if (!chat || !apiClient) return;
    try {
      await apiClient.pinMessage(chat.chat_id, msg.message_id, { silent: true, unpin });
      setPeerInfo((prev) =>
        prev
          ? {
              ...prev,
              pinned_message_id: unpin ? null : msg.message_id,
              pinned_message_preview: unpin
                ? null
                : msg.text?.trim() || (msg.has_media ? 'Медиавложение' : null),
            }
          : prev
      );
      showToast(unpin ? 'Сообщение откреплено' : 'Сообщение закреплено', 'success');
    } catch {
      showToast('Не удалось изменить закрепление', 'danger');
    }
  };

  const handleForwardToChat = async (toChatId: number) => {
    if (!chat || !apiClient || !forwardMsg) return;
    const idsToForward =
      selectionMode && selectedIds.length > 0 ? [...selectedIds] : [forwardMsg.message_id];
    setForwardMsg(null);
    try {
      await apiClient.forwardMessages(chat.chat_id, toChatId, idsToForward);
      if (selectionMode) {
        setSelectionMode(false);
        setSelectedIds([]);
      }
      showToast(
        idsToForward.length > 1
          ? `Переслано сообщений: ${idsToForward.length}`
          : 'Сообщение переслано',
        'success'
      );
    } catch {
      showToast('Не удалось переслать сообщение', 'danger');
    }
  };

  const openDeleteConfirm = useCallback((ids: number[], fromLightbox = false) => {
    if (ids.length === 0) return;
    setDeleteRevokeForAll(true);
    setDeleteConfirm({ messageIds: ids, fromLightbox });
  }, []);

  const executeConfirmedDelete = async () => {
    if (!chat || !apiClient || !deleteConfirm || deleteConfirm.messageIds.length === 0 || isDeletingBatch) return;
    const targetCid = chat.chat_id;
    const { messageIds, fromLightbox } = deleteConfirm;
    const isChannelOrSuper = chat.chat_type === 'channel' || chat.chat_type === 'supergroup';
    const revokeForAll = isChannelOrSuper ? true : deleteRevokeForAll;
    setIsDeletingBatch(true);
    try {
      await apiClient.batchDeleteMessages(targetCid, {
        message_ids: messageIds,
        revoke_for_all: revokeForAll,
      });
      setDeleteConfirm(null);
      if (fromLightbox) setLightboxState(null);
      if (activeChatIdRef.current === targetCid) {
        setSelectionMode(false);
        setSelectedIds([]);
        onRefresh?.();
      }
      showToast(
        revokeForAll
          ? messageIds.length > 1
            ? 'Сообщения удалены у всех'
            : 'Сообщение удалено у всех'
          : messageIds.length > 1
            ? 'Сообщения удалены у вас'
            : 'Сообщение удалено у вас',
        'info'
      );
    } catch {
      showToast('Не удалось удалить сообщения', 'danger');
    } finally {
      setIsDeletingBatch(false);
    }
  };

  const openEditHistory = async (msg: MessageRecord) => {
    if (!apiClient) return;
    try {
      const edits = await apiClient.getEditHistory(msg.chat_id, msg.message_id);
      setEditHistoryModal({ msg, edits });
    } catch {
      showToast('История изменений недоступна', 'info');
    }
  };

  const handleTranslateMessage = useCallback(
    async (m: MessageRecord) => {
      if (!apiClient || !chat || !m.text?.trim()) return;
      const toLang = settings.advanced.ui_language || 'ru';
      setTranslatingMsgId(m.message_id);
      try {
        const res = await apiClient.translateMessage({
          chat_id: chat.chat_id,
          message_id: m.message_id,
          text: m.text,
          to_lang: toLang,
        });
        setTranslatedTexts((prev) => ({
          ...prev,
          [m.message_id]: { text: res.translated_text, lang: toLang },
        }));
      } catch (err) {
        showToast(
          err instanceof Error ? err.message : 'Не удалось перевести сообщение',
          'danger'
        );
      } finally {
        setTranslatingMsgId((prev) => (prev === m.message_id ? null : prev));
      }
    },
    [apiClient, chat, settings.advanced.ui_language, showToast]
  );

  const shouldOfferWholeChatTranslate = useMemo(() => {
    if (!settings.advanced.translate_entire_chats) return false;
    const textMsgs = messages.filter((m) => m.text && m.text.trim().length > 2).slice(-12);
    if (textMsgs.length === 0) return false;
    const sample = textMsgs.map((m) => m.text).join(' ');
    const hasCyrillic = /[а-яА-ЯёЁ]/.test(sample);
    const hasLatin = /[a-zA-Z]/.test(sample);
    const detectedLang = hasCyrillic ? 'ru' : hasLatin ? 'en' : 'other';
    const targetLang = settings.advanced.ui_language || 'ru';
    const skipped = settings.advanced.do_not_translate_langs || [];
    if (detectedLang === targetLang && skipped.includes(detectedLang)) return false;
    if (skipped.includes(detectedLang)) return false;
    return true;
  }, [
    messages,
    settings.advanced.translate_entire_chats,
    settings.advanced.do_not_translate_langs,
    settings.advanced.ui_language,
  ]);

  const handleTranslateEntireChat = useCallback(async () => {
    if (!apiClient || !chat || chatTranslatingAll) return;
    if (chatTranslateActive) {
      setChatTranslateActive(false);
      setTranslatedTexts({});
      return;
    }
    const toLang = settings.advanced.ui_language || 'ru';
    const targets = messages
      .filter((m) => m.text && m.text.trim().length > 0 && !translatedTexts[m.message_id])
      .slice(-25);
    if (targets.length === 0) {
      setChatTranslateActive(true);
      return;
    }
    setChatTranslatingAll(true);
    const reqChatId = chat.chat_id;
    try {
      const updates: Record<number, { text: string; lang: string }> = {};
      for (let i = 0; i < targets.length; i += 4) {
        if (activeChatIdRef.current !== reqChatId) return;
        const chunk = targets.slice(i, i + 4);
        const results = await Promise.allSettled(
          chunk.map((m) =>
            apiClient
              .translateMessage({
                chat_id: reqChatId,
                message_id: m.message_id,
                text: m.text,
                to_lang: toLang,
              })
              .then((r) => ({ id: m.message_id, text: r.translated_text }))
          )
        );
        if (activeChatIdRef.current !== reqChatId) return;
        for (const res of results) {
          if (res.status === 'fulfilled') {
            updates[res.value.id] = { text: res.value.text, lang: toLang };
          }
        }
      }
      if (activeChatIdRef.current !== reqChatId) return;
      setTranslatedTexts((prev) => ({ ...prev, ...updates }));
      setChatTranslateActive(true);
    } catch {
      if (activeChatIdRef.current === reqChatId) {
        showToast('Не удалось перевести сообщения чата', 'danger');
      }
    } finally {
      setChatTranslatingAll(false);
    }
  }, [
    apiClient,
    chat,
    chatTranslateActive,
    chatTranslatingAll,
    messages,
    settings.advanced.ui_language,
    showToast,
    translatedTexts,
  ]);

  const selectedIdSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const handleToggleSelect = useCallback((msgId: number) => {
    setSelectedIds((prev) =>
      prev.includes(msgId) ? prev.filter((id) => id !== msgId) : [...prev, msgId]
    );
  }, []);

  const handleMessageContextMenu = useCallback((x: number, y: number, m: MessageRecord) => {
    setContextMenu({ x, y, msg: m });
  }, []);

  const handleRetryMedia = useCallback((msgId: number) => {
    setFailedImages((p) => ({ ...p, [msgId]: false }));
    setMediaRetryMap((p) => ({ ...p, [msgId]: (p[msgId] || 0) + 1 }));
  }, []);

  const latestToggleReactionRef = useRef(handleToggleReaction);
  latestToggleReactionRef.current = handleToggleReaction;

  const handleToggleReactionCb = useCallback(
    (
      m: MessageRecord,
      target: { emoji?: string | null; custom_emoji_id?: number | string | null },
      currentlyChosen: boolean,
      anchorEl?: HTMLElement | null
    ) => {
      void latestToggleReactionRef.current(m, target, currentlyChosen, anchorEl);
    },
    []
  );

  const handleOpenEditHistoryCb = useCallback(
    (m: MessageRecord) => {
      void openEditHistory(m);
    },
    [apiClient]
  );

  const handleEffectComplete = useCallback((effId: string) => {
    setActiveEffects((prev) => prev.filter((item) => item.id !== effId));
  }, []);

  const handleToggleChannelMute = async () => {
    if (!chat || !apiClient || isTogglingMute) return;
    const nextMuted = !Boolean(chat.is_muted);
    setIsTogglingMute(true);
    try {
      const res = await apiClient.muteChat(chat.chat_id, nextMuted);
      onChatUpdated?.({ ...chat, is_muted: res.is_muted });
      localStorage.setItem(`mirage_muted_${chat.chat_id}`, res.is_muted ? '1' : '0');
      showToast(res.is_muted ? 'Уведомления отключены' : 'Уведомления включены', 'info');
    } catch {
      showToast('Не удалось изменить настройки уведомлений', 'danger');
    } finally {
      setIsTogglingMute(false);
    }
  };

  const voiceQueue = useMemo<MusicTrack[]>(() => {
    if (!chat || !apiClient) return [];
    const list: MusicTrack[] = [];
    for (const m of messages) {
      if (m.is_deleted || !m.has_media || (m.media_kind !== 'voice' && m.media_kind !== 'round_video')) {
        continue;
      }
      const records = mediaMap[m.message_id];
      const rawUrl =
        records && records.length > 0
          ? apiClient.getMediaUrl(records[0].id)
          : apiClient.getMessageMediaUrl(m.chat_id, m.message_id);
      if (!rawUrl) continue;
      const isRound = m.media_kind === 'round_video';
      list.push({
        id: `${isRound ? 'round' : 'voice'}_${m.chat_id}_${m.message_id}`,
        title: m.is_outgoing ? 'Вы' : m.sender_name || chat.title,
        artist: isRound ? `${chat.title} · Видеосообщение` : chat.title,
        subtitle: formatVoiceSubtitle(m.sent_at),
        sent_at: m.sent_at,
        duration_secs: m.media_duration_secs || 0,
        url: apiClient.resolveStreamUrl(rawUrl),
        chat_id: m.chat_id,
        message_id: m.message_id,
        is_profile_track: false,
        kind: isRound ? 'round_video' : 'voice',
      });
    }
    return list;
  }, [chat, apiClient, messages, mediaMap]);

  const handlePlayVoiceMsg = useCallback(
    (msg: MessageRecord) => {
      if (!msg.is_outgoing) {
        onMarkMediaRead?.(msg.chat_id, msg.message_id);
      }
      if (!chat || !apiClient || !onPlayTrack) return;
      const isRound = msg.media_kind === 'round_video';
      const trackId = `${isRound ? 'round' : 'voice'}_${msg.chat_id}_${msg.message_id}`;
      const existing = voiceQueue.find((t) => t.id === trackId);
      if (existing) {
        onPlayTrack(existing, voiceQueue);
        return;
      }
      const records = mediaMap[msg.message_id];
      const rawUrl =
        records && records.length > 0
          ? apiClient.getMediaUrl(records[0].id)
          : apiClient.getMessageMediaUrl(msg.chat_id, msg.message_id);
      if (!rawUrl) return;
      onPlayTrack(
        {
          id: trackId,
          title: msg.is_outgoing ? 'Вы' : msg.sender_name || chat.title,
          artist: isRound ? `${chat.title} · Видеосообщение` : chat.title,
          subtitle: formatVoiceSubtitle(msg.sent_at),
          sent_at: msg.sent_at,
          duration_secs: msg.media_duration_secs || 0,
          url: apiClient.resolveStreamUrl(rawUrl),
          chat_id: msg.chat_id,
          message_id: msg.message_id,
          is_profile_track: false,
          kind: isRound ? 'round_video' : 'voice',
        },
        voiceQueue
      );
    },
    [chat, apiClient, mediaMap, onPlayTrack, voiceQueue, onMarkMediaRead]
  );

  // Adaptive Telegram Desktop message alignment: wide feed (>=780px) aligns all messages left; narrow aligns outgoing right
  const activeChatIdForObserver = chat?.chat_id ?? null;
  useEffect(() => {
    const el = mainRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const syncWide = (w: number) => {
      el.classList.toggle('is-wide-feed', w >= 780);
    };
    syncWide(el.clientWidth);
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        syncWide(entry.contentRect.width);
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [activeChatIdForObserver, dockedPickerOpen]);

  // Right-docked sticker/emoji panel drag resizer (260px - 440px) + auto-undock on narrow windows
  useEffect(() => {
    if (!dockedPickerOpen) return;
    const onMouseMove = (e: MouseEvent) => {
      if (!rightResizingRef.current) return;
      const next = Math.round(Math.max(260, Math.min(440, window.innerWidth - e.clientX)));
      rightPickerWidthRef.current = next;
      rightPickerRef.current?.style.setProperty('--right-picker-width', `${next}px`);
    };
    const onMouseUp = () => {
      if (!rightResizingRef.current) return;
      rightResizingRef.current = false;
      document.body.style.cursor = '';
      const committed = rightPickerWidthRef.current;
      setRightPickerWidth(committed);
      try {
        localStorage.setItem('mirage_right_picker_width_v1', String(committed));
      } catch {
        // ignore
      }
    };
    const onWinResize = () => {
      if (window.innerWidth < 1100) {
        setDockedPickerOpen(false);
      }
    };
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
    window.addEventListener('resize', onWinResize);
    return () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
      window.removeEventListener('resize', onWinResize);
    };
  }, [dockedPickerOpen]);

  if (!chat) {
    return (
      <main className="ios-main-pane">
        <div className={`ios-chat-wallpaper wp-${wallpaperPreset || 'obsidian'}`} />
        <div className="ios-empty-pane" style={{ position: 'relative', zIndex: 2 }}>
          <span className="td-service-pill" style={{ padding: '6px 16px', fontSize: 13 }}>
            {t('select_chat_hint')}
          </span>
        </div>
      </main>
    );
  }

  const ct = String(chat.chat_type || '').toLowerCase();
  const isGroupChat = ct === 'group' || ct === 'supergroup';
  const isBroadcastChannel = ct === 'channel';
  const isPrivateUser = ct === 'private' && !isSavedMessages && !chat.is_bot;
  const isReadOnlyChannel = isBroadcastChannel && chat.can_send_messages === false;
  const effectiveIsMember = peerInfo?.is_member ?? chat.is_member ?? true;
  const isNotMemberChannel = (isBroadcastChannel || ct === 'supergroup') && effectiveIsMember === false;
  const effectiveParticipants = peerInfo?.participants_count ?? chat.participants_count ?? null;
  const highlightedMatchId =
    searchMatches.length > 0 ? searchMatches[Math.min(activeMatchIdx, searchMatches.length - 1)] : null;

  const activeChatThemeId = perChatThemes[String(chat.chat_id)] || 'none';
  const activeChatTheme =
    activeChatThemeId !== 'none'
      ? CHAT_THEME_PRESETS.find((t) => t.id === activeChatThemeId) ?? null
      : null;
  const perChatWp = perChatWallpapers[String(chat.chat_id)] ?? null;
  const effectiveWpPreset =
    perChatWp?.preset || activeChatTheme?.wallpaperPreset || wallpaperPreset || 'obsidian';
  const effectiveCustomWpUrl =
    perChatWp ? perChatWp.customUrl : activeChatTheme ? null : customWallpaperUrl;

  const chatThemeCssVars: React.CSSProperties | undefined = activeChatTheme
    ? ({
        '--chat-theme-out-bg': activeChatTheme.outgoingBg,
        '--chat-theme-in-bg': activeChatTheme.incomingBg,
        '--tg-accent': activeChatTheme.accent,
      } as React.CSSProperties)
    : undefined;

  return (
    <div className="td-chat-split-shell">
    <main
      ref={mainRef}
      className={`ios-main-pane ${activeChatTheme ? 'has-per-chat-theme' : ''}`}
      style={chatThemeCssVars}
      onDragEnter={(e) => {
        e.preventDefault();
        dragDepthRef.current += 1;
        setIsDraggingFile(true);
      }}
      onDragOver={(e) => {
        e.preventDefault();
      }}
      onDragLeave={() => {
        dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
        if (dragDepthRef.current === 0) setIsDraggingFile(false);
      }}
      onDrop={(e) => {
        e.preventDefault();
        dragDepthRef.current = 0;
        setIsDraggingFile(false);
        const dropped = e.dataTransfer.files ? Array.from(e.dataTransfer.files) : [];
        if (dropped.length > 0) stageFiles(dropped);
      }}
    >
      <div
        className={`ios-chat-wallpaper wp-${effectiveWpPreset}`}
        style={
          effectiveWpPreset === 'custom' && effectiveCustomWpUrl
            ? {
                backgroundImage: `url("${(
                  apiClient ? apiClient.resolveStreamUrl(effectiveCustomWpUrl) : effectiveCustomWpUrl
                ).replace(/["\\()\r\n]/g, '')}")`,
              }
            : undefined
        }
      />

      {/* Hidden native file input triggered by Paperclip */}
      <input
        ref={fileInputRef}
        type="file"
        multiple
        style={{ display: 'none' }}
        onChange={(e) => {
          const picked = e.target.files ? Array.from(e.target.files) : [];
          if (picked.length > 0) stageFiles(picked);
          e.target.value = '';
        }}
      />

      {/* tdesktop 54px TopBarWidget */}
      <header className="ios-chat-header">
        <ChatHeaderInfoBlock
          chat={chat}
          peerInfo={peerInfo}
          apiClient={apiClient}
          isSavedMessages={isSavedMessages}
          isPrivateUser={isPrivateUser}
          isBroadcastChannel={isBroadcastChannel}
          isGroupChat={isGroupChat}
          effectiveParticipants={effectiveParticipants}
          avatarRefreshKey={avatarRefreshKey}
          showChatId={settings.theme.show_chat_id}
          onOpenInspector={onOpenInspector}
        />

        <div className="ios-chat-top-actions" style={{ position: 'relative' }}>
          {selectionMode ? (
            <>
              <button
                type="button"
                className="ios-btn-ghost"
                style={{ height: 32, padding: '0 12px', fontSize: 12.5 }}
                disabled={selectedIds.length === 0}
                onClick={() => {
                  const idSet = new Set(selectedIds);
                  const text = messages
                    .filter((m) => idSet.has(m.message_id) && m.text.trim())
                    .map((m) => m.text.trim())
                    .join('\n\n');
                  if (text) {
                    void navigator.clipboard?.writeText(text).catch(() => {});
                    showToast(`Скопировано сообщений: ${selectedIds.length}`, 'success');
                  }
                }}
              >
                <span>Копировать</span>
              </button>
              <button
                type="button"
                className="ios-btn-primary"
                style={{ height: 32, padding: '0 12px', fontSize: 12.5 }}
                disabled={selectedIds.length === 0}
                onClick={() => {
                  const first = messages.find((m) => m.message_id === selectedIds[0]);
                  if (first) setForwardMsg(first);
                }}
              >
                <span>Переслать ({selectedIds.length})</span>
              </button>
              <button
                type="button"
                className="ios-btn-danger"
                style={{ height: 32, padding: '0 12px', fontSize: 12.5 }}
                disabled={selectedIds.length === 0 || isDeletingBatch}
                onClick={() => openDeleteConfirm(selectedIds)}
              >
                <IconTrash size={14} />
                <span>Удалить ({selectedIds.length})</span>
              </button>
              <button
                type="button"
                className="ios-btn-ghost"
                style={{ height: 32, padding: '0 12px', fontSize: 12.5 }}
                onClick={() => {
                  setSelectionMode(false);
                  setSelectedIds([]);
                }}
              >
                Отмена
              </button>
            </>
          ) : (
            <>
              {isPrivateUser && onStartCall && (
                <button
                  type="button"
                  className="ios-chat-header-btn"
                  onClick={() => onStartCall(chat.chat_id, chat.title, false)}
                  title="Голосовой звонок"
                  aria-label="Позвонить"
                >
                  <IconPhone size={18} />
                </button>
              )}
              <button
                type="button"
                className={`ios-chat-header-btn ${chatSearchOpen ? 'active' : ''}`}
                onClick={() => setChatSearchOpen((v) => !v)}
                title="Поиск в чате"
                aria-label="Поиск в чате"
              >
                <IconSearch size={18} />
              </button>
              <button
                type="button"
                className={`ios-chat-header-btn ${isInspectorOpen ? 'active' : ''}`}
                onClick={onOpenInspector}
                title="Боковая панель информации"
                aria-label="Информация о чате"
              >
                <IconPanelRight size={18} />
              </button>
              <button
                type="button"
                className={`ios-chat-header-btn ${headerMenuOpen ? 'active' : ''}`}
                onClick={(e) => {
                  e.stopPropagation();
                  setHeaderMenuOpen((v) => !v);
                }}
                title="Ещё"
                aria-label="Меню чата"
              >
                <IconMoreVertical size={18} />
              </button>

              {headerMenuOpen && (
                <div
                  className="lg-context-menu"
                  style={{ position: 'absolute', top: 'calc(100% + 6px)', right: 0, zIndex: 90, minWidth: 220 }}
                  onClick={(e) => e.stopPropagation()}
                >
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setHeaderMenuOpen(false);
                      onOpenInspector?.();
                    }}
                  >
                    <IconContacts size={14} />
                    <span>Показать профиль</span>
                  </button>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setHeaderMenuOpen(false);
                      if (messages.length > 0) {
                        userScrolledUpRef.current = true;
                        stickToBottomRef.current = false;
                        scrollToMessage(messages[0].message_id, true);
                      }
                    }}
                  >
                    <IconChevronUp size={14} />
                    <span>В начало</span>
                  </button>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setHeaderMenuOpen(false);
                      setThemeDrawerOpen(true);
                    }}
                  >
                    <IconPalette size={14} />
                    <span>Установить обои</span>
                  </button>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setHeaderMenuOpen(false);
                      setExportModalOpen(true);
                    }}
                  >
                    <IconDownload size={14} />
                    <span>Экспорт истории чата</span>
                  </button>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setHeaderMenuOpen(false);
                      setSelectionMode(true);
                      setSelectedIds([]);
                    }}
                  >
                    <IconCheckSquare size={14} />
                    <span>Выбрать сообщения</span>
                  </button>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setHeaderMenuOpen(false);
                      void handleToggleChannelMute();
                    }}
                  >
                    {chat.is_muted ? <IconBell size={14} /> : <IconBellOff size={14} />}
                    <span>{chat.is_muted ? 'Включить уведомления' : 'Выключить уведомления'}</span>
                  </button>
                  {isPrivateUser && onStartCall && (
                    <button
                      type="button"
                      className="ios-context-item"
                      onClick={() => {
                        setHeaderMenuOpen(false);
                        onStartCall(chat.chat_id, chat.title, true);
                      }}
                    >
                      <IconVideo size={14} />
                      <span>Видеозвонок</span>
                    </button>
                  )}
                  {isPrivateUser && onBlockPeer && (
                    <button
                      type="button"
                      className="ios-context-item danger"
                      onClick={() => {
                        setHeaderMenuOpen(false);
                        onBlockPeer(chat.chat_id, chat.title);
                      }}
                    >
                      <IconTrash size={14} />
                      <span>Заблокировать</span>
                    </button>
                  )}
                  {(isGroupChat || isBroadcastChannel) && onLeaveChat && (
                    <button
                      type="button"
                      className="ios-context-item danger"
                      onClick={() => {
                        setHeaderMenuOpen(false);
                        onLeaveChat(chat.chat_id, chat.title, isBroadcastChannel);
                      }}
                    >
                      <IconTrash size={14} />
                      <span>{isBroadcastChannel ? 'Покинуть канал' : 'Покинуть группу'}</span>
                    </button>
                  )}
                </div>
              )}
            </>
          )}
        </div>
      </header>

      {shouldOfferWholeChatTranslate && (
        <div className="ios-chat-translate-bar">
          <div className="ios-chat-translate-left">
            <IconTranslate size={15} />
            <button
              type="button"
              className="ios-chat-translate-btn"
              disabled={chatTranslatingAll}
              onClick={() => void handleTranslateEntireChat()}
            >
              {chatTranslatingAll
                ? t('stg_loading')
                : chatTranslateActive
                  ? t('translate_chat_show_orig')
                  : t('translate_chat_bar')}
            </button>
          </div>
          {chatTranslateActive && (
            <button
              type="button"
              className="ios-chat-translate-close"
              onClick={() => {
                setChatTranslateActive(false);
                setTranslatedTexts({});
              }}
              aria-label={t('close')}
            >
              <IconClose size={13} />
            </button>
          )}
        </div>
      )}

      {/* Full-width Inline Search Strip */}
      {chatSearchOpen && (
        <div className="ios-chat-search-bar">
          <IconSearch size={14} />
          <input
            ref={searchInputRef}
            type="text"
            autoFocus
            aria-label="Найти в переписке"
            placeholder="Найти в этом чате..."
            value={chatSearchQuery}
            onChange={(e) => {
              setChatSearchQuery(e.target.value);
              setActiveMatchIdx(0);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.nativeEvent.isComposing && e.keyCode !== 229) {
                e.preventDefault();
                if (searchMatches.length > 0) {
                  setActiveMatchIdx((i) => (i + 1) % searchMatches.length);
                }
              }
            }}
          />
          {searchMatches.length > 0 && (
            <span style={{ fontSize: 11.5, color: 'var(--text-secondary)', fontVariantNumeric: 'tabular-nums' }}>
              {activeMatchIdx + 1} из {searchMatches.length}
            </span>
          )}
          <button
            type="button"
            className="ios-composer-action"
            style={{ width: 26, height: 26 }}
            onClick={() =>
              setActiveMatchIdx((i) =>
                searchMatches.length ? (i - 1 + searchMatches.length) % searchMatches.length : 0
              )
            }
          >
            <IconChevronUp size={14} />
          </button>
          <button
            type="button"
            className="ios-composer-action"
            style={{ width: 26, height: 26 }}
            onClick={() =>
              setActiveMatchIdx((i) => (searchMatches.length ? (i + 1) % searchMatches.length : 0))
            }
          >
            <IconChevronDown size={14} />
          </button>
          <button
            type="button"
            className="ios-composer-action"
            style={{ width: 26, height: 26 }}
            onClick={() => {
              setChatSearchOpen(false);
              setChatSearchQuery('');
            }}
          >
            <IconClose size={14} />
          </button>
        </div>
      )}

      {/* Full-width Cyclic 46px Pinned Message Strip with Optional 32x32 Media Thumb */}
      {pinnedList.length > 0 && (() => {
        const safeIdx = pinnedIdx % pinnedList.length;
        const activePin = pinnedList[safeIdx];
        const barSegments = pinnedList.slice(0, 6);
        const activeSegIdx = Math.min(safeIdx, barSegments.length - 1);
        const pinnedFullMsg = msgById.get(activePin.message_id);
        const pinnedThumbUrl =
          apiClient &&
          (activePin.has_media || pinnedFullMsg?.has_media) &&
          ['photo', 'video', 'gif', 'round_video'].includes(
            String(activePin.media_kind || pinnedFullMsg?.media_kind || '')
          )
            ? apiClient.getMessageThumbUrl(chat.chat_id, activePin.message_id)
            : null;
        return (
          <div className="tg-pinned-bar-wrap">
            <div
              className="ios-pinned-bar"
              onClick={() => {
                scrollToMessage(activePin.message_id, true);
                if (pinnedList.length > 1) {
                  setPinnedIdx((prev) => (prev + 1) % pinnedList.length);
                }
              }}
              role="button"
              tabIndex={0}
            >
              <div className="tg-pinned-segments" aria-hidden="true">
                {barSegments.map((pinItem, idx) => (
                  <span
                    key={pinItem.message_id}
                    className={`tg-pinned-seg ${idx === activeSegIdx ? 'active' : ''}`}
                  />
                ))}
              </div>
              {pinnedThumbUrl && (
                <CachedImg
                  src={pinnedThumbUrl}
                  alt=""
                  negativeOn404
                  className="bubble-reply-thumb"
                />
              )}
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 11.5, fontWeight: 700, color: 'var(--tg-accent)', lineHeight: 1.25 }}>
                  Закреплённое сообщение{pinnedList.length > 1 ? ` #${pinnedList.length - safeIdx}` : ''}
                </div>
                <div
                  style={{
                    fontSize: 12,
                    color: 'var(--text-secondary)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    lineHeight: 1.25,
                  }}
                >
                  {renderTextWithAppleEmojis(
                    activePin.preview || `Сообщение #${activePin.message_id}`,
                    14,
                    `pin_${activePin.message_id}`
                  )}
                </div>
              </div>
              <button
                type="button"
                className="tg-pinned-list-btn"
                title="Все закреплённые сообщения"
                aria-label="Все закреплённые сообщения"
                onClick={(e) => {
                  e.stopPropagation();
                  setPinnedMenuOpen((v) => !v);
                }}
              >
                {pinnedList.length > 1 ? <IconPinnedList size={15} /> : <IconPin size={14} />}
              </button>
            </div>

            {pinnedMenuOpen && (
              <div className="tg-pinned-popover" onClick={(e) => e.stopPropagation()}>
                {pinnedList.map((pinItem, idx) => (
                  <button
                    key={pinItem.message_id}
                    type="button"
                    className={`tg-pinned-pop-item ${idx === safeIdx ? 'active' : ''}`}
                    onClick={() => {
                      setPinnedIdx(idx);
                      setPinnedMenuOpen(false);
                      scrollToMessage(pinItem.message_id, true);
                    }}
                  >
                    <span className="tg-pinned-pop-idx">#{pinnedList.length - idx}</span>
                    <span className="tg-pinned-pop-text">
                      {pinItem.preview || `Сообщение #${pinItem.message_id}`}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>
        );
      })()}

      {/* Scrollable Virtualized Messages Stream Viewport */}
      <div ref={viewportRef} className="ios-messages-viewport">
        <ReactionsOverlayPortal
          effects={activeEffects}
          scrollRef={messagesScrollRef}
          onEffectComplete={handleEffectComplete}
        />
        {portalBurst && (
          <div className="reactions-overlay-portal" aria-hidden="true">
            <div
              key={portalBurst.id}
              className="rx-portal-burst"
              style={{ left: portalBurst.x, top: portalBurst.y }}
            >
              <span className="rx-p-ring" />
              <span className="rx-p-float">
                <AppleEmoji emoji={portalBurst.emoji} size={28} />
              </span>
              <span className="rx-p-dot rx-p1" />
              <span className="rx-p-dot rx-p2" />
              <span className="rx-p-dot rx-p3" />
              <span className="rx-p-dot rx-p4" />
              <span className="rx-p-dot rx-p5" />
              <span className="rx-p-dot rx-p6" />
              <span className="rx-p-dot rx-p7" />
              <span className="rx-p-dot rx-p8" />
            </div>
          </div>
        )}
        <div
          ref={messagesScrollRef}
          className="ios-messages-scroll ios-scroll"
          style={{ zIndex: 1 }}
          onPointerDown={(e) => {
            if (
              e.target === e.currentTarget &&
              e.nativeEvent.offsetX >= e.currentTarget.clientWidth - 22
            ) {
              userScrolledUpRef.current = true;
              stickToBottomRef.current = false;
              lastUserUpIntentAtRef.current = performance.now();
              cancelSettleGuardRef.current?.();
            }
          }}
          onKeyDown={(e) => {
            if (e.key === 'PageUp' || e.key === 'ArrowUp' || e.key === 'Home') {
              userScrolledUpRef.current = true;
              stickToBottomRef.current = false;
              lastUserUpIntentAtRef.current = performance.now();
              cancelSettleGuardRef.current?.();
            }
          }}
        >
          <div className="ios-messages-inner">
            {hasMoreOlder && onLoadOlder && (
              <div className="ios-load-older-bar">
                {loadingOlder ? (
                  <div className="td-service-pill" style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                    <div className="ios-older-spinner" />
                    <span>{t('msg_loading_history')}</span>
                  </div>
                ) : (
                  <button
                    type="button"
                    className="ios-btn-ghost"
                    style={{ height: 28, fontSize: 11.5 }}
                    onClick={() => void triggerLoadOlder()}
                  >
                    {t('msg_load_older')}
                  </button>
                )}
              </div>
            )}

            {messages.length === 0 ? (
              <div className="ios-empty-pane">
                <span className="td-service-pill" style={{ padding: '6px 14px', fontSize: 12.5 }}>
                  {isReadOnlyChannel ? t('msg_loading_channel') : t('msg_empty')}
                </span>
              </div>
            ) : (
              <div
                ref={virtualBoxRef}
                style={{
                  height: virtualizer.getTotalSize(),
                  width: '100%',
                  position: 'relative',
                }}
              >
                {virtualizer.getVirtualItems().map((vRow) => {
                  const row = feedRows[vRow.index];
                  if (!row) return null;
                  return (
                    <div
                      key={vRow.key}
                      data-index={vRow.index}
                      ref={virtualizer.measureElement}
                      style={{
                        position: 'absolute',
                        top: 0,
                        left: 0,
                        width: '100%',
                        transform: `translateY(${vRow.start}px)`,
                      }}
                    >
                      {row.type === 'date' ? (
                        <div className="ios-date-pill-wrap">
                          <span className="ios-date-pill">{row.dateLabel}</span>
                        </div>
                      ) : (() => {
                        const entry = row.entry;
                        const head = entry.head;
                        const isAlbumEntry = entry.items.length > 1;
                        const rowMedia = mediaMap[head.message_id] ?? null;
                        const albumMediaList = isAlbumEntry
                          ? entry.items.map((it) => mediaMap[it.message_id])
                          : null;
                        const replyTarget = head.reply_to_msg_id
                          ? msgById.get(head.reply_to_msg_id) ?? null
                          : null;
                        const rowTranscription =
                          transcriptions?.[`${head.chat_id}_${head.message_id}`] ?? null;
                        const senderChat = head.sender_id
                          ? chatByIdMap.get(head.sender_id)
                          : undefined;
                        const fwdItem = entry.items.find((it) => it.fwd_from_chat_id);
                        const fwdChatTitle = fwdItem?.fwd_from_chat_id
                          ? chatByIdMap.get(fwdItem.fwd_from_chat_id)?.title ?? null
                          : null;
                        const isChecked = entry.items.some((it) => selectedIdSet.has(it.message_id));
                        const isHighlighted = entry.items.some(
                          (it) =>
                            highlightMessageId === it.message_id ||
                            highlightedMatchId === it.message_id
                        );
                        const isReplyFlash = entry.items.some(
                          (it) => it.message_id === flashReplyMsgId
                        );
                        const isSpoilerRevealed = Boolean(revealedSpoilers[head.message_id]);
                        const mediaRetryCount = mediaRetryMap[head.message_id] || 0;
                        return (
                          <FeedRowItem
                            row={row}
                            chat={chat}
                            rowMedia={rowMedia}
                            albumMediaList={albumMediaList}
                            mediaRetryCount={mediaRetryCount}
                            replyTarget={replyTarget}
                            rowTranscription={rowTranscription}
                            senderChat={senderChat}
                            fwdChatTitle={fwdChatTitle}
                            apiClient={apiClient}
                            isGroupChat={isGroupChat}
                            isBroadcastChannel={isBroadcastChannel}
                            isSavedMessages={isSavedMessages}
                            selectionMode={selectionMode}
                            isChecked={isChecked}
                            isHighlighted={isHighlighted}
                            isReplyFlash={isReplyFlash}
                            isSpoilerRevealed={isSpoilerRevealed}
                            freshMsgIdsRef={freshMsgIdsRef}
                            onRevealSpoiler={handleRevealSpoiler}
                            settings={settings}
                            avatarRefreshKey={avatarRefreshKey}
                            selfNameColor={selfNameColor}
                            selfUserId={selfUserId}
                            selfFullName={selfFullName}
                            onOpenSelfProfile={onOpenSelfProfile}
                            activeBurstSlug={
                              burstTargetMsgId === head.message_id ? burstTargetSlug : null
                            }
                            translatedEntry={translatedTexts[head.message_id] ?? null}
                            isTranslating={translatingMsgId === head.message_id}
                            onToggleSelect={handleToggleSelect}
                            onContextMenu={handleMessageContextMenu}
                            onForwardMsg={setForwardMsg}
                            onScrollToMessage={handleReplyJump}
                            onNavigateToChat={onNavigateToChat}
                            onRetryMedia={handleRetryMedia}
                            onOpenLightbox={setLightboxState}
                            onOpenGiftModal={setServiceGiftModal}
                            onOpenStickerPack={setStickerPackTarget}
                            onOpenPeerProfile={onOpenPeerProfile}
                            onOpenMention={onOpenMention}
                            onStartCall={onStartCall}
                            onPlayTrack={onPlayTrack}
                            onPlayVoiceMsg={handlePlayVoiceMsg}
                            onPlayRoundVideoMsg={handlePlayVoiceMsg}
                            onToggleTranscribe={onToggleTranscribe}
                            onToggleReaction={handleToggleReactionCb}
                            onOpenEditHistory={handleOpenEditHistoryCb}
                          />
                        );
                      })()}
                    </div>
                  );
                })}
              </div>
            )}

            {hasMoreNewer && loadingNewer && (
              <div className="ios-load-older-bar">
                <div className="ios-older-spinner" />
              </div>
            )}

            <div ref={bottomAnchorRef} />
          </div>
        </div>

        <CustomScrollbar
          scrollRef={messagesScrollRef}
          variant="chat"
          contentVersion={feedRows.length}
          onUserScrollStart={() => {
            userScrolledUpRef.current = true;
            stickToBottomRef.current = false;
            lastUserUpIntentAtRef.current = performance.now();
            cancelSettleGuardRef.current?.();
          }}
        />

        {/* Scroll-to-bottom Floating Button + tdesktop Unread Badge */}
        {showScrollBottom && (
          <button
            type="button"
            className="ios-scroll-bottom-btn"
            onClick={() => void jumpToBottomImmediate()}
            aria-label="В конец диалога"
          >
            {chat.unread_count > 0 && (
              <span className={`td-scroll-unread-badge ${chat.is_muted ? 'muted' : ''}`}>
                {chat.unread_count > 999 ? '999+' : chat.unread_count}
              </span>
            )}
            <IconArrowDown size={18} />
          </button>
        )}
      </div>

      {/* Drag & Drop Visual Cue */}
      {isDraggingFile && !isReadOnlyChannel && (
        <div className="ios-drop-glass-overlay">
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 10, textAlign: 'center' }}>
            <IconFile size={34} />
            <div style={{ fontSize: 16, fontWeight: 700, color: '#fff' }}>Отпустите файлы для отправки</div>
            <div style={{ fontSize: 12.5, color: 'var(--text-secondary)' }}>
              Откроется окно предпросмотра с выбором сжатия и подписью
            </div>
          </div>
        </div>
      )}

      {/* Live File & Photo Upload Progress Dock */}
      <ChatUploadDock chatId={chat.chat_id} />

      {/* Full-width Flat Composer Bar OR Join / Broadcast Channel Mute Bar */}
      {isNotMemberChannel ? (
        <div className="ios-composer-bar ios-channel-mute-wrap">
          <button
            type="button"
            className="ios-channel-mute-btn is-join"
            disabled={isJoiningChannel || !onJoinChannel}
            onClick={() => {
              if (!onJoinChannel || isJoiningChannel) return;
              setIsJoiningChannel(true);
              void Promise.resolve(onJoinChannel(chat)).finally(() => {
                setIsJoiningChannel(false);
              });
            }}
          >
            {isJoiningChannel
              ? 'ПОДКЛЮЧЕНИЕ...'
              : isBroadcastChannel
                ? 'ПОДПИСАТЬСЯ'
                : 'ПРИСОЕДИНИТЬСЯ'}
          </button>
        </div>
      ) : isReadOnlyChannel ? (
        <div className="ios-composer-bar ios-channel-mute-wrap">
          <button
            type="button"
            className="ios-channel-mute-btn"
            disabled={isTogglingMute}
            onClick={() => void handleToggleChannelMute()}
          >
            {chat.is_muted ? 'ВКЛ. УВЕДОМЛЕНИЯ' : 'ВЫКЛ. УВЕДОМЛЕНИЯ'}
          </button>
        </div>
      ) : (
        <ChatComposerBar
          chat={chat}
          apiClient={apiClient}
          telegramConnected={telegramConnected}
          settings={settings}
          isSelfPremium={isSelfPremium}
          replyToMsg={replyToMsg}
          editingMsg={editingMsg}
          composerReplyThumb={composerReplyThumb}
          dockedPickerOpen={dockedPickerOpen}
          onToggleDockedPicker={() => setDockedPickerOpen((v) => !v)}
          pickerBridgeRef={composerPickerBridgeRef}
          onClearReply={() => setReplyToMsg(null)}
          onClearEdit={() => setEditingMsg(null)}
          onEditLastMessage={() => {
            const lastOwn = [...messages]
              .reverse()
              .find((m) => m.is_outgoing && m.text.trim().length > 0);
            if (lastOwn) {
              setEditingMsg(lastOwn);
            }
          }}
          onOpenFilePicker={() => fileInputRef.current?.click()}
          onRefresh={onRefresh}
          onMessageUpdated={onMessageUpdated}
          onJumpToBottom={() => void jumpToBottomImmediate()}
        />
      )}

      {/* Right-Click Context Menu */}
      {contextMenu && (
        <MessageContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          msg={contextMenu.msg}
          isPinned={peerInfo?.pinned_message_id === contextMenu.msg.message_id}
          availableReactions={availableReactions}
          apiClient={apiClient}
          isSelfPremium={isSelfPremium}
          showTranslateButton={settings.advanced.show_translate_button !== false}
          onClose={() => setContextMenu(null)}
          onReact={(target, currentlyChosen) => {
            void handleToggleReaction(contextMenu.msg, target, currentlyChosen);
          }}
          onTranslate={(m) => {
            void handleTranslateMessage(m);
          }}
          onReply={(m) => {
            setEditingMsg(null);
            setReplyToMsg(m);
          }}
          onEdit={(m) => {
            setReplyToMsg(null);
            setEditingMsg(m);
          }}
          onForward={(m) => setForwardMsg(m)}
          onPin={(m, unpin) => {
            void handlePinToggle(m, unpin);
          }}
          onCopy={(m) => {
            void navigator.clipboard.writeText(m.text).catch(() => {});
            showToast('Текст скопирован', 'success');
          }}
          onSelect={(m) => {
            setSelectionMode(true);
            setSelectedIds([m.message_id]);
          }}
          onOpenEditHistory={(m) => {
            void openEditHistory(m);
          }}
          onViewStickerPack={
            contextMenu.msg.media_kind === 'sticker'
              ? (m) => {
                  setStickerPackTarget({
                    documentId: m.document_id_str || '0',
                    chatId: m.chat_id,
                    messageId: m.message_id,
                    emoji: m.text || undefined,
                  });
                }
              : undefined
          }
          onFaveSticker={
            contextMenu.msg.media_kind === 'sticker' && contextMenu.msg.document_id_str
              ? (m) => {
                  if (!apiClient || !m.document_id_str) return;
                  void apiClient
                    .faveSticker(m.document_id_str, false)
                    .then(() => showToast('Стикер добавлен в избранные', 'success'))
                    .catch(() => showToast('Не удалось добавить стикер в избранные', 'danger'));
                }
              : undefined
          }
          onSaveMedia={
            contextMenu.msg.has_media && apiClient
              ? (m) => {
                  const docId = m.document_id_str || null;
                  const url =
                    m.media_kind === 'sticker' && docId
                      ? apiClient.getDocumentUrl(docId)
                      : apiClient.getMessageMediaUrl(m.chat_id, m.message_id);
                  const ext =
                    m.media_kind === 'photo'
                      ? 'jpg'
                      : m.media_kind === 'sticker'
                        ? 'webp'
                        : m.media_kind === 'video' || m.media_kind === 'video_note' || m.media_kind === 'gif'
                          ? 'mp4'
                          : m.media_kind === 'voice'
                            ? 'ogg'
                            : 'bin';
                  const fname = m.media_file_name || `mirage_${m.chat_id}_${m.message_id}.${ext}`;
                  void downloadMediaFileSafe(url, fname);
                }
              : undefined
          }
          onCopyImage={
            contextMenu.msg.media_kind === 'photo' && apiClient
              ? (m) => {
                  const url = apiClient.getMessageMediaUrl(m.chat_id, m.message_id);
                  void fetch(url, { headers: { 'X-Mirage-Token': apiClient.getToken() } })
                    .then((r) => r.blob())
                    .then(async (blob) => {
                      const img = await createImageBitmap(blob);
                      const canvas = document.createElement('canvas');
                      canvas.width = img.width;
                      canvas.height = img.height;
                      const ctx = canvas.getContext('2d');
                      ctx?.drawImage(img, 0, 0);
                      img.close();
                      const pngBlob = await new Promise<Blob | null>((res) =>
                        canvas.toBlob(res, 'image/png')
                      );
                      canvas.width = 0;
                      canvas.height = 0;
                      if (!pngBlob) throw new Error('png encode failed');
                      await navigator.clipboard.write([
                        new ClipboardItem({ 'image/png': pngBlob }),
                      ]);
                      showToast('Изображение скопировано', 'success');
                    })
                    .catch(() => showToast('Не удалось скопировать изображение', 'danger'));
                }
              : undefined
          }
          onCopyLink={
            chat?.username
              ? (m) => {
                  const link = `https://t.me/${chat.username}/${m.message_id}`;
                  void navigator.clipboard.writeText(link).catch(() => {});
                  showToast('Ссылка скопирована', 'success');
                }
              : undefined
          }
          canDelete={Boolean(
            chat &&
              (chat.chat_type === 'private' ||
                chat.chat_type === 'group' ||
                contextMenu.msg.is_outgoing)
          )}
          onDelete={(m) => {
            openDeleteConfirm([m.message_id], false);
          }}
        />
      )}

      {/* Ctrl+V & Drag&Drop Media Preview Modal */}
      <MediaSendModal
        files={pendingFiles}
        compress={pendingCompress}
        onToggleCompress={setPendingCompress}
        caption={pendingCaption}
        onCaptionChange={setPendingCaption}
        onAddFiles={(extra) => setPendingFiles((prev) => [...prev, ...extra])}
        onRemoveFile={(index) =>
          setPendingFiles((prev) => prev.filter((_, idx) => idx !== index))
        }
        onCancel={closeAttachmentModal}
        onSend={() => void sendPendingAttachments()}
        isSending={isSendingFiles}
      />

      {/* Forward Message Modal */}
      <ForwardModal
        isOpen={Boolean(forwardMsg)}
        chats={forwardMsg ? getChatsSnapshot() : []}
        currentChatId={chat.chat_id}
        apiClient={apiClient}
        avatarRefreshKey={avatarRefreshKey}
        previewText={
          forwardMsg?.text?.trim() ||
          (forwardMsg?.has_media ? forwardMsg.media_file_name || 'Медиавложение' : undefined)
        }
        onSelectChat={(toChatId) => void handleForwardToChat(toChatId)}
        onClose={() => setForwardMsg(null)}
      />

      {/* Service Gift Detail Modal */}
      <GiftDetailModal
        gift={serviceGiftModal}
        apiClient={apiClient}
        onOpenPeerProfile={(uid, title) => {
          setServiceGiftModal(null);
          onOpenPeerProfile?.(uid, title);
        }}
        onClose={() => setServiceGiftModal(null)}
      />

      {/* Sticker Set Preview & Add/Remove Modal */}
      <StickerPackModal
        target={stickerPackTarget}
        apiClient={apiClient}
        onClose={() => setStickerPackTarget(null)}
        onSendSticker={async (st) => {
          if (!apiClient || !chat) return;
          try {
            await apiClient.sendDocument(chat.chat_id, {
              document_id: st.document_id_str || st.document_id,
              kind: 'sticker',
              emoji: st.emoji,
              reply_to_msg_id: replyToMsg?.message_id ?? null,
            });
            setReplyToMsg(null);
            onRefresh?.();
            void jumpToBottomImmediate();
          } catch {
            showToast('Не удалось отправить стикер', 'danger');
          }
        }}
      />

      {/* Edit History Modal */}
      {editHistoryModal && (
        <div className="ios-modal-backdrop" onClick={() => setEditHistoryModal(null)}>
          <div className="ios-modal-card" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <span style={{ fontSize: 16, fontWeight: 700 }}>История правок</span>
              <button type="button" className="ios-composer-action" onClick={() => setEditHistoryModal(null)}>
                <IconClose size={16} />
              </button>
            </div>
            <div className="ios-scroll" style={{ maxHeight: 320, display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div className="ios-group-card" style={{ padding: 12 }}>
                <div style={{ fontSize: 11, color: 'var(--tg-accent)', fontWeight: 700 }}>Текущий текст</div>
                <div style={{ fontSize: 13.5, marginTop: 4 }}>{editHistoryModal.msg.text}</div>
              </div>
              {editHistoryModal.edits.map((ed) => (
                <div key={ed.id} className="ios-group-card" style={{ padding: 12 }}>
                  <div style={{ fontSize: 11, color: 'var(--text-tertiary)' }}>
                    {formatMessageTime(ed.edited_at, true)}
                  </div>
                  <div style={{ fontSize: 13, color: 'var(--text-secondary)', marginTop: 4 }}>{ed.old_text}</div>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* Official Telegram Theme & Custom Wallpaper Drawer/Modal */}
      <ChatThemeWallpaperDrawer
        isOpen={themeDrawerOpen}
        chatId={chat.chat_id}
        chatTitle={isSavedMessages ? 'Избранное' : chat.title}
        apiClient={apiClient}
        activeThemeId={activeChatThemeId}
        activeWallpaperPreset={effectiveWpPreset}
        activeCustomWallpaperUrl={effectiveCustomWpUrl}
        hasPerChatWallpaper={Boolean(perChatWp)}
        onSelectTheme={(themeId) => {
          const updated = savePerChatTheme(chat.chat_id, themeId);
          setPerChatThemes(updated);
        }}
        onSelectWallpaper={(preset, customUrl, scope) => {
          if (scope === 'global') {
            const cleared = savePerChatWallpaper(chat.chat_id, null);
            setPerChatWallpapers(cleared);
            onGlobalWallpaperChange?.(preset, customUrl);
          } else {
            const updated = savePerChatWallpaper(chat.chat_id, { preset, customUrl });
            setPerChatWallpapers(updated);
          }
        }}
        onResetChatWallpaper={() => {
          const updated = savePerChatWallpaper(chat.chat_id, null);
          setPerChatWallpapers(updated);
        }}
        onClose={() => setThemeDrawerOpen(false)}
      />

      {/* Official Telegram / AyuGram Chat History Export Modal */}
      <ChatExportModal
        isOpen={exportModalOpen}
        chatId={chat.chat_id}
        chatTitle={isSavedMessages ? 'Избранное' : chat.title}
        apiClient={apiClient}
        onClose={() => setExportModalOpen(false)}
      />

      {/* Fullscreen Media Lightbox */}
      <MediaLightbox
        mediaUrl={lightboxState?.url ?? null}
        mediaKind={lightboxState?.kind}
        fileName={lightboxState?.fileName}
        caption={lightboxState?.caption}
        date={lightboxState?.date}
        items={galleryItems}
        initialIndex={
          lightboxState
            ? Math.max(
                0,
                galleryItems.findIndex((it) =>
                  lightboxState.messageId
                    ? it.messageId === lightboxState.messageId
                    : it.url === lightboxState.url
                )
              )
            : 0
        }
        onForward={(item) => {
          const target = item.messageId ? msgById.get(item.messageId) : undefined;
          if (target) {
            setLightboxState(null);
            setForwardMsg(target);
          }
        }}
        onDelete={(item) => {
          const target = item.messageId ? msgById.get(item.messageId) : undefined;
          if (target) {
            openDeleteConfirm([target.message_id], true);
          }
        }}
        onClose={() => setLightboxState(null)}
      />

      {/* Delete Confirmation Modal (Telegram Desktop style with Revoke checkbox) */}
      {deleteConfirm && chat && (
        <div
          className="ios-modal-backdrop"
          style={{ zIndex: 12000 }}
          onClick={() => !isDeletingBatch && setDeleteConfirm(null)}
        >
          <div
            className="ios-modal-card"
            style={{ maxWidth: 380, padding: '20px 22px' }}
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              if (e.key === 'Escape' && !isDeletingBatch) {
                e.stopPropagation();
                setDeleteConfirm(null);
              } else if (e.key === 'Enter' && !isDeletingBatch) {
                e.preventDefault();
                void executeConfirmedDelete();
              }
            }}
          >
            <div style={{ fontSize: 16, fontWeight: 600, marginBottom: 10 }}>
              {deleteConfirm.messageIds.length > 1
                ? `Удалить ${deleteConfirm.messageIds.length} сообщений?`
                : 'Удалить это сообщение?'}
            </div>
            {(chat.chat_type === 'private' && !isSavedMessages) ||
            chat.chat_type === 'group' ? (
              <label
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 10,
                  margin: '12px 0 18px',
                  cursor: 'pointer',
                  fontSize: 14,
                  userSelect: 'none',
                }}
              >
                <input
                  type="checkbox"
                  checked={deleteRevokeForAll}
                  onChange={(e) => setDeleteRevokeForAll(e.target.checked)}
                  style={{ width: 17, height: 17, accentColor: 'var(--ios-accent)' }}
                />
                <span>
                  {chat.chat_type === 'private'
                    ? `Также удалить для ${chat.title}`
                    : 'Удалить для всех участников'}
                </span>
              </label>
            ) : chat.chat_type === 'channel' || chat.chat_type === 'supergroup' ? (
              <div style={{ fontSize: 13, color: 'var(--ios-text-secondary)', margin: '6px 0 18px' }}>
                {deleteConfirm.messageIds.length > 1
                  ? 'Выбранные сообщения будут удалены для всех участников.'
                  : 'Сообщение будет удалено для всех участников.'}
              </div>
            ) : (
              <div style={{ height: 10 }} />
            )}
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 10 }}>
              <button
                type="button"
                className="ios-btn-ghost"
                disabled={isDeletingBatch}
                onClick={() => setDeleteConfirm(null)}
              >
                Отмена
              </button>
              <button
                type="button"
                className="ios-btn-danger"
                disabled={isDeletingBatch}
                autoFocus
                onClick={() => void executeConfirmedDelete()}
              >
                {isDeletingBatch ? 'Удаление…' : 'Удалить'}
              </button>
            </div>
          </div>
        </div>
      )}
    </main>

    {dockedPickerOpen && !isReadOnlyChannel && !isNotMemberChannel && (
      <aside
        ref={rightPickerRef}
        className="td-right-picker-dock"
        style={{ '--right-picker-width': `${rightPickerWidth}px` } as React.CSSProperties}
        aria-label="Панель эмодзи, стикеров и GIF"
      >
        <div
          className="td-picker-resizer"
          onMouseDown={(e) => {
            e.preventDefault();
            rightResizingRef.current = true;
            document.body.style.cursor = 'col-resize';
          }}
          aria-hidden="true"
        />
        <PanelErrorBoundary panelName="StickerGifPicker">
          <StickerGifPicker
            isOpen={true}
            docked={true}
            onClose={() => setDockedPickerOpen(false)}
            onSelectEmoji={(em) => composerPickerBridgeRef.current?.insertEmoji(em)}
            onSelectSticker={(st) => {
              void composerPickerBridgeRef.current?.selectSticker(st);
            }}
            onSelectGif={(gif) => {
              void composerPickerBridgeRef.current?.selectGif(gif);
            }}
            client={apiClient}
            telegramConnected={telegramConnected}
            localPremiumEnabled={false}
            isSelfPremium={isSelfPremium}
            onRequirePremium={(msg) => showToast(msg || 'Доступно только с Telegram Premium', 'info')}
            powerSaving={settings.advanced.power_saving_disable_animations}
          />
        </PanelErrorBoundary>
      </aside>
    )}
    </div>
  );
};

export const ChatView = React.memo(ChatViewInner);
