import React, { startTransition, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AccountProfile,
  AccountSlot,
  ActiveCallSession,
  AvailableReactionRecord,
  ChatFolderRecord,
  ChatRecord,
  ChatScrollState,
  DaemonPushEvent,
  DaemonStatus,
  LiquidGlassConfig,
  LockStatusResponse,
  MessageRecord,
  MirageSettings,
  MusicTrack,
  NoiseSuppressionLevel,
  ProfileShowcaseResponse,
} from './types/mirage';
import { MirageApiClient, clearPeerSwrStorageAndMemory, resolveIpcConnection } from './api/mirageClient';
import { clearMediaNegativeCache, trimMediaRamCaches } from './api/mediaCache';
import { globalAudioStore } from './audio/globalAudioStore';
import { PanelErrorBoundary } from './components/PanelErrorBoundary';
import { trimStickerAssetCache } from './components/StickerPlayer';
import { trimPatternMaskCache } from './components/GiftBackdropPattern';
import {
  clearAllTypingLabels,
  clearAllUploadProgress,
  clearDraftsMemoryAndStorage,
  flushDraftsStorageNow,
  isPasscodeCacheBlocked,
  markPeerBlocked,
  setChatsSnapshot,
  setDraftForChat,
  setPasscodeCacheBlocked,
  setTypingLabelForChat,
  upsertUploadProgress,
} from './utils/uiStores';
import { TitleBar } from './components/TitleBar';
import { IosLeftPane } from './components/IosLeftPane';
import { ChatView } from './components/ChatView';
import { VoiceTranscriptionViewState } from './components/VoiceNotePlayer';
import { ProfileInspector } from './components/ProfileInspector';
import { QrPeerTarget, QrProfileModal } from './components/QrProfileModal';
import { SettingsView, SettingsSectionId } from './components/SettingsView';
import { LockScreen } from './components/LockScreen';
import { AuthScreen } from './components/AuthScreen';
import { PlaybackStateSnapshot, TopMusicPlayer } from './components/TopMusicPlayer';
import { findThemeById, applyCustomThemeTokens } from './utils/themeEngine';
import { ActiveCallBar, CallOverlayModal } from './components/CallOverlayModal';
import { WebRtcCallEngine } from './calls/webrtcCallEngine';
import { CallsModal, ContactsModal } from './components/CallsContactsModals';
import { LightboxMediaItem, MediaLightbox } from './components/MediaLightbox';
import { CustomScrollbar } from './components/CustomScrollbar';
import { ConfirmDialog } from './components/ConfirmDialog';
import { useToast } from './components/LiquidToast';
import { downloadMediaFileSafe, openExternalUrl } from './utils/openExternal';
import { flushScrollDiagNow, logScrollDiag } from './utils/scrollDiag';
import { isWindowActive, subscribeWindowActivity } from './utils/windowActivity';
import { shouldNotifyIncomingMessage } from './utils/notificationPolicy';
import { I18nProvider, t } from './utils/i18n';

const SCROLL_STORAGE_KEY = 'mirage_scroll_positions_v3';
const LAST_CHAT_STORAGE_KEY = 'mirage_last_chat_id_v1';
const RECENT_MSGS_STORAGE_KEY = 'mirage_recent_msgs_cache_v3';

function normalizeRnnoiseLevel(raw: unknown): NoiseSuppressionLevel {
  const s = String(raw || '').toLowerCase();
  if (s === 'off' || s === 'soft' || s === 'max') return s;
  return 'soft';
}

function normalizeMirageSettings(raw: MirageSettings): MirageSettings {
  return {
    ...raw,
    ghost: {
      ...raw.ghost,
      ghost_mode_enabled: raw.ghost?.ghost_mode_enabled ?? false,
      dont_listen_voice: raw.ghost?.dont_listen_voice ?? false,
      send_read_after_reply: raw.ghost?.send_read_after_reply ?? false,
      save_bot_chats: raw.ghost?.save_bot_chats ?? false,
    },
    audio: {
      ...raw.audio,
      rnnoise_level: normalizeRnnoiseLevel(raw.audio?.rnnoise_level),
    },
    advanced: {
      ...raw.advanced,
      call_ringtone_enabled: raw.advanced?.call_ringtone_enabled ?? true,
      call_ringtone_volume: raw.advanced?.call_ringtone_volume ?? 80,
      custom_call_ringtone: raw.advanced?.custom_call_ringtone ?? null,
      custom_call_ringtone_name: raw.advanced?.custom_call_ringtone_name ?? null,
      ui_language: raw.advanced?.ui_language || 'ru',
      show_translate_button: raw.advanced?.show_translate_button ?? true,
      translate_entire_chats: raw.advanced?.translate_entire_chats ?? false,
      do_not_translate_langs: Array.isArray(raw.advanced?.do_not_translate_langs)
        ? raw.advanced.do_not_translate_langs
        : [],
    },
  };
}

function readPersistedChatMessages(): Map<number, MessageRecord[]> {
  const map = new Map<number, MessageRecord[]>();
  if (isPasscodeCacheBlocked()) return map;
  try {
    const raw = localStorage.getItem(RECENT_MSGS_STORAGE_KEY);
    if (!raw) return map;
    const parsed = JSON.parse(raw) as Record<string, MessageRecord[]>;
    if (parsed && typeof parsed === 'object') {
      for (const [k, list] of Object.entries(parsed)) {
        const cid = Number(k);
        if (Number.isFinite(cid) && Array.isArray(list) && list.length > 0) {
          const ordered = [...list].sort(
            (a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id
          );
          map.set(cid, ordered);
        }
      }
    }
  } catch {
    // ignore storage errors
  }
  return map;
}

function mergeLiveIncomingMessage(prev: MessageRecord[], msg: MessageRecord): MessageRecord[] {
  if (prev.length > 0 && prev[0].chat_id !== msg.chat_id) {
    // Guard against cross-chat contamination during React startTransition chat switches
    return prev;
  }
  if (prev.some((m) => m.message_id === msg.message_id)) {
    return prev;
  }
  if (prev.length === 0) {
    return [msg];
  }
  const oldestId = prev[0].message_id;
  const newestId = prev[prev.length - 1].message_id;
  // NEVER append historical/catch-up messages older than the loaded window tail!
  if (msg.message_id < oldestId) {
    return prev;
  }
  const next =
    msg.message_id > newestId && msg.sent_at >= prev[prev.length - 1].sent_at
      ? [...prev, msg]
      : [...prev, msg].sort((a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id);
  return next.length > 350 ? next.slice(next.length - 350) : next;
}

let recentMsgsPersistTimer: number | null = null;
let pendingRecentMsgsCache: Map<number, MessageRecord[]> | null = null;

function persistRecentChatMessages(cache: Map<number, MessageRecord[]>, immediate = false): void {
  if (isPasscodeCacheBlocked()) return;
  const writeNow = (target: Map<number, MessageRecord[]>) => {
    try {
      const entries = Array.from(target.entries()).slice(-6);
      const compact: Record<string, MessageRecord[]> = {};
      for (const [cid, list] of entries) {
        if (list.length > 0) {
          compact[String(cid)] = list.slice(-30);
        }
      }
      localStorage.setItem(RECENT_MSGS_STORAGE_KEY, JSON.stringify(compact));
    } catch {
      // ignore quota errors
    }
  };
  if (immediate) {
    if (recentMsgsPersistTimer !== null) {
      window.clearTimeout(recentMsgsPersistTimer);
      recentMsgsPersistTimer = null;
    }
    pendingRecentMsgsCache = null;
    writeNow(cache);
    return;
  }
  pendingRecentMsgsCache = cache;
  if (recentMsgsPersistTimer !== null) return;
  recentMsgsPersistTimer = window.setTimeout(() => {
    recentMsgsPersistTimer = null;
    const latest = pendingRecentMsgsCache;
    pendingRecentMsgsCache = null;
    if (!latest || isPasscodeCacheBlocked()) return;
    const flush = () => writeNow(latest);
    const ric = (window as unknown as { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => void }).requestIdleCallback;
    if (ric) ric(flush, { timeout: 2000 });
    else flush();
  }, 2500);
}

let scrollStatesMemCache: Record<string, ChatScrollState> | null = null;
let scrollStatePersistTimer: number | null = null;

function flushLocalScrollStatesNow(): void {
  if (scrollStatePersistTimer !== null) {
    window.clearTimeout(scrollStatePersistTimer);
    scrollStatePersistTimer = null;
  }
  if (!scrollStatesMemCache) return;
  try {
    localStorage.setItem(SCROLL_STORAGE_KEY, JSON.stringify(scrollStatesMemCache));
  } catch {
    // ignore quota errors
  }
}

function readAllLocalScrollStates(): Record<string, ChatScrollState> {
  if (scrollStatesMemCache !== null) return scrollStatesMemCache;
  try {
    const raw = localStorage.getItem(SCROLL_STORAGE_KEY);
    if (!raw) {
      scrollStatesMemCache = {};
      return scrollStatesMemCache;
    }
    const parsed = JSON.parse(raw);
    scrollStatesMemCache =
      parsed && typeof parsed === 'object' ? (parsed as Record<string, ChatScrollState>) : {};
    return scrollStatesMemCache;
  } catch {
    scrollStatesMemCache = {};
    return scrollStatesMemCache;
  }
}

function writeLocalScrollState(state: ChatScrollState): void {
  try {
    const map = readAllLocalScrollStates();
    map[String(state.chat_id)] = state;
    const keys = Object.keys(map);
    if (keys.length > 200) {
      keys
        .sort((a, b) => (map[a]?.updated_at || 0) - (map[b]?.updated_at || 0))
        .slice(0, keys.length - 200)
        .forEach((k) => delete map[k]);
    }
    if (scrollStatePersistTimer !== null) return;
    scrollStatePersistTimer = window.setTimeout(() => {
      scrollStatePersistTimer = null;
      try {
        if (scrollStatesMemCache) {
          localStorage.setItem(SCROLL_STORAGE_KEY, JSON.stringify(scrollStatesMemCache));
        }
      } catch {
        // ignore quota errors
      }
    }, 1500);
  } catch {
    // ignore storage errors
  }
}

export function resolveFontStack(fontFamily: string): string {
  switch (fontFamily) {
    case 'Segoe UI':
      return "'Segoe UI', 'Open Sans', -apple-system, BlinkMacSystemFont, system-ui, sans-serif";
    case 'Open Sans':
      return "'Open Sans', 'Segoe UI', -apple-system, BlinkMacSystemFont, system-ui, sans-serif";
    case 'Inter':
      return "'Inter', 'Segoe UI', -apple-system, BlinkMacSystemFont, sans-serif";
    case 'Roboto':
      return "'Roboto', 'Segoe UI', -apple-system, BlinkMacSystemFont, sans-serif";
    case 'SF Pro Display':
    case 'System UI':
      return "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'SF Pro Display', 'Segoe UI', sans-serif";
    case 'JetBrains Mono':
      return "'JetBrains Mono', 'Cascadia Code', 'Consolas', monospace";
    default:
      return "'Segoe UI', 'Open Sans', -apple-system, BlinkMacSystemFont, system-ui, sans-serif";
  }
}

const DEFAULT_SETTINGS: MirageSettings = {
  ghost: {
    ghost_mode_enabled: false,
    hide_read_receipts: false,
    hide_online_status: false,
    hide_typing: false,
    hide_story_views: false,
    dont_listen_voice: false,
    send_read_after_reply: false,
    save_deleted_messages: true,
    save_edit_history: true,
    auto_save_ttl_media: true,
    save_bot_chats: false,
  },
  audio: {
    rnnoise_level: 'soft',
    high_bitrate_voice: true,
  },
  network: {
    proxy_url: null,
    preload_media_on_scroll: true,
    send_photos_uncompressed: false,
  },
  theme: {
    opacity: 0.68,
    blur_radius: 28,
    refraction_strength: 0.25,
    accent_color: '#4082bc',
    font_family: 'Segoe UI',
    water_ripple_enabled: false,
    custom_icons_dir: null,
    ui_scale_percent: 100,
    bubble_radius: 15,
    avatar_radius: 50,
    hide_bubble_tails: false,
    translucent_deleted_messages: false,
    deleted_label: 'Удалено',
    edited_label: 'изменено',
    show_seconds_in_time: false,
    show_chat_id: false,
    hide_folder_badges: false,
    hide_all_chats_folder: false,
    local_telegram_premium: false,
    theme_mode: 'oled',
    show_folder_tags: true,
    wallpaper_blur: 0,
    wallpaper_dim: 0.35,
  },
  privacy: {
    passcode_enabled: false,
    passcode_salt: null,
    passcode_hash: null,
    auto_lock_minutes: 0,
    hide_sponsored_ads: true,
    hide_similar_channels: true,
    shadow_ban_blocked_users: false,
    filter_zalgo_text: true,
  },
  advanced: {
    auto_download_private: true,
    auto_download_groups: true,
    auto_download_channels: false,
    download_dir: null,
    power_saving_disable_animations: false,
    show_tray_icon: true,
    show_unread_in_title: true,
    notification_corner: 'bottom-right',
    notify_all_accounts: true,
    notifications_enabled: true,
    notification_sound_enabled: true,
    notification_sound_volume: 80,
    custom_notification_sound: null,
    custom_notification_sound_name: null,
    call_ringtone_enabled: true,
    call_ringtone_volume: 80,
    custom_call_ringtone: null,
    custom_call_ringtone_name: null,
    preferred_mic_id: null,
    preferred_speaker_id: null,
    notification_mode: 'default',
    notification_whitelist_ids: [],
    notification_muted_ids: [],
    mute_new_private_chats: false,
    mute_new_groups: false,
    mute_new_channels: false,
    ui_language: 'ru',
    show_translate_button: true,
    translate_entire_chats: false,
    do_not_translate_langs: [],
  },
};

async function playConfiguredNotificationSound(
  adv: MirageSettings['advanced'],
  apiClient: MirageApiClient | null,
  reusedAudioRef: React.MutableRefObject<HTMLAudioElement | null>
): Promise<void> {
  if (adv.notification_sound_enabled === false) return;
  const volPct = Math.min(100, Math.max(0, Number(adv.notification_sound_volume ?? 80)));
  const vol = volPct / 100;
  if (vol <= 0) return;

  const customFile = adv.custom_notification_sound;
  if (customFile) {
    if (
      typeof window !== 'undefined' &&
      ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
    ) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const played = await invoke<boolean>('play_notification_sound', {
          fileName: customFile,
          volumePct: volPct,
        });
        if (played) return;
      } catch {
        // fall through to HTMLAudioElement
      }
    }
    if (apiClient) {
      try {
        const url = apiClient.getNotificationSoundUrl(customFile);
        const audio = reusedAudioRef.current ?? new Audio();
        reusedAudioRef.current = audio;
        audio.pause();
        audio.src = url;
        audio.volume = vol;
        audio.currentTime = 0;
        await audio.play();
        return;
      } catch {
        // fall through to WebAudio chime
      }
    }
  }

  await playDefaultNotifChime(vol);
}

let sharedNotifAudioCtx: AudioContext | null = null;
let sharedNotifSuspendTimer: number | null = null;
function getSharedNotifAudioCtx(): AudioContext | null {
  try {
    if (!sharedNotifAudioCtx || sharedNotifAudioCtx.state === 'closed') {
      sharedNotifAudioCtx = new AudioContext();
    }
    return sharedNotifAudioCtx;
  } catch {
    return null;
  }
}

function scheduleNotifAudioSuspend(): void {
  if (typeof window === 'undefined') return;
  if (sharedNotifSuspendTimer !== null) {
    window.clearTimeout(sharedNotifSuspendTimer);
  }
  sharedNotifSuspendTimer = window.setTimeout(() => {
    sharedNotifSuspendTimer = null;
    if (sharedNotifAudioCtx && sharedNotifAudioCtx.state === 'running') {
      void sharedNotifAudioCtx.suspend().catch(() => {});
    }
  }, 4000);
}

async function playDefaultNotifChime(vol: number): Promise<void> {
  try {
    const nCtx = getSharedNotifAudioCtx();
    if (!nCtx) return;
    if (nCtx.state === 'suspended') {
      await nCtx.resume().catch(() => {});
    }
    const t0 = nCtx.currentTime;
    const osc = nCtx.createOscillator();
    const gain = nCtx.createGain();
    osc.type = 'sine';
    osc.frequency.setValueAtTime(784, t0);
    osc.frequency.setValueAtTime(1046.5, t0 + 0.065);
    gain.gain.setValueAtTime(0.0001, t0);
    gain.gain.exponentialRampToValueAtTime(Math.max(0.002, 0.08 * vol), t0 + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.24);
    osc.connect(gain);
    gain.connect(nCtx.destination);
    osc.onended = () => {
      try {
        osc.disconnect();
        gain.disconnect();
      } catch {
        // ignore
      }
    };
    osc.start(t0);
    osc.stop(t0 + 0.26);
    scheduleNotifAudioSuspend();
  } catch {
    // ignore audio policy failures
  }
}

async function dismissIncomingCallNotif(callIdStr?: string | null): Promise<void> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
    return;
  }
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('dismiss_incoming_call_notification', {
      callIdStr: callIdStr ?? null,
    });
  } catch {
    // ignore
  }
}

function stopIncomingRingtone(ringtoneAudioRef: React.MutableRefObject<HTMLAudioElement | null>): void {
  if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
    void import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('stop_call_ringtone'))
      .catch(() => {});
  }
  const el = ringtoneAudioRef.current;
  if (el) {
    try {
      el.pause();
      el.currentTime = 0;
      el.removeAttribute('src');
      el.load();
    } catch {
      // ignore
    }
  }
}

async function startIncomingRingtone(
  adv: MirageSettings['advanced'],
  apiClient: MirageApiClient | null,
  ringtoneAudioRef: React.MutableRefObject<HTMLAudioElement | null>,
  fallbackTone: () => void
): Promise<void> {
  if (adv.call_ringtone_enabled === false) return;
  const volPct = Math.min(100, Math.max(0, Number(adv.call_ringtone_volume ?? 80)));
  if (volPct <= 0) return;

  const customFile = adv.custom_call_ringtone;
  if (customFile) {
    if (
      typeof window !== 'undefined' &&
      ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
    ) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const started = await invoke<boolean>('start_call_ringtone', {
          fileName: customFile,
          volumePct: volPct,
        });
        if (started) return;
      } catch {
        // fall through to HTMLAudioElement
      }
    }
    if (apiClient) {
      try {
        const url = apiClient.getCallRingtoneUrl(customFile);
        const audio = ringtoneAudioRef.current ?? new Audio();
        ringtoneAudioRef.current = audio;
        audio.pause();
        audio.src = url;
        audio.loop = true;
        audio.volume = volPct / 100;
        audio.currentTime = 0;
        await audio.play();
        return;
      } catch {
        // fall through to built-in WebAudio ringtone
      }
    }
  }
  fallbackTone();
}

export const App: React.FC = () => {
  const { showToast } = useToast();
  const [apiClient, setApiClient] = useState<MirageApiClient | null>(null);
  const [isConnecting, setIsConnecting] = useState(true);
  const [connError, setConnError] = useState<string | null>(null);

  const [status, setStatus] = useState<DaemonStatus | null>(null);
  const [settings, setSettings] = useState<MirageSettings>(DEFAULT_SETTINGS);
  const settingsRef = useRef<MirageSettings>(settings);
  settingsRef.current = settings;
  const lastZoomSentRef = useRef<number | null>(null);
  const searchHighlightTimerRef = useRef<number | null>(null);
  const [profile, setProfile] = useState<AccountProfile | null>(null);
  const [showcaseData, setShowcaseData] = useState<ProfileShowcaseResponse | null>(null);
  const [availableReactions, setAvailableReactions] = useState<AvailableReactionRecord[]>([]);

  const [chats, setChats] = useState<ChatRecord[]>([]);
  const [previewChat, setPreviewChat] = useState<ChatRecord | null>(null);
  const [selectedChatId, setSelectedChatId] = useState<number | null>(null);
  const [messages, setMessages] = useState<MessageRecord[]>([]);
  const [hasMoreOlder, setHasMoreOlder] = useState(true);
  const [loadingOlder, setLoadingOlder] = useState(false);
  const [hasMoreNewer, setHasMoreNewer] = useState(false);
  const [loadingNewer, setLoadingNewer] = useState(false);
  const [activeScrollState, setActiveScrollState] = useState<ChatScrollState | null>(null);
  const [highlightMessageId, setHighlightMessageId] = useState<number | null>(null);
  const [activeTrack, setActiveTrack] = useState<MusicTrack | null>(null);
  const [trackQueue, setTrackQueue] = useState<MusicTrack[]>([]);
  const [playerToggleTick, setPlayerToggleTick] = useState(0);
  const [playbackState, setPlaybackState] = useState<PlaybackStateSnapshot>({
    trackId: null,
    isPlaying: false,
    isBuffering: false,
  });
  const [transcriptions, setTranscriptions] = useState<Record<string, VoiceTranscriptionViewState>>({});

  const [accounts, setAccounts] = useState<AccountSlot[]>([]);
  const [activeAccount, setActiveAccount] = useState<AccountSlot | null>(null);
  const [folders, setFolders] = useState<ChatFolderRecord[]>([]);
  const [selectedFolderId, setSelectedFolderId] = useState<number | null>(null);
  const [lockStatus, setLockStatus] = useState<LockStatusResponse>({
    passcode_enabled: false,
    locked: false,
  });

  const [customIcons, setCustomIcons] = useState<Record<string, string>>({});
  const [dockTab, setDockTab] = useState<'contacts' | 'calls' | 'chats' | 'settings'>('chats');
  const dockTabRef = useRef<'contacts' | 'calls' | 'chats' | 'settings'>('chats');
  dockTabRef.current = dockTab;
  const [settingsSection, setSettingsSection] = useState<string>('profile');
  const [inspectorTarget, setInspectorTarget] = useState<
    'chat' | 'self' | { userId: number; title?: string } | null
  >(null);
  const isInspectorOpen = inspectorTarget !== null;
  const [isQrModalOpen, setIsQrModalOpen] = useState(false);
  const [qrTarget, setQrTarget] = useState<QrPeerTarget | null>(null);
  const [isContactsModalOpen, setIsContactsModalOpen] = useState(false);
  const [isCallsModalOpen, setIsCallsModalOpen] = useState(false);
  const [activeCall, setActiveCall] = useState<ActiveCallSession | null>(null);
  const [callLocalStream, setCallLocalStream] = useState<MediaStream | null>(null);
  const [callRemoteStream, setCallRemoteStream] = useState<MediaStream | null>(null);
  const activeCallRef = useRef<ActiveCallSession | null>(null);
  activeCallRef.current = activeCall;
  const callEngineRef = useRef<WebRtcCallEngine | null>(null);
  const apiClientRef = useRef<MirageApiClient | null>(null);
  apiClientRef.current = apiClient;
  const profileRef = useRef<AccountProfile | null>(null);
  profileRef.current = profile;
  const seenNotifIdsRef = useRef<Set<string>>(new Set());
  const sseConnectedAtRef = useRef<number>(Math.floor(Date.now() / 1000));
  const lastNotifSoundAtRef = useRef<number>(0);
  const notifAudioRef = useRef<HTMLAudioElement | null>(null);
  const ringtoneAudioRef = useRef<HTMLAudioElement | null>(null);
  const lastDarkThemeRef = useRef<string>('oled');
  const serverReadMaxMsgRef = useRef<Record<string, number>>({});
  const visibleMaxMsgByChatRef = useRef<Record<number, number>>({});
  const readReceiptTimerRef = useRef<number | null>(null);
  const handleAcceptIncomingCallRef = useRef<(withVideo: boolean) => void>(() => {});
  const handleHangupCallRef = useRef<() => void>(() => {});
  const msgCacheDirtyRef = useRef(false);
  const pendingBgChatsRef = useRef<Map<number, ChatRecord>>(new Map());
  const pendingBgMessagesRef = useRef<MessageRecord[]>([]);
  const transcriptionFallbackTimersRef = useRef<Record<string, { refetch?: number; expire?: number }>>({});
  const typingTimersRef = useRef<Record<number, number>>({});
  const isLockedRef = useRef<boolean>(false);
  isLockedRef.current = Boolean(lockStatus.passcode_enabled && lockStatus.locked);
  const lastUserActivityRef = useRef<number>(Date.now());
  const messagesRef = useRef<MessageRecord[]>(messages);
  messagesRef.current = messages;
  const lastSleepAtRef = useRef<number>(0);
  const runFullUiRamTrimRef = useRef<(aggressive: boolean, manual?: boolean) => Promise<unknown>>(
    async () => null
  );
  const loadWorkspaceDataRef = useRef<(client: MirageApiClient) => Promise<void>>(async () => {});
  const loadMessagesRef = useRef<
    (chatId: number, refresh?: boolean, signal?: AbortSignal, reqId?: number, allowRetry?: boolean) => Promise<void>
  >(async () => {});
  const transcriptionsRef = useRef<Record<string, VoiceTranscriptionViewState>>(transcriptions);
  transcriptionsRef.current = transcriptions;
  const [isWideViewport, setIsWideViewport] = useState<boolean>(
    () => (typeof window !== 'undefined' ? window.innerWidth >= 1180 : true)
  );

  const [chatSearchTick, setChatSearchTick] = useState(0);
  const [avatarRefreshKey, setAvatarRefreshKey] = useState(0);
  const [inspectorLightbox, setInspectorLightbox] = useState<{
    url: string;
    kind?: string;
    fileName?: string;
    date?: number;
    items?: LightboxMediaItem[];
    initialIndex?: number;
  } | null>(null);
  const [confirmModal, setConfirmModal] = useState<{
    title: string;
    message: string;
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => Promise<void> | void;
  } | null>(null);
  const locallyReadInitRef = useRef(false);
  const locallyReadMaxMsgRef = useRef<Record<string, number>>({});
  if (!locallyReadInitRef.current) {
    locallyReadInitRef.current = true;
    try {
      const raw = localStorage.getItem('mirage_local_read_max_v1');
      if (raw) {
        const parsed = JSON.parse(raw) as Record<string, number>;
        if (parsed && typeof parsed === 'object') {
          locallyReadMaxMsgRef.current = parsed;
        }
      }
    } catch {
      locallyReadMaxMsgRef.current = {};
    }
  }

  const [currentAccent, setCurrentAccent] = useState<string>(
    () => localStorage.getItem('mirage_accent_v2') || 'blue'
  );
  const [wallpaperPreset, setWallpaperPreset] = useState<string>(
    () => localStorage.getItem('mirage_wallpaper') || 'obsidian'
  );
  const [customWallpaperUrl, setCustomWallpaperUrl] = useState<string | null>(
    () => localStorage.getItem('mirage_wallpaper_custom') || null
  );

  const selectedChatIdRef = useRef<number | null>(null);
  selectedChatIdRef.current = selectedChatId;
  const activeAccountIdRef = useRef<string | null>(null);
  activeAccountIdRef.current = activeAccount?.id ?? null;
  const chatsRef = useRef<ChatRecord[]>(chats);
  chatsRef.current = chats;
  useEffect(() => {
    setChatsSnapshot(chats);
  }, [chats]);

  useEffect(() => {
    const onResize = () => setIsWideViewport(window.innerWidth >= 1180);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      if (searchHighlightTimerRef.current !== null) {
        window.clearTimeout(searchHighlightTimerRef.current);
        searchHighlightTimerRef.current = null;
      }
    };
  }, []);

  // Global WebView2 Navigation & File-Drop Trap Guard: NEVER let a stray <a> or dropped image navigate Tauri away from Mirage!
  useEffect(() => {
    const onGlobalClickCapture = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      const anchor = target?.closest('a') as HTMLAnchorElement | null;
      if (!anchor) return;
      if (anchor.getAttribute('data-mirage-blob-download') === 'true') return;
      const rawHref = anchor.getAttribute('href') || '';
      if (/^\s*(javascript|data|vbscript):/i.test(rawHref)) {
        e.preventDefault();
        return;
      }
      if (!rawHref || rawHref.startsWith('#') || rawHref.startsWith('blob:')) {
        return;
      }
      e.preventDefault();
      if (anchor.hasAttribute('download') || rawHref.includes('/api/')) {
        const dlName = anchor.getAttribute('download') || undefined;
        void downloadMediaFileSafe(rawHref, dlName);
      } else {
        void openExternalUrl(rawHref);
      }
    };
    const onGlobalAuxClick = (e: MouseEvent) => {
      if (e.button === 1) {
        const target = e.target as HTMLElement | null;
        const anchor = target?.closest('a') as HTMLAnchorElement | null;
        if (anchor) {
          e.preventDefault();
          const rawHref = anchor.getAttribute('href') || '';
          if (rawHref && !rawHref.startsWith('blob:')) {
            void openExternalUrl(rawHref);
          }
        }
      }
    };
    const preventWindowFileNav = (e: DragEvent) => {
      if (e.dataTransfer?.types?.includes('Files')) {
        e.preventDefault();
      }
    };
    window.addEventListener('click', onGlobalClickCapture, true);
    window.addEventListener('auxclick', onGlobalAuxClick, true);
    window.addEventListener('dragover', preventWindowFileNav, false);
    window.addEventListener('drop', preventWindowFileNav, false);

    let unlistenNotifChat: (() => void) | undefined;
    let unlistenCallAction: (() => void) | undefined;
    let unlistenPrepareSleep: (() => void) | undefined;
    let unlistenResumed: (() => void) | undefined;
    let cancelled = false;
    if ('__TAURI_INTERNALS__' in window || '__TAURI__' in window) {
      void import('@tauri-apps/api/event')
        .then(async ({ listen }) => {
          const fn1 = await listen<number>('mirage://open-chat', (ev) => {
            if (!cancelled && !isLockedRef.current && typeof ev.payload === 'number') {
              setSelectedChatId(ev.payload);
              setDockTab('chats');
            }
          });
          const fn2 = await listen<{ call_id_str?: string; action?: string }>('mirage://call-action', (ev) => {
            if (cancelled || isLockedRef.current) return;
            const action = ev.payload?.action;
            const cur = activeCallRef.current;
            if (!cur) return;
            if (ev.payload?.call_id_str && cur.callIdStr && ev.payload.call_id_str !== cur.callIdStr) {
              return;
            }
            if (action === 'accept') {
              handleAcceptIncomingCallRef.current(false);
            } else if (action === 'accept_video') {
              handleAcceptIncomingCallRef.current(true);
            } else if (action === 'decline') {
              handleHangupCallRef.current();
            } else if (action === 'open') {
              setActiveCall((prev) => (prev ? { ...prev, isMinimized: false } : prev));
            }
          });
          const fn3 = await listen('mirage://prepare-sleep', () => {
            if (cancelled) return;
            lastSleepAtRef.current = Date.now();
            void runFullUiRamTrimRef.current(true, false);
          });
          const fn4 = await listen('mirage://resumed', () => {
            if (cancelled) return;
            const sleptMs = Date.now() - (lastSleepAtRef.current || 0);
            lastSleepAtRef.current = 0;
            const client = apiClientRef.current;
            if (client && !isLockedRef.current && sleptMs > 5000) {
              void loadWorkspaceDataRef.current(client);
              const cid = selectedChatIdRef.current;
              if (cid !== null) {
                void loadMessagesRef.current(cid, true);
              }
            }
          });
          return { fn1, fn2, fn3, fn4 };
        })
        .then(({ fn1, fn2, fn3, fn4 }) => {
          if (cancelled) {
            fn1();
            fn2();
            fn3();
            fn4();
          } else {
            unlistenNotifChat = fn1;
            unlistenCallAction = fn2;
            unlistenPrepareSleep = fn3;
            unlistenResumed = fn4;
          }
        })
        .catch(() => {});
    }

    return () => {
      cancelled = true;
      unlistenNotifChat?.();
      unlistenCallAction?.();
      unlistenPrepareSleep?.();
      unlistenResumed?.();
      window.removeEventListener('click', onGlobalClickCapture, true);
      window.removeEventListener('auxclick', onGlobalAuxClick, true);
      window.removeEventListener('dragover', preventWindowFileNav, false);
      window.removeEventListener('drop', preventWindowFileNav, false);
    };
  }, []);

  useEffect(() => {
    return () => {
      for (const timerId of Object.values(typingTimersRef.current)) {
        window.clearTimeout(timerId);
      }
    };
  }, []);

  const teardownCallEngine = useCallback(() => {
    stopIncomingRingtone(ringtoneAudioRef);
    void dismissIncomingCallNotif(activeCallRef.current?.callIdStr);
    if (callEngineRef.current) {
      callEngineRef.current.destroy();
      callEngineRef.current = null;
    }
    setCallLocalStream(null);
    setCallRemoteStream(null);
  }, []);

  const subscribeCallAudioLevel = useCallback((fn: (level: number) => void) => {
    callEngineRef.current?.setAudioLevelListener(fn);
    return () => {
      callEngineRef.current?.setAudioLevelListener(null);
    };
  }, []);

  const handleCallMeterActiveChange = useCallback((active: boolean) => {
    callEngineRef.current?.setMeterActive(active);
  }, []);

  useEffect(() => {
    return () => {
      teardownCallEngine();
    };
  }, [teardownCallEngine]);

  const isCallActive = Boolean(activeCall && activeCall.state !== 'ended');
  useEffect(() => {
    if (
      typeof window === 'undefined' ||
      (!('__TAURI_INTERNALS__' in window) && !('__TAURI__' in window))
    ) {
      return;
    }
    let cancelled = false;
    void import('@tauri-apps/api/core')
      .then(({ invoke }) => {
        if (!cancelled) {
          return invoke('set_call_active', { active: isCallActive });
        }
        return undefined;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [isCallActive]);

  useEffect(() => {
    if (typeof window === 'undefined') return;
    if (
      !('__TAURI_INTERNALS__' in window) &&
      !('__TAURI__' in window)
    ) {
      return;
    }
    return () => {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('set_call_active', { active: false }))
        .catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (
      typeof window === 'undefined' ||
      (!('__TAURI_INTERNALS__' in window) && !('__TAURI__' in window))
    ) {
      return;
    }
    let prevPlaying: boolean | null = null;
    const syncAudio = (playing: boolean) => {
      if (prevPlaying === playing) return;
      prevPlaying = playing;
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('set_audio_playing', { active: playing }))
        .catch(() => {});
    };
    syncAudio(Boolean(globalAudioStore.getState().isPlaying));
    const unsub = globalAudioStore.subscribe((snap) => {
      syncAudio(Boolean(snap.isPlaying));
    });
    return () => {
      unsub();
      if (prevPlaying) {
        void import('@tauri-apps/api/core')
          .then(({ invoke }) => invoke('set_audio_playing', { active: false }))
          .catch(() => {});
      }
    };
  }, []);

  const ensureCallEngine = useCallback(() => {
    if (callEngineRef.current) return callEngineRef.current;
    const engine = new WebRtcCallEngine({
      onLocalStream: (s) => setCallLocalStream(s),
      onRemoteStream: (s) => setCallRemoteStream(s),
      onRemoteVideoActive: (active) =>
        setActiveCall((prev) => (prev ? { ...prev, remoteVideoActive: active } : null)),
      onMediaStatus: (label) =>
        setActiveCall((prev) => (prev ? { ...prev, mediaStateLabel: label } : null)),
      onSendSignaling: (b64) => {
        const cur = activeCallRef.current;
        const cli = apiClientRef.current;
        if (cur?.callIdStr && cli) {
          void cli.sendCallSignaling(cur.callIdStr, b64).catch((err) => {
            console.warn('[MirageCall] sendCallSignaling failed:', err);
            cli.logCallDiag(`sendCallSignaling ERR: ${String(err)}`);
          });
        }
      },
      onDiagLog: (line) => {
        apiClientRef.current?.logCallDiag(line);
      },
    });
    callEngineRef.current = engine;
    return engine;
  }, []);

  useEffect(() => {
    if (selectedChatId !== null) {
      try {
        localStorage.setItem(LAST_CHAT_STORAGE_KEY, String(selectedChatId));
      } catch {
        // ignore storage errors
      }
    }
  }, [selectedChatId]);

  const scheduleReadReceiptSyncRef = useRef<() => void>(() => {});

  const handleVisibleMaxMessageId = useCallback((chatId: number, maxMessageId: number) => {
    const prev = visibleMaxMsgByChatRef.current[chatId] ?? 0;
    if (maxMessageId > prev) {
      visibleMaxMsgByChatRef.current[chatId] = maxMessageId;
      scheduleReadReceiptSyncRef.current();
    }
  }, []);

  // Honest Ghost Mode read receipts: block ReadHistory and keep unread_count when Ghost Mode is ON;
  // when Ghost Mode is OFF, read only up to the actually visible viewport max_id and commit serverReadMaxMsgRef on ack.
  useEffect(() => {
    if (!apiClient || selectedChatId === null || messages.length === 0) return;
    if (messages[0]?.chat_id !== selectedChatId) return;
    const ghostReadBlocked =
      settings.ghost.ghost_mode_enabled || settings.ghost.hide_read_receipts;
    if (ghostReadBlocked) {
      return;
    }

    const tailId = messages[messages.length - 1]?.message_id ?? 0;
    const reportedVisible = visibleMaxMsgByChatRef.current[selectedChatId] ?? 0;
    const targetMaxId =
      reportedVisible > 0
        ? Math.min(reportedVisible, tailId)
        : !hasMoreNewer
          ? tailId
          : 0;
    if (targetMaxId <= 0) return;

    const key = String(selectedChatId);
    const targetChat = chatsRef.current.find((c) => c.chat_id === selectedChatId);
    if (targetChat && targetChat.unread_count > 0 && targetMaxId >= tailId) {
      const prevMax = locallyReadMaxMsgRef.current[key] ?? 0;
      if (targetMaxId > prevMax) {
        locallyReadMaxMsgRef.current[key] = targetMaxId;
        try {
          localStorage.setItem('mirage_local_read_max_v1', JSON.stringify(locallyReadMaxMsgRef.current));
        } catch {
          // ignore
        }
      }
      setChats((prev) =>
        prev.map((c) => (c.chat_id === selectedChatId ? { ...c, unread_count: 0 } : c))
      );
      void apiClient.markChatReadLocal(selectedChatId).catch(() => {});
    }

    const syncServerRead = () => {
      const g = settingsRef.current.ghost;
      if (g.ghost_mode_enabled || g.hide_read_receipts || !status?.telegram_connected || !isWindowActive()) {
        return;
      }
      const curVisible = visibleMaxMsgByChatRef.current[selectedChatId] ?? targetMaxId;
      const effectiveId = curVisible > 0 ? Math.min(curVisible, tailId) : targetMaxId;
      if (effectiveId <= 0 || effectiveId <= (serverReadMaxMsgRef.current[key] ?? 0)) {
        return;
      }
      if (readReceiptTimerRef.current !== null) {
        window.clearTimeout(readReceiptTimerRef.current);
      }
      const reqChatId = selectedChatId;
      readReceiptTimerRef.current = window.setTimeout(() => {
        readReceiptTimerRef.current = null;
        const gNow = settingsRef.current.ghost;
        if (gNow.ghost_mode_enabled || gNow.hide_read_receipts || !isWindowActive()) return;
        void apiClient
          .markChatRead(reqChatId, effectiveId, false)
          .then((res) => {
            if (res.read_in_telegram) {
              const k = String(reqChatId);
              serverReadMaxMsgRef.current[k] = Math.max(
                serverReadMaxMsgRef.current[k] ?? 0,
                effectiveId
              );
              locallyReadMaxMsgRef.current[k] = Math.max(
                locallyReadMaxMsgRef.current[k] ?? 0,
                effectiveId
              );
              if (effectiveId >= tailId) {
                setChats((prev) =>
                  prev.map((c) => (c.chat_id === reqChatId ? { ...c, unread_count: 0 } : c))
                );
              }
            }
          })
          .catch(() => {
            // Do not advance serverReadMaxMsgRef on failure so next focus/scroll retries
          });
      }, 400);
    };

    scheduleReadReceiptSyncRef.current = syncServerRead;
    syncServerRead();
    const unsubWin = subscribeWindowActivity((active) => {
      if (active) syncServerRead();
    });
    return () => {
      scheduleReadReceiptSyncRef.current = () => {};
      unsubWin();
      if (readReceiptTimerRef.current !== null) {
        window.clearTimeout(readReceiptTimerRef.current);
        readReceiptTimerRef.current = null;
      }
    };
  }, [
    apiClient,
    selectedChatId,
    messages,
    settings.ghost.ghost_mode_enabled,
    settings.ghost.hide_read_receipts,
    status?.telegram_connected,
  ]);

  // Real Telegram Online/Offline status (account.updateStatus) when Ghost Mode (hide_online_status) is OFF
  useEffect(() => {
    if (!apiClient || !status?.telegram_connected) return;
    const hideOnline = settings.ghost.ghost_mode_enabled || settings.ghost.hide_online_status;
    if (hideOnline) {
      void apiClient.setOnlineStatus(false).catch(() => {});
      return;
    }
    const syncPresence = () => {
      const g = settingsRef.current.ghost;
      if (g.ghost_mode_enabled || g.hide_online_status) return;
      void apiClient.setOnlineStatus(isWindowActive()).catch(() => {});
    };
    syncPresence();
    const unsub = subscribeWindowActivity(syncPresence);
    const heartbeat = window.setInterval(() => {
      const g = settingsRef.current.ghost;
      if (isWindowActive() && !g.ghost_mode_enabled && !g.hide_online_status) {
        void apiClient.setOnlineStatus(true).catch(() => {});
      }
    }, 120_000);
    return () => {
      unsub();
      window.clearInterval(heartbeat);
    };
  }, [
    apiClient,
    status?.telegram_connected,
    settings.ghost.ghost_mode_enabled,
    settings.ghost.hide_online_status,
  ]);

  const handleDraftChange = useCallback((chatId: number, text: string) => {
    setDraftForChat(chatId, text);
  }, []);

  const handleStartCall = useCallback(
    async (peerId: number, peerTitle: string, isVideo = false) => {
      const cli = apiClientRef.current;
      if (!cli) {
        showToast('Нет подключения к Telegram для звонка', 'danger');
        return;
      }
      teardownCallEngine();
      const peerChat = chatsRef.current.find((c) => c.chat_id === peerId);
      const avatarUrl = cli.getChatAvatarUrl(
        peerId,
        peerChat?.photo_id_str ?? peerChat?.photo_id,
        'big'
      );
      setActiveCall({
        callIdStr: null,
        accessHashStr: null,
        peerId,
        peerTitle,
        peerAvatarUrl: avatarUrl,
        peerStrippedThumb: peerChat?.avatar_stripped_thumb ?? null,
        isOutgoing: true,
        isVideo,
        state: 'requesting',
        startedAt: Date.now(),
        isMuted: false,
        isCameraOn: isVideo,
        isScreenSharing: false,
        isMinimized: false,
        rnnoiseLevel: settings.audio.rnnoise_level,
        keyEmojis: null,
        remoteVideoActive: false,
        mediaStateLabel: isVideo ? 'HD Видео · DH-2048' : 'HD Opus · DH-2048',
      });

      const engine = ensureCallEngine();
      engine.startTone('dial');
      void engine.prepareLocalMedia(
        isVideo,
        settings.audio.rnnoise_level,
        settings.advanced.preferred_mic_id
      );

      try {
        const session = await cli.startCall(peerId, isVideo);
        setActiveCall((prev) =>
          prev
            ? {
                ...prev,
                callIdStr: session.call_id_str,
                accessHashStr: session.access_hash_str,
                state:
                  session.state === 'ringing'
                    ? 'ringing'
                    : session.state === 'active'
                      ? 'active'
                      : 'waiting',
                isVideo: session.is_video || isVideo,
                keyEmojis: session.key_emojis ?? prev.keyEmojis,
                connections: session.connections,
                p2pAllowed: session.p2p_allowed,
              }
            : null
        );
      } catch (e) {
        teardownCallEngine();
        setActiveCall(null);
        showToast(
          e instanceof Error ? `Звонок не удался: ${e.message}` : 'Не удалось начать звонок',
          'danger'
        );
      }
    },
    [
      ensureCallEngine,
      settings.advanced.preferred_mic_id,
      settings.audio.rnnoise_level,
      showToast,
      teardownCallEngine,
    ]
  );

  const handleAcceptIncomingCall = useCallback(
    async (withVideo: boolean) => {
      const cur = activeCallRef.current;
      const cli = apiClientRef.current;
      if (!cur?.callIdStr || !cli) return;
      stopIncomingRingtone(ringtoneAudioRef);
      void dismissIncomingCallNotif(cur.callIdStr);
      const engine = ensureCallEngine();
      engine.stopTone();
      setActiveCall((prev) =>
        prev
          ? {
              ...prev,
              state: 'connecting',
              isVideo: withVideo || prev.isVideo,
              isCameraOn: withVideo,
            }
          : null
      );
      await engine.prepareLocalMedia(
        withVideo,
        cur.rnnoiseLevel,
        settings.advanced.preferred_mic_id
      );
      try {
        await cli.acceptCall(cur.callIdStr, withVideo);
      } catch (e) {
        teardownCallEngine();
        setActiveCall(null);
        showToast(
          e instanceof Error ? `Не удалось принять звонок: ${e.message}` : 'Ошибка приёма звонка',
          'danger'
        );
      }
    },
    [ensureCallEngine, settings.advanced.preferred_mic_id, showToast, teardownCallEngine]
  );

  const handleHangupCall = useCallback(() => {
    const cur = activeCallRef.current;
    const cli = apiClientRef.current;
    stopIncomingRingtone(ringtoneAudioRef);
    void dismissIncomingCallNotif(cur?.callIdStr);
    if (cur?.callIdStr && cli) {
      const dur =
        cur.state === 'active' ? Math.max(1, Math.floor((Date.now() - cur.startedAt) / 1000)) : 0;
      const reason = cur.state === 'incoming' ? 'busy' : 'hangup';
      void cli.discardCall(cur.callIdStr, dur, reason, cur.isVideo || cur.isCameraOn).catch(() => {});
    }
    teardownCallEngine();
    setActiveCall(null);
  }, [teardownCallEngine]);

  handleAcceptIncomingCallRef.current = (w: boolean) => {
    void handleAcceptIncomingCall(w);
  };
  handleHangupCallRef.current = handleHangupCall;

  const handleToggleCallMute = useCallback(() => {
    setActiveCall((prev) => {
      if (!prev) return null;
      const nextMuted = !prev.isMuted;
      callEngineRef.current?.setMuted(nextMuted);
      return { ...prev, isMuted: nextMuted };
    });
  }, []);

  const handleToggleCallCamera = useCallback(async () => {
    const cur = activeCallRef.current;
    if (!cur) return;
    const targetOn = !cur.isCameraOn;
    const engine = ensureCallEngine();
    const actualOn = await engine.setCameraEnabled(targetOn);
    setActiveCall((prev) =>
      prev
        ? {
            ...prev,
            isCameraOn: actualOn,
            isVideo: actualOn || prev.isScreenSharing || prev.isVideo,
          }
        : null
    );
  }, [ensureCallEngine]);

  const handleToggleCallScreen = useCallback(async () => {
    const cur = activeCallRef.current;
    if (!cur) return;
    const targetOn = !cur.isScreenSharing;
    const engine = ensureCallEngine();
    const actualOn = await engine.setScreenShareEnabled(targetOn, () => {
      setActiveCall((prev) => (prev ? { ...prev, isScreenSharing: false } : null));
    });
    setActiveCall((prev) =>
      prev ? { ...prev, isScreenSharing: actualOn, isVideo: actualOn || prev.isVideo } : null
    );
  }, [ensureCallEngine]);

  // Bounded LRU cache (up to 100 chats in RAM + persisted recent snapshots for instant zero-shake re-entry)
  const messagesCacheRef = useRef<Map<number, MessageRecord[]>>(readPersistedChatMessages());
  const sessionVisitedChatsRef = useRef<Set<number>>(new Set());
  const lastRefreshAtRef = useRef<Map<number, number>>(new Map());
  const persistCacheTimerRef = useRef<number | null>(null);
  const hasMoreCacheRef = useRef<Map<number, boolean>>(new Map());
  const hasMoreNewerCacheRef = useRef<Map<number, boolean>>(new Map());
  const messagesAbortRef = useRef<AbortController | null>(null);
  const messagesReqIdRef = useRef<number>(0);
  const loadingOlderRef = useRef<boolean>(false);
  const loadingNewerRef = useRef<boolean>(false);
  const saveScrollTimerRef = useRef<number | null>(null);
  const scrollStatesRef = useRef<Record<string, ChatScrollState>>(readAllLocalScrollStates());
  const settingsScrollRef = useRef<HTMLDivElement | null>(null);
  const [pinnedEvent, setPinnedEvent] = useState<{
    chatId: number;
    messageId: number;
    unpinned: boolean;
    tick: number;
  } | null>(null);

  const upsertCacheMessages = useCallback((chatId: number, msgs: MessageRecord[]) => {
    const cache = messagesCacheRef.current;
    const bounded = msgs.length > 90 ? msgs.slice(-90) : msgs;
    cache.delete(chatId);
    cache.set(chatId, bounded);
    while (cache.size > 8) {
      const oldestKey = cache.keys().next().value;
      if (oldestKey === undefined) break;
      cache.delete(oldestKey);
    }
    msgCacheDirtyRef.current = true;
    if (!isWindowActive()) {
      return;
    }
    if (persistCacheTimerRef.current !== null) {
      window.clearTimeout(persistCacheTimerRef.current);
    }
    persistCacheTimerRef.current = window.setTimeout(() => {
      persistCacheTimerRef.current = null;
      if (!msgCacheDirtyRef.current) return;
      msgCacheDirtyRef.current = false;
      const runSave = () => persistRecentChatMessages(messagesCacheRef.current);
      if ('requestIdleCallback' in window) {
        (window as unknown as { requestIdleCallback: (cb: () => void) => void }).requestIdleCallback(runSave);
      } else {
        runSave();
      }
    }, 15000);
  }, []);

  useEffect(() => {
    const flushMsgCache = () => {
      if (msgCacheDirtyRef.current) {
        msgCacheDirtyRef.current = false;
        persistRecentChatMessages(messagesCacheRef.current, true);
      }
      flushLocalScrollStatesNow();
      flushDraftsStorageNow();
      flushScrollDiagNow();
    };
    const onVis = () => {
      if (document.visibilityState === 'hidden') flushMsgCache();
    };
    window.addEventListener('beforeunload', flushMsgCache);
    document.addEventListener('visibilitychange', onVis);
    return () => {
      window.removeEventListener('beforeunload', flushMsgCache);
      document.removeEventListener('visibilitychange', onVis);
    };
  }, []);

  useEffect(() => {
    document.documentElement.setAttribute('data-accent', currentAccent);
  }, [currentAccent]);

  const handleAccentChange = (accent: string) => {
    setCurrentAccent(accent);
    document.documentElement.setAttribute('data-accent', accent);
    localStorage.setItem('mirage_accent_v2', accent);
  };

  const handleWallpaperChange = (preset: string, customUrl?: string | null) => {
    setWallpaperPreset(preset);
    localStorage.setItem('mirage_wallpaper', preset);
    if (customUrl !== undefined) {
      setCustomWallpaperUrl(customUrl);
      if (customUrl) {
        localStorage.setItem('mirage_wallpaper_custom', customUrl);
      } else {
        localStorage.removeItem('mirage_wallpaper_custom');
      }
    }
  };

  const applyThemeCss = useCallback((theme: LiquidGlassConfig, reducedMotion = false) => {
    const themeDef = findThemeById(theme.theme_mode || 'oled');
    applyCustomThemeTokens(themeDef);

    const rootEl = document.documentElement;
    const root = rootEl.style;
    root.setProperty('--font-ios', resolveFontStack(theme.font_family));
    const wpBlurPx = Math.max(0, Math.min(36, Number(theme.wallpaper_blur ?? 0)));
    const wpDimVal = Math.max(0, Math.min(0.88, Number(theme.wallpaper_dim ?? 0.35)));
    root.setProperty('--wp-blur', `${wpBlurPx}px`);
    root.setProperty('--wp-filter', wpBlurPx > 0 ? `blur(${wpBlurPx}px)` : 'none');
    root.setProperty('--wp-dim', String(wpDimVal));
    root.setProperty('--bubble-radius', `${theme.bubble_radius ?? 15}px`);
    const av = theme.avatar_radius ?? 50;
    root.setProperty('--avatar-radius', av >= 50 ? '9999px' : `${av}%`);
    const scalePct = Math.max(85, Math.min(125, Number(theme.ui_scale_percent ?? 100)));
    root.setProperty('--ui-scale', String(scalePct / 100));
    if (lastZoomSentRef.current !== scalePct) {
      lastZoomSentRef.current = scalePct;
      const isTauri =
        typeof window !== 'undefined' &&
        ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
      if (isTauri) {
        void import('@tauri-apps/api/core')
          .then(({ invoke }) => invoke('set_ui_zoom', { scalePercent: scalePct }))
          .catch(() => {});
      }
    }

    rootEl.removeAttribute('data-glass');
    rootEl.classList.toggle('reduced-motion', reducedMotion);
    try {
      localStorage.setItem('mirage_theme_mode', theme.theme_mode || 'oled');
      localStorage.setItem('mirage_color_scheme', themeDef.colorScheme || 'dark');
    } catch {
      // ignore storage errors
    }
  }, []);

  // Official Telegram semantics: count unread chats in main list (never raw message sum!)
  const unreadTotal = useMemo(
    () => chats.filter((c) => !c.is_archived && c.unread_count > 0).length,
    [chats]
  );

  const tryLoadIcons = async (dirPath: string): Promise<number> => {
    const isTauri =
      typeof window !== 'undefined' &&
      ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
    if (!isTauri || !dirPath.trim()) return 0;
    const { invoke } = await import('@tauri-apps/api/core');
    const icons = await invoke<Record<string, string>>('load_custom_icons', { dirPath });
    setCustomIcons(icons);
    return Object.keys(icons).length;
  };

  const accountEpochRef = useRef(0);

  const syncTauriLocked = useCallback((locked: boolean) => {
    const isTauri =
      typeof window !== 'undefined' &&
      ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
    if (isTauri) {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('set_ui_locked_state', { locked }))
        .catch(() => {});
    }
  }, []);

  const loadWorkspaceData = useCallback(async (client: MirageApiClient) => {
    const epoch = accountEpochRef.current;
    try {
      const lockInfo = await client.getLockStatus();
      if (epoch !== accountEpochRef.current) return;
      setLockStatus(lockInfo);
      syncTauriLocked(Boolean(lockInfo.passcode_enabled && lockInfo.locked));
      setPasscodeCacheBlocked(Boolean(lockInfo.passcode_enabled));
      if (lockInfo.passcode_enabled) {
        clearDraftsMemoryAndStorage();
        clearPeerSwrStorageAndMemory();
        try {
          localStorage.removeItem(RECENT_MSGS_STORAGE_KEY);
        } catch {
          // ignore
        }
      }
      if (lockInfo.passcode_enabled && lockInfo.locked) {
        messagesCacheRef.current.clear();
        pendingBgChatsRef.current.clear();
        pendingBgMessagesRef.current = [];
        setChats([]);
        setMessages([]);
        setProfile(null);
        setShowcaseData(null);
        setFolders([]);
        setInspectorTarget(null);
        clearAllTypingLabels();
        clearAllUploadProgress();
        return;
      }
    } catch {
      // ignore lock probe failure, proceed cautiously
    }

    const [profRes, chatsRes, accsRes, fldsRes, lockRes, settingsRes] = await Promise.allSettled([
      client.getProfile(),
      client.listChats(1500),
      client.listAccounts(),
      client.listFolders(),
      client.getLockStatus(),
      client.getSettings(),
    ]);
    if (epoch !== accountEpochRef.current) return;

    if (settingsRes.status === 'fulfilled') {
      setSettings(settingsRes.value);
      applyThemeCss(
        settingsRes.value.theme,
        settingsRes.value.advanced.power_saving_disable_animations
      );
    }
    if (profRes.status === 'fulfilled') setProfile(profRes.value);
    if (chatsRes.status === 'fulfilled') {
      const sorted = [...chatsRes.value].sort(
        (a, b) => Number(Boolean(b.is_pinned)) - Number(Boolean(a.is_pinned)) || b.updated_at - a.updated_at
      );
      setChats(sorted);
      if (sorted.length > 0 && selectedChatIdRef.current === null) {
        let initialChatId: number | null = null;
        try {
          const savedRaw = localStorage.getItem(LAST_CHAT_STORAGE_KEY);
          if (savedRaw) {
            const parsed = Number(savedRaw);
            if (Number.isFinite(parsed) && sorted.some((c) => c.chat_id === parsed)) {
              initialChatId = parsed;
            }
          }
        } catch {
          // ignore
        }
        const firstActive = sorted.find((c) => !c.is_archived) || sorted[0];
        setSelectedChatId(initialChatId ?? firstActive.chat_id);
      }

      // Warm RAM message cache from local SQLite for top 2 active chats so switching chats is 0ms!
      const topToSeed = sorted.filter((c) => !c.is_archived).slice(0, 2);
      for (const ch of topToSeed) {
        if (!messagesCacheRef.current.has(ch.chat_id)) {
          void client
            .listMessages(ch.chat_id, 50, 0, undefined, false)
            .then((rows) => {
              if (epoch !== accountEpochRef.current) return;
              if (rows.length > 0 && !messagesCacheRef.current.has(ch.chat_id)) {
                const ordered = [...rows].sort(
                  (a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id
                );
                upsertCacheMessages(ch.chat_id, ordered);
              }
            })
            .catch(() => {});
        }
      }
    }
    if (accsRes.status === 'fulfilled') {
      setAccounts(accsRes.value);
      setActiveAccount(accsRes.value.find((a) => a.is_active) || accsRes.value[0] || null);
    }
    if (fldsRes.status === 'fulfilled') setFolders(fldsRes.value);
    if (lockRes.status === 'fulfilled') {
      setLockStatus(lockRes.value);
      setPasscodeCacheBlocked(Boolean(lockRes.value.passcode_enabled));
    }

    void client
      .getProfileShowcase()
      .then(setShowcaseData)
      .catch(() => {});
    void client
      .getAvailableReactions()
      .then((res) => {
        if (res?.reactions?.length) {
          setAvailableReactions(res.reactions);
        }
      })
      .catch(() => {});
  }, []);

  const connectRetryAttemptRef = useRef(0);

  const connect = useCallback(async (opts?: { silent?: boolean }) => {
    const silent = Boolean(opts?.silent);
    if (!silent) {
      setIsConnecting(true);
      setConnError(null);
    }
    try {
      const conn = await resolveIpcConnection();
      if (!conn) throw new Error('Файл mirage_ipc.json не найден');

      const client = new MirageApiClient(conn);
      const st = await client.getStatus();
      setStatus(st);

      try {
        const setts = normalizeMirageSettings(await client.getSettings());
        setSettings(setts);
        applyThemeCss(setts.theme, setts.advanced.power_saving_disable_animations);
        if (setts.theme.custom_icons_dir) {
          void tryLoadIcons(setts.theme.custom_icons_dir).catch(() => {});
        }
      } catch {
        applyThemeCss(DEFAULT_SETTINGS.theme, false);
      }

      if (!st.needs_auth) {
        await loadWorkspaceData(client);
      }
      connectRetryAttemptRef.current = 0;
      setConnError(null);
      setApiClient(client);
    } catch (e) {
      setConnError(e instanceof Error ? e.message : String(e));
      setApiClient(null);
    } finally {
      if (!silent) {
        setIsConnecting(false);
      }
    }
  }, [applyThemeCss, loadWorkspaceData]);

  useEffect(() => {
    void connect();
  }, [connect]);

  // Exponential backoff retry while tg-daemon warms up on cold launch (no error flicker)
  useEffect(() => {
    if (apiClient || isConnecting) return;
    const attempt = connectRetryAttemptRef.current;
    const delayMs = Math.min(4000, 500 * Math.pow(2, Math.min(attempt, 3)));
    const t = window.setTimeout(() => {
      connectRetryAttemptRef.current = attempt + 1;
      void connect({ silent: attempt > 0 });
    }, delayMs);
    return () => window.clearTimeout(t);
  }, [apiClient, isConnecting, connect]);

  const reactionsEqual = (
    r1?: MessageRecord['reactions'],
    r2?: MessageRecord['reactions']
  ): boolean => {
    const a = r1 || [];
    const b = r2 || [];
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
      if (
        a[i].emoji !== b[i].emoji ||
        a[i].custom_emoji_id !== b[i].custom_emoji_id ||
        (a[i].custom_emoji_id_str ?? null) !== (b[i].custom_emoji_id_str ?? null) ||
        a[i].count !== b[i].count ||
        a[i].chosen !== b[i].chosen
      ) {
        return false;
      }
    }
    return true;
  };

  const messagesEquivalent = (a: MessageRecord[], b: MessageRecord[]): boolean => {
    if (a === b) return true;
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
      const m1 = a[i];
      const m2 = b[i];
      if (
        m1.message_id !== m2.message_id ||
        m1.text !== m2.text ||
        m1.edited_at !== m2.edited_at ||
        m1.is_deleted !== m2.is_deleted ||
        m1.has_media !== m2.has_media ||
        m1.media_kind !== m2.media_kind ||
        m1.media_file_name !== m2.media_file_name ||
        m1.document_id_str !== m2.document_id_str ||
        m1.grouped_id_str !== m2.grouped_id_str ||
        m1.views !== m2.views ||
        m1.forwards !== m2.forwards ||
        (m1.entities?.length ?? 0) !== (m2.entities?.length ?? 0) ||
        !reactionsEqual(m1.reactions, m2.reactions)
      ) {
        return false;
      }
    }
    return true;
  };

  const mergeChatMessages = (
    chatId: number,
    prevForSameChat: MessageRecord[],
    incomingRaw: MessageRecord[]
  ): MessageRecord[] => {
    const sortedIncoming = [...incomingRaw].sort(
      (a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id
    );
    const matchesSameChat =
      prevForSameChat.length > 0 && prevForSameChat[0].chat_id === chatId;
    if (!matchesSameChat) {
      return sortedIncoming;
    }

    if (sortedIncoming.length > 0) {
      const firstIncomingId = sortedIncoming[0].message_id;
      const incomingIds = new Set(sortedIncoming.map((m) => m.message_id));
      // Only stitch older messages when the windows actually overlap (prevents gaps & height jumps!)
      const hasContiguousOverlap = prevForSameChat.some((m) => m.message_id >= firstIncomingId);
      const olderPreserved = hasContiguousOverlap
        ? prevForSameChat.filter(
            (m) => m.message_id < firstIncomingId && !incomingIds.has(m.message_id)
          )
        : [];
      if (olderPreserved.length > 0) {
        const combined = [...olderPreserved, ...sortedIncoming].sort(
          (a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id
        );
        return messagesEquivalent(prevForSameChat, combined) ? prevForSameChat : combined;
      }
    }

    return messagesEquivalent(prevForSameChat, sortedIncoming)
      ? prevForSameChat
      : sortedIncoming;
  };

  // Two-stage tail-first message load: 200 latest cached messages from SQLite instantly, silent 60-msg MTProto refresh after
  const loadMessages = useCallback(
    async (
      chatId: number,
      refresh = false,
      signal?: AbortSignal,
      reqId?: number,
      allowRetry = true
    ) => {
      if (!apiClient) return;
      try {
        const limit = refresh ? 60 : 200;
        logScrollDiag('app.loadMessages.start', { chatId, refresh, limit, reqId });
        const msgs = await apiClient.listMessages(chatId, limit, 0, undefined, refresh, signal);
        if (signal?.aborted) {
          logScrollDiag('app.loadMessages.aborted', { chatId, refresh, reqId });
          return;
        }
        if (reqId !== undefined && reqId !== messagesReqIdRef.current) {
          logScrollDiag('app.loadMessages.staleReq', { chatId, refresh, reqId, cur: messagesReqIdRef.current });
          return;
        }
        if (selectedChatIdRef.current !== chatId) return;

        if (hasMoreNewerCacheRef.current.get(chatId)) {
          logScrollDiag('app.loadMessages.skipMidHistory', { chatId, refresh });
          return;
        }
        const knownHasMore = hasMoreCacheRef.current.get(chatId);
        if (knownHasMore !== undefined) {
          setHasMoreOlder(knownHasMore);
        } else {
          setHasMoreOlder(msgs.length > 0);
        }
        setMessages((prev) => {
          const base =
            prev.length > 0 && prev[0].chat_id === chatId
              ? prev
              : messagesCacheRef.current.get(chatId) || [];
          const merged = mergeChatMessages(chatId, base, msgs);
          logScrollDiag('app.loadMessages.done', {
            chatId,
            refresh,
            reqId,
            fetched: msgs.length,
            fetchedFirst: msgs[0]?.message_id ?? null,
            fetchedLast: msgs[msgs.length - 1]?.message_id ?? null,
            prevLen: prev.length,
            prevChat: prev[0]?.chat_id ?? null,
            baseLen: base.length,
            mergedLen: merged.length,
            mergedFirst: merged[0]?.message_id ?? null,
            mergedLast: merged[merged.length - 1]?.message_id ?? null,
            sameRef: merged === prev,
          });
          if (merged === prev && messagesCacheRef.current.has(chatId)) {
            return prev;
          }
          upsertCacheMessages(chatId, merged);
          return merged;
        });
      } catch (e) {
        if ((e as Error)?.name === 'AbortError') return;
        console.error('Failed to load messages:', e);
        if (allowRetry && messagesRef.current.length === 0 && !signal?.aborted) {
          if (
            typeof window !== 'undefined' &&
            ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
          ) {
            void import('@tauri-apps/api/core')
              .then(({ invoke }) => invoke('ensure_daemon_running'))
              .catch(() => {});
          }
          window.setTimeout(() => {
            if (!signal?.aborted && selectedChatIdRef.current === chatId) {
              void loadMessagesRef.current(chatId, refresh, signal, reqId, false);
            }
          }, 1500);
        }
      }
    },
    [apiClient, upsertCacheMessages]
  );
  loadMessagesRef.current = loadMessages;
  loadWorkspaceDataRef.current = loadWorkspaceData;

  const resolveInitialScrollTarget = useCallback((chatId: number): ChatScrollState | null => {
    sessionVisitedChatsRef.current.add(chatId);
    // Restore ONLY genuine v3 mid-history anchors written after explicit user scroll >240px up!
    // Never trust legacy corrupted SQLite scroll_at_bottom rows from older versions.
    const inMem = scrollStatesRef.current[String(chatId)];
    if (inMem && !inMem.at_bottom && inMem.anchor_message_id) {
      return inMem;
    }
    return null;
  }, []);

  useEffect(() => {
    messagesAbortRef.current?.abort();
    const myReqId = ++messagesReqIdRef.current;

    if (selectedChatId === null) {
      messagesAbortRef.current = null;
      setMessages([]);
      setHasMoreNewer(false);
      setActiveScrollState(null);
      return;
    }

    const ac = new AbortController();
    messagesAbortRef.current = ac;
    setHasMoreOlder(hasMoreCacheRef.current.get(selectedChatId) ?? true);
    loadingOlderRef.current = false;
    setLoadingOlder(false);
    loadingNewerRef.current = false;
    setLoadingNewer(false);

    const savedScroll = resolveInitialScrollTarget(selectedChatId);
    setActiveScrollState(savedScroll);
    const cached = messagesCacheRef.current.get(selectedChatId);
    logScrollDiag(
      'app.selectChat',
      {
        chatId: selectedChatId,
        reqId: myReqId,
        savedScroll,
        cachedLen: cached?.length ?? 0,
        cachedFirst: cached?.[0]?.message_id ?? null,
        cachedLast: cached?.[cached.length - 1]?.message_id ?? null,
        hasMoreNewerCached: hasMoreNewerCacheRef.current.get(selectedChatId) ?? null,
      },
      true
    );

    if (savedScroll && !savedScroll.at_bottom && savedScroll.anchor_message_id) {
      const anchorId = savedScroll.anchor_message_id;
      const hasAnchorCached = Boolean(cached && cached.some((m) => m.message_id === anchorId));
      if (hasAnchorCached && cached) {
        const knownNewer = hasMoreNewerCacheRef.current.get(selectedChatId) ?? false;
        setHasMoreNewer(knownNewer);
        upsertCacheMessages(selectedChatId, cached);
        startTransition(() => setMessages(cached));
        if (!knownNewer) {
          void loadMessages(selectedChatId, true, ac.signal, myReqId);
        }
      } else if (apiClient) {
        setMessages([]);
        hasMoreNewerCacheRef.current.set(selectedChatId, true);
        setHasMoreNewer(true);
        void (async () => {
          try {
            const page = await apiClient.listMessagesAround(selectedChatId, anchorId, 80, ac.signal);
            if (ac.signal.aborted || myReqId !== messagesReqIdRef.current || selectedChatIdRef.current !== selectedChatId) {
              return;
            }
            if (page.messages.length > 0) {
              const olderFlag = page.has_more_older ?? page.has_more;
              const newerFlag = Boolean(page.has_more_newer);
              hasMoreCacheRef.current.set(selectedChatId, olderFlag);
              hasMoreNewerCacheRef.current.set(selectedChatId, newerFlag);
              setHasMoreOlder(olderFlag);
              setHasMoreNewer(newerFlag);
              upsertCacheMessages(selectedChatId, page.messages);
              startTransition(() => setMessages(page.messages));
              return;
            }
          } catch (e) {
            if ((e as Error)?.name === 'AbortError') return;
          }
          hasMoreNewerCacheRef.current.set(selectedChatId, false);
          setHasMoreNewer(false);
          await loadMessages(selectedChatId, false, ac.signal, myReqId);
          if (!ac.signal.aborted && myReqId === messagesReqIdRef.current) {
            await loadMessages(selectedChatId, true, ac.signal, myReqId);
          }
        })();
      }
    } else {
      hasMoreNewerCacheRef.current.set(selectedChatId, false);
      setHasMoreNewer(false);
      let netTimer: number | null = null;
      if (cached) {
        upsertCacheMessages(selectedChatId, cached);
        startTransition(() => setMessages(cached));
        const lastRef = lastRefreshAtRef.current.get(selectedChatId) ?? 0;
        const chatMeta = chatsRef.current.find((c) => c.chat_id === selectedChatId);
        const tailMsgId = cached[cached.length - 1]?.message_id ?? 0;
        const cacheStaleVsChat = Boolean(chatMeta?.last_message_id && tailMsgId < chatMeta.last_message_id);
        const hasUpToDateTail = cached.length >= 20 && !cacheStaleVsChat;
        const refreshCooldownMs = hasUpToDateTail ? 60_000 : 15_000;
        if (cacheStaleVsChat) {
          lastRefreshAtRef.current.set(selectedChatId, Date.now());
          netTimer = window.setTimeout(() => {
            if (ac.signal.aborted) return;
            void (async () => {
              await loadMessages(selectedChatId, false, ac.signal, myReqId);
              if (!ac.signal.aborted && myReqId === messagesReqIdRef.current) {
                await loadMessages(selectedChatId, true, ac.signal, myReqId);
              }
            })();
          }, 25);
        } else if (Date.now() - lastRef > refreshCooldownMs) {
          lastRefreshAtRef.current.set(selectedChatId, Date.now());
          void loadMessages(selectedChatId, true, ac.signal, myReqId);
        }
      } else {
        setMessages([]);
        netTimer = window.setTimeout(() => {
          if (ac.signal.aborted) return;
          void (async () => {
            await loadMessages(selectedChatId, false, ac.signal, myReqId);
            if (!ac.signal.aborted && myReqId === messagesReqIdRef.current) {
              lastRefreshAtRef.current.set(selectedChatId, Date.now());
              await loadMessages(selectedChatId, true, ac.signal, myReqId);
            }
          })();
        }, 25);
      }
      return () => {
        if (netTimer !== null) window.clearTimeout(netTimer);
        ac.abort();
      };
    }

    return () => {
      ac.abort();
    };
  }, [selectedChatId, apiClient, loadMessages, upsertCacheMessages, resolveInitialScrollTarget]);

  const handleLoadOlder = useCallback(async () => {
    const curMessages = messagesRef.current;
    if (
      !apiClient ||
      selectedChatId === null ||
      loadingOlderRef.current ||
      curMessages.length === 0
    ) {
      return false;
    }
    const targetChatId = selectedChatId;
    const oldest = curMessages[0];
    const myReqId = messagesReqIdRef.current;
    const sig = messagesAbortRef.current?.signal;
    loadingOlderRef.current = true;
    setLoadingOlder(true);
    try {
      const page = await apiClient.listMessagesBefore(targetChatId, oldest.message_id, 30, sig);
      if (selectedChatIdRef.current !== targetChatId || myReqId !== messagesReqIdRef.current) {
        return false;
      }
      hasMoreCacheRef.current.set(targetChatId, page.has_more);
      setHasMoreOlder(page.has_more);
      if (page.messages.length === 0) {
        return false;
      }
      setMessages((prev) => {
        if (selectedChatIdRef.current !== targetChatId || myReqId !== messagesReqIdRef.current) {
          return prev;
        }
        const existingIds = new Set(prev.map((m) => m.message_id));
        const merged = [
          ...page.messages.filter((m) => !existingIds.has(m.message_id)),
          ...prev,
        ].sort((a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id);
        upsertCacheMessages(targetChatId, merged);
        return merged;
      });
      return true;
    } catch {
      return false;
    } finally {
      loadingOlderRef.current = false;
      setLoadingOlder(false);
    }
  }, [apiClient, selectedChatId, upsertCacheMessages]);

  const handleLoadNewer = useCallback(async () => {
    const curMessages = messagesRef.current;
    if (
      !apiClient ||
      selectedChatId === null ||
      loadingNewerRef.current ||
      curMessages.length === 0
    ) {
      return false;
    }
    const targetChatId = selectedChatId;
    const newest = curMessages[curMessages.length - 1];
    const myReqId = messagesReqIdRef.current;
    const sig = messagesAbortRef.current?.signal;
    loadingNewerRef.current = true;
    setLoadingNewer(true);
    try {
      const page = await apiClient.listMessagesAfter(targetChatId, newest.message_id, 30, sig);
      if (selectedChatIdRef.current !== targetChatId || myReqId !== messagesReqIdRef.current) {
        return false;
      }
      const moreNewer = Boolean(page.has_more_newer);
      hasMoreNewerCacheRef.current.set(targetChatId, moreNewer);
      setHasMoreNewer(moreNewer);
      if (page.messages.length === 0) {
        return false;
      }
      setMessages((prev) => {
        if (selectedChatIdRef.current !== targetChatId || myReqId !== messagesReqIdRef.current) {
          return prev;
        }
        const existingIds = new Set(prev.map((m) => m.message_id));
        const merged = [
          ...prev,
          ...page.messages.filter((m) => !existingIds.has(m.message_id)),
        ].sort((a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id);
        upsertCacheMessages(targetChatId, merged);
        return merged;
      });
      return true;
    } catch {
      return false;
    } finally {
      loadingNewerRef.current = false;
      setLoadingNewer(false);
    }
  }, [apiClient, selectedChatId, upsertCacheMessages]);

  const handleJumpToLatestTail = useCallback(async () => {
    if (!apiClient || selectedChatId === null) return;
    const targetChatId = selectedChatId;
    hasMoreNewerCacheRef.current.set(targetChatId, false);
    setHasMoreNewer(false);
    hasMoreCacheRef.current.set(targetChatId, true);
    setHasMoreOlder(true);
    const myReqId = ++messagesReqIdRef.current;
    try {
      const tail = await apiClient.listMessages(targetChatId, 60, 0, undefined, false);
      if (selectedChatIdRef.current !== targetChatId || myReqId !== messagesReqIdRef.current) return;
      const sorted = [...tail].sort((a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id);
      upsertCacheMessages(targetChatId, sorted);
      setMessages(sorted);
      void loadMessages(targetChatId, true, undefined, myReqId);
    } catch {
      // keep existing view on network glitch
    }
  }, [apiClient, selectedChatId, upsertCacheMessages, loadMessages]);

  const handleJumpToMessage = useCallback(
    async (targetChatId: number, messageId: number): Promise<boolean> => {
      if (!apiClient) return false;
      const myReqId = ++messagesReqIdRef.current;
      try {
        const page = await apiClient.listMessagesAround(targetChatId, messageId, 44);
        if (selectedChatIdRef.current !== targetChatId || myReqId !== messagesReqIdRef.current) {
          return false;
        }
        if (page.messages.length === 0) return false;
        const sorted = [...page.messages].sort(
          (a, b) => a.sent_at - b.sent_at || a.message_id - b.message_id
        );
        const hasTarget = sorted.some((m) => m.message_id === messageId);
        hasMoreCacheRef.current.set(targetChatId, Boolean(page.has_more_older ?? page.has_more));
        setHasMoreOlder(Boolean(page.has_more_older ?? page.has_more));
        hasMoreNewerCacheRef.current.set(targetChatId, Boolean(page.has_more_newer));
        setHasMoreNewer(Boolean(page.has_more_newer));
        upsertCacheMessages(targetChatId, sorted);
        setMessages(sorted);
        return hasTarget;
      } catch {
        return false;
      }
    },
    [apiClient, upsertCacheMessages]
  );

  const handleSaveScrollState = useCallback(
    (state: ChatScrollState, immediate = false) => {
      // Store in RAM ref + localStorage WITHOUT calling setChats() so scrolling causes ZERO re-renders!
      scrollStatesRef.current[String(state.chat_id)] = state;
      writeLocalScrollState(state);
      if (!apiClient) return;
      if (saveScrollTimerRef.current !== null) {
        window.clearTimeout(saveScrollTimerRef.current);
        saveScrollTimerRef.current = null;
      }
      const dispatch = () => {
        void apiClient
          .saveScrollState(state.chat_id, {
            anchor_message_id: state.anchor_message_id,
            anchor_offset_px: state.anchor_offset_px,
            at_bottom: state.at_bottom,
          })
          .catch(() => {});
      };
      if (immediate) {
        dispatch();
      } else {
        saveScrollTimerRef.current = window.setTimeout(dispatch, 320);
      }
    },
    [apiClient]
  );

  const handleMessageUpdated = useCallback(
    (updated: MessageRecord) => {
      const cached = messagesCacheRef.current.get(updated.chat_id);
      if (cached) {
        upsertCacheMessages(
          updated.chat_id,
          cached.map((m) => (m.message_id === updated.message_id ? updated : m))
        );
      }
      if (updated.chat_id === selectedChatIdRef.current) {
        setMessages((prev) => {
          const next = prev.map((m) => (m.message_id === updated.message_id ? updated : m));
          upsertCacheMessages(updated.chat_id, next);
          return next;
        });
      }
    },
    [upsertCacheMessages]
  );

  const handleChatUpdated = useCallback((updatedChat: ChatRecord) => {
    setChats((prev) =>
      prev.map((c) => (c.chat_id === updatedChat.chat_id ? { ...c, ...updatedChat } : c))
    );
  }, []);

  // Subscribe to SSE Events (including live UserStatusUpdated & PeerTyping!)
  useEffect(() => {
    if (!apiClient) return;
    sseConnectedAtRef.current = Math.floor(Date.now() / 1000);

    return apiClient.subscribeEvents((event: DaemonPushEvent) => {
      if (isLockedRef.current && event.type !== 'ConnectionStatusChanged' && event.type !== 'SettingsUpdated') {
        return;
      }
      switch (event.type) {
        case 'ChatUpdated': {
          const incoming = event.payload;
          const ghostReadBlocked =
            settingsRef.current.ghost.ghost_mode_enabled ||
            settingsRef.current.ghost.hide_read_receipts;
          const localMax = locallyReadMaxMsgRef.current[String(incoming.chat_id)] ?? 0;
          const suppressUnread =
            !ghostReadBlocked &&
            (incoming.chat_id === selectedChatIdRef.current ||
              (incoming.last_message_id != null &&
                localMax > 0 &&
                incoming.last_message_id <= localMax));
          const adjusted = suppressUnread ? { ...incoming, unread_count: 0 } : incoming;
          if (!isWindowActive()) {
            const prevIdx = chatsRef.current.findIndex((c) => c.chat_id === adjusted.chat_id);
            const merged =
              prevIdx >= 0 ? { ...chatsRef.current[prevIdx], ...adjusted } : adjusted;
            pendingBgChatsRef.current.set(adjusted.chat_id, merged);
            if (prevIdx >= 0) {
              const nextCopy = [...chatsRef.current];
              nextCopy[prevIdx] = merged;
              chatsRef.current = nextCopy;
            } else {
              chatsRef.current = [merged, ...chatsRef.current];
            }
            break;
          }
          setChats((prev) => {
            const idx = prev.findIndex((c) => c.chat_id === adjusted.chat_id);
            let next: ChatRecord[];
            if (idx >= 0) {
              next = [...prev];
              next[idx] = { ...prev[idx], ...adjusted };
            } else {
              next = [adjusted, ...prev];
            }
            next.sort(
              (a, b) =>
                Number(Boolean(b.is_pinned)) - Number(Boolean(a.is_pinned)) || b.updated_at - a.updated_at
            );
            return next;
          });
          if (selectedChatIdRef.current === null) {
            setSelectedChatId(adjusted.chat_id);
          }
          break;
        }
        case 'NewMessage': {
          const rawMsg = event.payload;
          const savedChatId = profileRef.current?.saved_messages_chat_id;
          const msg =
            savedChatId &&
            !rawMsg.is_outgoing &&
            (rawMsg.chat_id === savedChatId || rawMsg.sender_id === savedChatId)
              ? { ...rawMsg, is_outgoing: true }
              : rawMsg;
          if (!isWindowActive()) {
            if (pendingBgMessagesRef.current.length >= 240) {
              pendingBgMessagesRef.current.shift();
            }
            pendingBgMessagesRef.current.push(msg);
          } else {
            if (typingTimersRef.current[msg.chat_id]) {
              window.clearTimeout(typingTimersRef.current[msg.chat_id]);
              delete typingTimersRef.current[msg.chat_id];
              setTypingLabelForChat(msg.chat_id, null);
            }
            const isPinnedMidHistory = Boolean(hasMoreNewerCacheRef.current.get(msg.chat_id));
            if (!isPinnedMidHistory) {
              const cached = messagesCacheRef.current.get(msg.chat_id);
              if (cached) {
                const nextCached = mergeLiveIncomingMessage(cached, msg);
                if (nextCached !== cached) {
                  upsertCacheMessages(msg.chat_id, nextCached);
                }
              }
              if (msg.chat_id === selectedChatIdRef.current) {
                logScrollDiag('app.sse.NewMessage', {
                  chatId: msg.chat_id,
                  msgId: msg.message_id,
                  sentAt: msg.sent_at,
                });
                setMessages((prev) => {
                  const next = mergeLiveIncomingMessage(prev, msg);
                  if (next === prev) return prev;
                  upsertCacheMessages(msg.chat_id, next);
                  return next;
                });
              }
            }
          }

          // Floating Telegram-style desktop notification popup
          const nowUnix = Math.floor(Date.now() / 1000);
          const targetChat =
            pendingBgChatsRef.current.get(msg.chat_id) ??
            chatsRef.current.find((c) => c.chat_id === msg.chat_id);
          const viewingSameChat =
            isWindowActive() &&
            dockTabRef.current === 'chats' &&
            msg.chat_id === selectedChatIdRef.current;
          const notifKey = `${msg.chat_id}_${msg.message_id}`;
          const allowNotify = shouldNotifyIncomingMessage(
            settingsRef.current.advanced,
            msg.chat_id,
            targetChat,
            profileRef.current?.saved_messages_chat_id ?? null,
            msg.is_outgoing,
            msg.sender_id ?? null
          );
          const isRecentLiveMsg =
            Math.abs(nowUnix - msg.sent_at) <= 600 &&
            msg.sent_at >= sseConnectedAtRef.current - 600;
          if (
            allowNotify &&
            !viewingSameChat &&
            isRecentLiveMsg &&
            !seenNotifIdsRef.current.has(notifKey)
          ) {
            if (seenNotifIdsRef.current.size >= 256) {
              const firstKey = seenNotifIdsRef.current.values().next().value;
              if (firstKey !== undefined) seenNotifIdsRef.current.delete(firstKey);
            }
            seenNotifIdsRef.current.add(notifKey);

            const peerTitle =
              targetChat?.title || msg.sender_name || `Чат #${msg.chat_id}`;
            const curProfile = profileRef.current;
            const selfLabel =
              curProfile?.username || curProfile?.full_name || null;
            const titleStr =
              targetChat?.chat_type === 'private' || !msg.sender_name
                ? selfLabel
                  ? `${peerTitle} → ${selfLabel}`
                  : peerTitle
                : `${msg.sender_name} → ${peerTitle}`;

            const rawText = (msg.text || '').trim();
            let bodyStr = rawText || 'Новое сообщение';
            if (msg.has_media) {
              switch (msg.media_kind) {
                case 'sticker':
                  bodyStr = rawText ? `Стикер ${rawText}` : 'Стикер';
                  break;
                case 'photo':
                  bodyStr = rawText ? `🖼 ${rawText}` : 'Фотография';
                  break;
                case 'video':
                  bodyStr = rawText ? `🎥 ${rawText}` : 'Видео';
                  break;
                case 'gif':
                  bodyStr = rawText ? `GIF · ${rawText}` : 'GIF';
                  break;
                case 'voice':
                  bodyStr = 'Голосовое сообщение';
                  break;
                case 'round_video':
                  bodyStr = 'Видеосообщение';
                  break;
                case 'audio':
                  bodyStr = rawText ? `🎵 ${rawText}` : 'Аудиозапись';
                  break;
                default:
                  bodyStr = rawText ? `📎 ${rawText}` : (msg.media_file_name || 'Файл');
                  break;
              }
            }

            const rawAvatarUrl = apiClient.getChatAvatarUrl(
              msg.chat_id,
              targetChat?.photo_id_str ?? targetChat?.photo_id,
              'small'
            );
            const avatarUrl = rawAvatarUrl ? apiClient.resolveStreamUrl(rawAvatarUrl) : null;

            const nowMs = Date.now();
            if (nowMs - lastNotifSoundAtRef.current >= 600) {
              lastNotifSoundAtRef.current = nowMs;
              void playConfiguredNotificationSound(
                settingsRef.current.advanced,
                apiClient,
                notifAudioRef
              );
            }

            if ('__TAURI_INTERNALS__' in window || '__TAURI__' in window) {
              void import('@tauri-apps/api/core')
                .then(({ invoke }) =>
                  invoke('show_desktop_notification', {
                    item: {
                      id: notifKey,
                      chat_id: msg.chat_id,
                      title: titleStr,
                      body: bodyStr,
                      avatar_url: avatarUrl,
                      initials: null,
                      avatar_seed: msg.chat_id,
                      corner: settingsRef.current.advanced.notification_corner || 'bottom-right',
                      created_at_ms: Date.now(),
                    },
                  })
                )
                .catch(() => {});
            }
          }
          break;
        }
        case 'MessageEdited': {
          const { chat_id, message_id, new_text, edited_at } = event.payload;
          const cached = messagesCacheRef.current.get(chat_id);
          if (cached) {
            upsertCacheMessages(
              chat_id,
              cached.map((m) =>
                m.message_id === message_id ? { ...m, text: new_text, edited_at } : m
              )
            );
          }
          if (chat_id === selectedChatIdRef.current) {
            setMessages((prev) => {
              const next = prev.map((m) =>
                m.message_id === message_id ? { ...m, text: new_text, edited_at } : m
              );
              upsertCacheMessages(chat_id, next);
              return next;
            });
          }
          break;
        }
        case 'MessagesDeleted': {
          const { chat_id, message_ids, deleted_at, hard_delete } = event.payload;
          const idSet = new Set(message_ids);
          const applyDelete = (list: MessageRecord[]): MessageRecord[] | null => {
            let changed = false;
            if (hard_delete) {
              const filtered = list.filter((m) => {
                if (idSet.has(m.message_id)) {
                  changed = true;
                  return false;
                }
                return true;
              });
              return changed ? filtered : null;
            }
            const mapped = list.map((m) => {
              if (idSet.has(m.message_id) && !m.is_deleted) {
                changed = true;
                return { ...m, is_deleted: true, deleted_at };
              }
              return m;
            });
            return changed ? mapped : null;
          };
          if (chat_id !== null) {
            const cached = messagesCacheRef.current.get(chat_id);
            if (cached) {
              const nextCached = applyDelete(cached);
              if (nextCached) upsertCacheMessages(chat_id, nextCached);
            }
          } else {
            // chat_id === null only applies to private/group chats, never channels/supergroups
            const nonChannelIds = new Set(
              chatsRef.current
                .filter((c) => c.chat_type === 'private' || c.chat_type === 'group')
                .map((c) => c.chat_id)
            );
            for (const [cid, cached] of messagesCacheRef.current.entries()) {
              if (!nonChannelIds.has(cid)) continue;
              const nextCached = applyDelete(cached);
              if (nextCached) upsertCacheMessages(cid, nextCached);
            }
          }
          const activeCid = selectedChatIdRef.current;
          const activeChatObj = activeCid !== null ? chatsRef.current.find((c) => c.chat_id === activeCid) : null;
          const appliesToActive =
            chat_id !== null
              ? chat_id === activeCid
              : Boolean(activeChatObj && (activeChatObj.chat_type === 'private' || activeChatObj.chat_type === 'group'));
          if (appliesToActive && activeCid !== null) {
            setMessages((prev) => {
              if (prev.length > 0 && prev[0].chat_id !== activeCid) return prev;
              const next = applyDelete(prev);
              if (!next) return prev;
              upsertCacheMessages(activeCid, next);
              return next;
            });
          }
          break;
        }
        case 'SettingsUpdated': {
          const normalized = normalizeMirageSettings(event.payload);
          if (normalized.theme.theme_mode && normalized.theme.theme_mode !== 'day') {
            lastDarkThemeRef.current = normalized.theme.theme_mode;
          }
          setSettings(normalized);
          applyThemeCss(
            normalized.theme,
            normalized.advanced.power_saving_disable_animations
          );
          void apiClient.getLockStatus().then(setLockStatus).catch(() => {});
          break;
        }
        case 'MessagesContentsRead': {
          const { chat_id, message_ids } = event.payload;
          if (message_ids && message_ids.length > 0) {
            const idSet = new Set(message_ids);
            for (const [cid, list] of messagesCacheRef.current.entries()) {
              if (chat_id != null && cid !== chat_id) continue;
              let changed = false;
              const nextList = list.map((m) => {
                if (m.media_unread && idSet.has(m.message_id)) {
                  changed = true;
                  return { ...m, media_unread: false };
                }
                return m;
              });
              if (changed) {
                messagesCacheRef.current.set(cid, nextList);
              }
            }
            if (chat_id == null || chat_id === selectedChatIdRef.current) {
              setMessages((prev) =>
                prev.map((m) => (m.media_unread && idSet.has(m.message_id) ? { ...m, media_unread: false } : m))
              );
            }
          }
          break;
        }
        case 'AccountSwitched': {
          const switchedId = (event.payload as { id?: string } | undefined)?.id ?? null;
          clearMediaNegativeCache();
          if (switchedId && activeAccountIdRef.current && switchedId !== activeAccountIdRef.current) {
            accountEpochRef.current += 1;
            messagesCacheRef.current.clear();
            hasMoreCacheRef.current.clear();
            hasMoreNewerCacheRef.current.clear();
            lastRefreshAtRef.current.clear();
            locallyReadMaxMsgRef.current = {};
            pendingBgMessagesRef.current = [];
            pendingBgChatsRef.current.clear();
            seenNotifIdsRef.current.clear();
            clearAllTypingLabels();
            clearAllUploadProgress();
            clearDraftsMemoryAndStorage();
            clearPeerSwrStorageAndMemory();
            teardownCallEngine();
            activeCallRef.current = null;
            setActiveCall(null);
            setCallLocalStream(null);
            setCallRemoteStream(null);
            setInspectorTarget(null);
            setInspectorLightbox(null);
            setIsQrModalOpen(false);
            setIsContactsModalOpen(false);
            setIsCallsModalOpen(false);
            setSelectedFolderId(null);
            setShowcaseData(null);
            setSelectedChatId(null);
            setChats([]);
            setMessages([]);
            trimMediaRamCaches(true);
            trimStickerAssetCache();
            trimPatternMaskCache();
            setAvatarRefreshKey((k) => k + 1);
          }
          void loadWorkspaceData(apiClient);
          break;
        }
        case 'ResyncRequired': {
          void loadWorkspaceData(apiClient);
          const activeCid = selectedChatIdRef.current;
          if (activeCid !== null) {
            void loadMessages(activeCid, true);
          }
          break;
        }
        case 'FoldersUpdated': {
          setFolders(event.payload);
          break;
        }
        case 'ConnectionStatusChanged': {
          const connected = Boolean(event.payload?.telegram_connected);
          let reconnected = false;
          setStatus((prev) => {
            if (prev && !prev.telegram_connected && connected) {
              reconnected = true;
            }
            return prev ? { ...prev, telegram_connected: connected } : prev;
          });
          if (reconnected) {
            clearMediaNegativeCache();
            void loadWorkspaceData(apiClient);
            const activeCid = selectedChatIdRef.current;
            if (activeCid !== null) {
              void loadMessages(activeCid, true);
            }
          }
          break;
        }
        case 'AuthStateChanged': {
          const needsAuth = Boolean(event.payload?.needs_auth);
          const hasCreds = Boolean(event.payload?.has_api_credentials);
          setStatus((prev) =>
            prev ? { ...prev, needs_auth: needsAuth, has_api_credentials: hasCreds } : prev
          );
          if (needsAuth) {
            setChats([]);
            setMessages([]);
            setSelectedChatId(null);
            messagesCacheRef.current.clear();
            setProfile(null);
            setDockTab('chats');
            clearMediaNegativeCache();
          } else {
            clearMediaNegativeCache();
            void loadWorkspaceData(apiClient);
          }
          break;
        }
        case 'MessageReactionsUpdated': {
          const { chat_id, message_id, reactions } = event.payload;
          const cached = messagesCacheRef.current.get(chat_id);
          if (cached) {
            upsertCacheMessages(
              chat_id,
              cached.map((m) => (m.message_id === message_id ? { ...m, reactions } : m))
            );
          }
          if (chat_id === selectedChatIdRef.current) {
            setMessages((prev) => {
              const next = prev.map((m) =>
                m.message_id === message_id ? { ...m, reactions } : m
              );
              upsertCacheMessages(chat_id, next);
              return next;
            });
          }
          break;
        }
        case 'MessagePinned': {
          setPinnedEvent({
            chatId: event.payload.chat_id,
            messageId: event.payload.message_id,
            unpinned: event.payload.unpinned,
            tick: Date.now(),
          });
          break;
        }
        case 'PeerPhotoUpdated': {
          const { peer_id, photo_id, photo_id_str, stripped_thumb } = event.payload;
          const nextPhotoStr = photo_id_str ?? (photo_id ? String(photo_id) : null);
          setChats((prev) => {
            const idx = prev.findIndex((c) => c.chat_id === peer_id);
            if (idx === -1) return prev;
            const cur = prev[idx];
            const nextThumb = stripped_thumb ?? cur.avatar_stripped_thumb ?? null;
            if (
              cur.photo_id === photo_id &&
              cur.photo_id_str === nextPhotoStr &&
              (cur.avatar_stripped_thumb ?? null) === nextThumb
            ) {
              return prev;
            }
            const next = prev.slice();
            next[idx] = {
              ...cur,
              photo_id,
              photo_id_str: nextPhotoStr,
              avatar_stripped_thumb: nextThumb,
            };
            return next;
          });
          setProfile((prev) => {
            if (!prev || prev.user_id !== peer_id) return prev;
            const nextThumb = stripped_thumb ?? prev.avatar_stripped_thumb ?? null;
            if (
              prev.photo_id_str === nextPhotoStr &&
              (prev.avatar_stripped_thumb ?? null) === nextThumb
            ) {
              return prev;
            }
            return {
              ...prev,
              photo_id_str: nextPhotoStr,
              avatar_stripped_thumb: nextThumb,
            };
          });
          break;
        }
        case 'UserStatusUpdated': {
          if (!isWindowActive()) break;
          const { user_id, is_online, status_text, was_online_at, online_expires_at } = event.payload;
          setChats((prev) => {
            const idx = prev.findIndex((c) => c.chat_id === user_id);
            if (idx === -1) return prev;
            const cur = prev[idx];
            const nextWas = was_online_at ?? null;
            const nextExp = online_expires_at ?? null;
            if (
              cur.is_online === is_online &&
              cur.last_seen_text === status_text &&
              (cur.status_was_online_at ?? null) === nextWas &&
              (cur.status_online_expires_at ?? null) === nextExp
            ) {
              return prev;
            }
            const next = prev.slice();
            next[idx] = {
              ...cur,
              is_online,
              last_seen_text: status_text,
              status_was_online_at: nextWas,
              status_online_expires_at: nextExp,
            };
            return next;
          });
          break;
        }
        case 'PeerTyping': {
          if (!isWindowActive()) break;
          const { chat_id, sender_name, action_label } = event.payload;
          const act = action_label?.trim() || 'печатает';
          const label = sender_name ? `${sender_name} ${act}` : act;
          setTypingLabelForChat(chat_id, label);
          if (typingTimersRef.current[chat_id]) {
            window.clearTimeout(typingTimersRef.current[chat_id]);
          }
          typingTimersRef.current[chat_id] = window.setTimeout(() => {
            delete typingTimersRef.current[chat_id];
            setTypingLabelForChat(chat_id, null);
          }, 6000);
          break;
        }
        case 'PhoneCallUpdated': {
          const info = event.payload;
          if (info.state === 'discarded') {
            stopIncomingRingtone(ringtoneAudioRef);
            void dismissIncomingCallNotif(info.call_id_str);
            const cur = activeCallRef.current;
            // STRICT: Never spam "Звонок завершён" when there is no active call!
            if (cur && (!cur.callIdStr || cur.callIdStr === info.call_id_str)) {
              teardownCallEngine();
              setActiveCall(null);
              const reasonLabel =
                info.discard_reason === 'busy'
                  ? 'Абонент занят или отклонил звонок'
                  : info.discard_reason === 'missed'
                    ? 'Пропущенный звонок'
                    : 'Звонок завершён';
              showToast(reasonLabel, 'info');
            }
            break;
          }

          if (!info.is_outgoing && info.state === 'ringing') {
            const peerChat = chatsRef.current.find((c) => c.chat_id === info.peer_id);
            const avatarUrl = apiClient.getChatAvatarUrl(
              info.peer_id,
              peerChat?.photo_id_str ?? peerChat?.photo_id,
              'big'
            );
            const engine = ensureCallEngine();
            void startIncomingRingtone(settingsRef.current.advanced, apiClient, ringtoneAudioRef, () =>
              engine.startTone('ring')
            );
            const incomingCall: ActiveCallSession = {
              callIdStr: info.call_id_str,
              accessHashStr: info.access_hash_str,
              peerId: info.peer_id,
              peerTitle: info.peer_title || peerChat?.title || `ID ${info.peer_id}`,
              peerAvatarUrl: avatarUrl,
              peerStrippedThumb: peerChat?.avatar_stripped_thumb ?? null,
              isOutgoing: false,
              isVideo: info.is_video,
              state: 'incoming',
              startedAt: Date.now(),
              isMuted: false,
              isCameraOn: false,
              isScreenSharing: false,
              isMinimized: false,
              rnnoiseLevel: settingsRef.current.audio.rnnoise_level,
              keyEmojis: null,
              connections: info.connections,
              p2pAllowed: info.p2p_allowed,
              remoteVideoActive: info.is_video,
            };
            activeCallRef.current = incomingCall;
            setActiveCall(incomingCall);

            // CS2-safe incoming call overlay card (non-topmost / never steals game focus!)
            if ('__TAURI_INTERNALS__' in window || '__TAURI__' in window) {
              void import('@tauri-apps/api/core')
                .then(({ invoke }) =>
                  invoke('show_desktop_notification', {
                    item: {
                      id: `call_${info.call_id_str}`,
                      chat_id: info.peer_id,
                      title: incomingCall.peerTitle,
                      body: info.is_video ? 'Входящий видеозвонок' : 'Входящий голосовой звонок',
                      avatar_url: avatarUrl,
                      initials: null,
                      avatar_seed: info.peer_id,
                      corner: settingsRef.current.advanced.notification_corner || 'bottom-right',
                      created_at_ms: Date.now(),
                      kind: 'call',
                      call_id_str: info.call_id_str,
                      is_video: info.is_video,
                    },
                  })
                )
                .catch(() => {});
            }
            break;
          }

          setActiveCall((prev) => {
            if (!prev) return prev;
            if (prev.callIdStr && prev.callIdStr !== info.call_id_str) return prev;
            const nextState =
              info.state === 'active'
                ? 'active'
                : info.state === 'accepted'
                  ? 'connecting'
                  : info.state === 'ringing'
                    ? 'ringing'
                    : 'waiting';
            return {
              ...prev,
              callIdStr: info.call_id_str,
              accessHashStr: info.access_hash_str,
              state: nextState,
              startedAt: nextState === 'active' && prev.state !== 'active' ? Date.now() : prev.startedAt,
              isVideo: info.is_video || prev.isVideo,
              keyEmojis: info.key_emojis ?? prev.keyEmojis,
              connections: info.connections.length > 0 ? info.connections : prev.connections,
              p2pAllowed: info.p2p_allowed,
            };
          });

          if (info.state === 'active') {
            stopIncomingRingtone(ringtoneAudioRef);
            void dismissIncomingCallNotif(info.call_id_str);
            if (activeCallRef.current && !activeCallRef.current.callIdStr) {
              activeCallRef.current = {
                ...activeCallRef.current,
                callIdStr: info.call_id_str,
                accessHashStr: info.access_hash_str,
              };
            }
            const engine = ensureCallEngine();
            void engine.connectPeer(info.is_outgoing, info.connections, info.p2p_allowed);
          }
          break;
        }
        case 'PhoneCallSignaling': {
          const cur = activeCallRef.current;
          if (cur && (!cur.callIdStr || cur.callIdStr === event.payload.call_id_str)) {
            void callEngineRef.current?.handleIncomingSignaling(event.payload.data_base64);
          }
          break;
        }
        case 'VoiceTranscriptionUpdated': {
          const { chat_id, message_id, text, pending } = event.payload;
          const trKey = `${chat_id}_${message_id}`;
          if (!pending) {
            const timers = transcriptionFallbackTimersRef.current[trKey];
            if (timers?.refetch) window.clearTimeout(timers.refetch);
            if (timers?.expire) window.clearTimeout(timers.expire);
            delete transcriptionFallbackTimersRef.current[trKey];
          }
          setTranscriptions((prev) => {
            const cur = prev[trKey];
            if (cur && !cur.pending && cur.text && pending && !text) {
              return prev;
            }
            return {
              ...prev,
              [trKey]: {
                text: text || cur?.text || '',
                pending,
                expanded: cur?.expanded ?? true,
                loading: false,
                error: !pending && !text && !cur?.text ? 'Текст не распознан' : null,
              },
            };
          });
          break;
        }
        case 'UploadProgress': {
          upsertUploadProgress(event.payload);
          break;
        }
        case 'MediaSaved': {
          break;
        }
      }
    });
  }, [apiClient, applyThemeCss, loadWorkspaceData, upsertCacheMessages]);

  const runFullUiRamTrim = useCallback(async (aggressive: boolean, manual = false) => {
    const inCall = Boolean(activeCallRef.current && activeCallRef.current.state !== 'ended');
    if (inCall) {
      return null;
    }
    trimMediaRamCaches(aggressive);
    trimStickerAssetCache(aggressive);
    trimPatternMaskCache();
    window.dispatchEvent(new CustomEvent('mirage:ram-trim', { detail: { aggressive } }));
    if (aggressive) {
      const keepId = selectedChatIdRef.current;
      for (const k of Array.from(messagesCacheRef.current.keys())) {
        if (k !== keepId) {
          messagesCacheRef.current.delete(k);
        } else {
          const cur = messagesCacheRef.current.get(k);
          if (cur && cur.length > 60) {
            messagesCacheRef.current.set(k, cur.slice(-60));
          }
        }
      }
      if (
        manual &&
        typeof window !== 'undefined' &&
        ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
      ) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          await invoke('trim_ui_working_set');
        } catch {
          // ignore outside Tauri
        }
      }
      if (manual && apiClientRef.current) {
        return apiClientRef.current.trimRam().catch(() => null);
      }
    }
    return null;
  }, []);
  runFullUiRamTrimRef.current = runFullUiRamTrim;

  // Periodic status poll + background SSE flush (0 wakeups while unfocused / gaming!)
  useEffect(() => {
    if (!apiClient) return;
    let pollTimer: number | null = null;
    let idleTrimTimer: number | null = null;
    let hideTrimTimer: number | null = null;
    let pollInFlight = false;

    const flushBackgroundUpdates = () => {
      if (pendingBgChatsRef.current.size > 0) {
        const queuedChats = new Map(pendingBgChatsRef.current);
        pendingBgChatsRef.current.clear();
        setChats((prev) => {
          const byId = new Map(prev.map((c) => [c.chat_id, c]));
          for (const [cid, patch] of queuedChats.entries()) {
            const cur = byId.get(cid);
            byId.set(cid, cur ? { ...cur, ...patch } : patch);
          }
          const next = Array.from(byId.values());
          next.sort(
            (a, b) =>
              Number(Boolean(b.is_pinned)) - Number(Boolean(a.is_pinned)) ||
              b.updated_at - a.updated_at
          );
          return next;
        });
      }
      if (pendingBgMessagesRef.current.length > 0) {
        const batch = pendingBgMessagesRef.current.splice(0);
        const curSel = selectedChatIdRef.current;
        for (const msg of batch) {
          const isPinnedMidHistory = Boolean(hasMoreNewerCacheRef.current.get(msg.chat_id));
          if (isPinnedMidHistory) continue;
          const cached = messagesCacheRef.current.get(msg.chat_id);
          if (cached) {
            const nextCached = mergeLiveIncomingMessage(cached, msg);
            if (nextCached !== cached) {
              upsertCacheMessages(msg.chat_id, nextCached);
            }
          }
        }
        if (curSel !== null) {
          const forActive = batch.filter(
            (m) => m.chat_id === curSel && !hasMoreNewerCacheRef.current.get(curSel)
          );
          if (forActive.length > 0) {
            setMessages((prev) => {
              let next = prev;
              for (const msg of forActive) {
                next = mergeLiveIncomingMessage(next, msg);
              }
              if (next !== prev) upsertCacheMessages(curSel, next);
              return next;
            });
          }
        }
      }
    };

    const pollStatusOnce = () => {
      if (!isWindowActive() || pollInFlight) return;
      pollInFlight = true;
      apiClient
        .getStatus()
        .then((st) => {
          let reconnected = false;
          setStatus((prev) => {
            if (!prev?.telegram_connected && st.telegram_connected) {
              reconnected = true;
            }
            if (
              prev &&
              prev.telegram_connected === st.telegram_connected &&
              prev.needs_auth === st.needs_auth &&
              prev.has_api_credentials === st.has_api_credentials &&
              prev.ghost_mode_active === st.ghost_mode_active &&
              Math.abs(prev.working_set_bytes - st.working_set_bytes) < 4 * 1024 * 1024
            ) {
              return prev;
            }
            return st;
          });
          if (reconnected) {
            clearMediaNegativeCache();
            void loadWorkspaceData(apiClient);
            const activeCid = selectedChatIdRef.current;
            if (activeCid !== null) {
              void loadMessages(activeCid, true);
            }
          }
        })
        .catch(() => {})
        .finally(() => {
          pollInFlight = false;
        });
    };

    const startActiveTimers = () => {
      if (!isWindowActive()) return;
      if (pollTimer === null) {
        pollTimer = window.setInterval(pollStatusOnce, 15000);
      }
      if (idleTrimTimer === null) {
        idleTrimTimer = window.setInterval(() => {
          const inCall = Boolean(activeCallRef.current && activeCallRef.current.state !== 'ended');
          if (isWindowActive() && !inCall) {
            void runFullUiRamTrim(false, false);
          }
        }, 300 * 1000);
      }
    };

    const stopActiveTimers = () => {
      if (pollTimer !== null) {
        window.clearInterval(pollTimer);
        pollTimer = null;
      }
      if (idleTrimTimer !== null) {
        window.clearInterval(idleTrimTimer);
        idleTrimTimer = null;
      }
    };

    const onActivityChange = (active: boolean) => {
      if (hideTrimTimer !== null) {
        window.clearTimeout(hideTrimTimer);
        hideTrimTimer = null;
      }
      if (!active) {
        stopActiveTimers();
        if (document.hidden) {
          hideTrimTimer = window.setTimeout(() => {
            hideTrimTimer = null;
            const inCall = Boolean(activeCallRef.current && activeCallRef.current.state !== 'ended');
            if (!inCall && document.hidden) {
              void runFullUiRamTrim(false, false);
            }
          }, 15000);
        }
      } else {
        flushBackgroundUpdates();
        startActiveTimers();
        pollStatusOnce();
      }
    };

    if (isWindowActive()) {
      startActiveTimers();
    }
    const unsubActivity = subscribeWindowActivity(onActivityChange);

    return () => {
      stopActiveTimers();
      if (hideTrimTimer !== null) window.clearTimeout(hideTrimTimer);
      unsubActivity();
    };
  }, [apiClient, loadWorkspaceData, runFullUiRamTrim, upsertCacheMessages]);

  // Fast connection status check while offline ("Подключение..." auto-recovers in <=1s)
  useEffect(() => {
    if (!apiClient || status?.telegram_connected) return;
    const checkNow = () => {
      if (!isWindowActive()) return;
      void apiClient
        .getStatus()
        .then((st) => {
          let reconnected = false;
          setStatus((prev) => {
            if (!prev?.telegram_connected && st.telegram_connected) {
              reconnected = true;
            }
            return st;
          });
          if (reconnected) {
            clearMediaNegativeCache();
            void loadWorkspaceData(apiClient);
            const activeCid = selectedChatIdRef.current;
            if (activeCid !== null) {
              void loadMessages(activeCid, true);
            }
          }
        })
        .catch(() => {});
    };
    const t = window.setInterval(checkNow, 800);
    window.addEventListener('online', checkNow);
    return () => {
      window.clearInterval(t);
      window.removeEventListener('online', checkNow);
    };
  }, [apiClient, status?.telegram_connected, loadWorkspaceData, loadMessages]);

  // Global Ctrl+0 / Ctrl+= / Ctrl+- UI zoom hotkeys (saved & applied via native WebView zoom)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (isLockedRef.current) return;
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      if ((e.code === 'KeyK' || e.key.toLowerCase() === 'k') && !e.shiftKey) {
        e.preventDefault();
        const searchInput = document.querySelector<HTMLInputElement>('.td-search-input, input[placeholder*="Поиск"]');
        if (searchInput) {
          searchInput.focus();
          searchInput.select();
        }
        return;
      }
      if ((e.code === 'KeyL' || e.key.toLowerCase() === 'l') && !e.shiftKey && settingsRef.current.privacy.passcode_enabled) {
        e.preventDefault();
        void handleLockCb();
        return;
      }
      let nextScale: number | null = null;
      const curScale = Math.max(
        85,
        Math.min(125, Number(settingsRef.current.theme.ui_scale_percent ?? 100))
      );
      if (e.key === '0') {
        nextScale = 100;
      } else if (e.key === '=' || e.key === '+') {
        nextScale = Math.min(125, curScale + 5);
      } else if (e.key === '-' || e.key === '_') {
        nextScale = Math.max(85, curScale - 5);
      }
      if (nextScale === null || nextScale === curScale) return;
      e.preventDefault();
      const updatedSettings: MirageSettings = {
        ...settingsRef.current,
        theme: { ...settingsRef.current.theme, ui_scale_percent: nextScale },
      };
      setSettings(updatedSettings);
      applyThemeCss(
        updatedSettings.theme,
        updatedSettings.advanced.power_saving_disable_animations
      );
      if (apiClientRef.current) {
        void apiClientRef.current
          .saveSettings(normalizeMirageSettings(updatedSettings))
          .catch(() => {});
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [applyThemeCss]);

  const handleTrimRam = async () => {
    if (!apiClient) return;
    try {
      const res = await runFullUiRamTrim(true, true);
      const st = await apiClient.getStatus();
      setStatus(st);
      const freed = res
        ? Math.max(0, (res.before_bytes - res.after_bytes) / (1024 * 1024))
        : 0;
      showToast(`Память оптимизирована (освобождено ${freed.toFixed(1)} MB)`, 'success');
    } catch {
      showToast('Не удалось очистить рабочий набор ОЗУ', 'danger');
    }
  };

  const handleSaveSettings = async (next: MirageSettings) => {
    if (!apiClient) return;
    const prevMicId = settingsRef.current.advanced.preferred_mic_id;
    const saved = normalizeMirageSettings(await apiClient.saveSettings(normalizeMirageSettings(next)));
    if (saved.theme.theme_mode && saved.theme.theme_mode !== 'day') {
      lastDarkThemeRef.current = saved.theme.theme_mode;
    }
    setSettings(saved);
    applyThemeCss(saved.theme, saved.advanced.power_saving_disable_animations);
    if (callEngineRef.current) {
      void callEngineRef.current.setRnnoiseLevel(saved.audio.rnnoise_level);
      if (saved.advanced.preferred_mic_id !== prevMicId) {
        void callEngineRef.current.switchAudioInput(saved.advanced.preferred_mic_id || 'default');
      }
      setActiveCall((c) => (c ? { ...c, rnnoiseLevel: saved.audio.rnnoise_level } : null));
    }
  };

  const handleQuickToggleThemeMode = async () => {
    const curMode = settings.theme.theme_mode || 'oled';
    const isDayNow = curMode === 'day';
    if (!isDayNow) {
      lastDarkThemeRef.current = curMode;
    }
    const nextMode = isDayNow ? (lastDarkThemeRef.current || 'oled') : 'day';
    const nextSettings: MirageSettings = {
      ...settings,
      theme: { ...settings.theme, theme_mode: nextMode },
    };
    setSettings(nextSettings);
    applyThemeCss(nextSettings.theme, nextSettings.advanced.power_saving_disable_animations);
    if (apiClient) {
      try {
        await apiClient.saveSettings(nextSettings);
      } catch {
        // keep optimistic local theme
      }
    }
    showToast(
      nextMode === 'day' ? 'Включена светлая тема' : 'Включена тёмная тема',
      'info'
    );
  };

  const handleToggleGhostMode = async () => {
    const active =
      settings.ghost.ghost_mode_enabled ||
      settings.ghost.hide_read_receipts ||
      settings.ghost.hide_online_status ||
      settings.ghost.hide_typing ||
      settings.ghost.hide_story_views ||
      settings.ghost.dont_listen_voice;
    const nextState = !active;
    await handleSaveSettings({
      ...settings,
      ghost: {
        ...settings.ghost,
        ghost_mode_enabled: nextState,
        hide_read_receipts: nextState,
        hide_online_status: nextState,
        hide_typing: nextState,
        hide_story_views: nextState,
        dont_listen_voice: nextState,
      },
    });
  };

  const performSwitchAccount = async (id: string) => {
    if (!apiClient) return;
    try {
      accountEpochRef.current += 1;
      if (activeCallRef.current && activeCallRef.current.state !== 'ended') {
        handleHangupCall();
      }
      teardownCallEngine();
      activeCallRef.current = null;
      setActiveCall(null);
      setCallLocalStream(null);
      setCallRemoteStream(null);
      await apiClient.activateAccount(id);
      clearMediaNegativeCache();
      messagesCacheRef.current.clear();
      hasMoreCacheRef.current.clear();
      hasMoreNewerCacheRef.current.clear();
      lastRefreshAtRef.current.clear();
      locallyReadMaxMsgRef.current = {};
      pendingBgMessagesRef.current = [];
      pendingBgChatsRef.current.clear();
      clearAllTypingLabels();
      clearAllUploadProgress();
      clearDraftsMemoryAndStorage();
      clearPeerSwrStorageAndMemory();
      trimMediaRamCaches(true);
      trimStickerAssetCache();
      trimPatternMaskCache();
      setInspectorTarget(null);
      setInspectorLightbox(null);
      setIsQrModalOpen(false);
      setIsContactsModalOpen(false);
      setIsCallsModalOpen(false);
      setSelectedFolderId(null);
      setShowcaseData(null);
      setDockTab('chats');
      setSelectedChatId(null);
      setChats([]);
      setMessages([]);
      setAvatarRefreshKey((k) => k + 1);
      await loadWorkspaceData(apiClient);
      showToast('Аккаунт переключён', 'success');
    } catch {
      showToast('Не удалось переключить аккаунт', 'danger');
    }
  };

  const handleSwitchAccount = async (id: string) => {
    if (!apiClient) return;
    if (activeCallRef.current && activeCallRef.current.state !== 'ended') {
      setConfirmModal({
        title: 'Завершить активный звонок?',
        message: 'Чтобы переключить аккаунт, текущий звонок будет завершён.',
        confirmLabel: 'Завершить и переключить',
        danger: true,
        onConfirm: async () => {
          await performSwitchAccount(id);
        },
      });
      return;
    }
    await performSwitchAccount(id);
  };

  const handleOpenSavedMessages = () => {
    if (profile?.saved_messages_chat_id) {
      setSelectedChatId(profile.saved_messages_chat_id);
      setDockTab('chats');
      setSettingsSection('profile');
    }
  };

  const handleMarkAllRead = async () => {
    if (!apiClient) return;
    try {
      await apiClient.markAllChatsRead();
      setChats((prev) => prev.map((c) => ({ ...c, unread_count: 0 })));
      showToast('Все чаты отмечены прочитанными', 'success');
    } catch {
      showToast('Ошибка отметки прочтения', 'danger');
    }
  };

  const handleForceMarkChatRead = useCallback(
    async (chatId: number) => {
      if (!apiClient) return;
      try {
        const target = chatsRef.current.find((c) => c.chat_id === chatId);
        const maxId = target?.last_message_id ?? undefined;
        const res = await apiClient.markChatRead(chatId, maxId, true);
        if (maxId) {
          serverReadMaxMsgRef.current[String(chatId)] = Math.max(
            serverReadMaxMsgRef.current[String(chatId)] ?? 0,
            maxId
          );
          locallyReadMaxMsgRef.current[String(chatId)] = Math.max(
            locallyReadMaxMsgRef.current[String(chatId)] ?? 0,
            maxId
          );
        }
        setChats((prev) =>
          prev.map((c) => (c.chat_id === chatId ? { ...c, unread_count: 0 } : c))
        );
        showToast(
          res.read_in_telegram
            ? 'Чат помечен прочитанным в Telegram'
            : 'Чат помечен прочитанным локально',
          'success'
        );
      } catch {
        showToast('Не удалось пометить чат прочитанным', 'danger');
      }
    },
    [apiClient, showToast]
  );

  const handleMarkMediaRead = useCallback(
    async (chatId: number, messageId: number) => {
      if (!apiClient) return;
      const g = settingsRef.current.ghost;
      if (g.ghost_mode_enabled || g.dont_listen_voice) {
        return;
      }
      // Optimistically clear unread dot in UI & cache
      setMessages((prev) =>
        prev.map((m) => (m.message_id === messageId ? { ...m, media_unread: false } : m))
      );
      const cached = messagesCacheRef.current.get(chatId);
      if (cached) {
        messagesCacheRef.current.set(
          chatId,
          cached.map((m) => (m.message_id === messageId ? { ...m, media_unread: false } : m))
        );
      }
      try {
        await apiClient.markMessagesContentsRead(chatId, [messageId], false);
      } catch {
        // Ignore transient network errors
      }
    },
    [apiClient]
  );

  const handleMarkMediaReadCb = useCallback(
    (cid: number, mid: number) => {
      void handleMarkMediaRead(cid, mid);
    },
    [handleMarkMediaRead]
  );

  const handleOpenExternalPeer = useCallback(
    (peer: ChatRecord, targetMessageId?: number) => {
      const existing = chatsRef.current.find((c) => c.chat_id === peer.chat_id);
      if (!existing) {
        setPreviewChat({
          ...peer,
          is_member: peer.is_member ?? false,
        });
      } else {
        setPreviewChat(null);
      }
      setSelectedChatId(peer.chat_id);
      setDockTab('chats');
      if (targetMessageId && targetMessageId > 0) {
        setHighlightMessageId(targetMessageId);
        if (searchHighlightTimerRef.current !== null) {
          window.clearTimeout(searchHighlightTimerRef.current);
        }
        searchHighlightTimerRef.current = window.setTimeout(() => {
          searchHighlightTimerRef.current = null;
          setHighlightMessageId(null);
        }, 2600);
      }
    },
    []
  );

  const handleJoinChannel = useCallback(
    async (chat: ChatRecord) => {
      if (!apiClient) return;
      try {
        const joined = await apiClient.joinChannel(chat.chat_id, chat.username);
        const normalized: ChatRecord = { ...joined, is_member: true };
        setChats((prev) => {
          const exists = prev.some((c) => c.chat_id === normalized.chat_id);
          const next = exists
            ? prev.map((c) => (c.chat_id === normalized.chat_id ? { ...c, ...normalized } : c))
            : [normalized, ...prev];
          return next.sort(
            (a, b) =>
              Number(Boolean(b.is_pinned)) - Number(Boolean(a.is_pinned)) ||
              b.updated_at - a.updated_at
          );
        });
        setPreviewChat((prev) => (prev?.chat_id === normalized.chat_id ? null : prev));
        showToast(
          chat.chat_type === 'channel'
            ? `Вы подписались на «${chat.title}»`
            : `Вы присоединились к «${chat.title}»`,
          'success'
        );
      } catch (e) {
        showToast(
          e instanceof Error ? `Не удалось подписаться: ${e.message}` : 'Ошибка подписки',
          'danger'
        );
      }
    },
    [apiClient, showToast]
  );

  const handleArchiveChat = useCallback(
    async (chatId: number, archived: boolean) => {
      if (!apiClient) return;
      try {
        await apiClient.archiveChat(chatId, archived);
        setChats((prev) =>
          prev.map((c) => (c.chat_id === chatId ? { ...c, is_archived: archived } : c))
        );
        showToast(archived ? 'Чат перемещён в архив' : 'Чат возвращён из архива', 'success');
      } catch (e) {
        showToast(
          e instanceof Error ? `Ошибка архивации: ${e.message}` : 'Не удалось изменить архив',
          'danger'
        );
      }
    },
    [apiClient, showToast]
  );

  const handleLeaveChat = useCallback(
    (chatId: number, title: string, isChannel: boolean) => {
      if (!apiClient) return;
      setConfirmModal({
        title: isChannel ? 'Покинуть канал' : 'Покинуть группу',
        message: isChannel
          ? `Вы действительно хотите покинуть канал «${title}»?`
          : `Вы действительно хотите покинуть группу «${title}»?`,
        confirmLabel: 'Покинуть',
        danger: true,
        onConfirm: async () => {
          try {
            await apiClient.leaveChat(chatId);
            setChats((prev) => prev.filter((c) => c.chat_id !== chatId));
            if (selectedChatIdRef.current === chatId) {
              setSelectedChatId(null);
              setInspectorTarget(null);
            }
            showToast(isChannel ? `Вы покинули канал «${title}»` : `Вы покинули группу «${title}»`, 'info');
          } catch (e) {
            showToast(
              e instanceof Error ? `Ошибка выхода: ${e.message}` : 'Не удалось покинуть чат',
              'danger'
            );
          }
        },
      });
    },
    [apiClient, showToast]
  );

  const handleBlockPeer = useCallback(
    (chatId: number, title: string) => {
      if (!apiClient) return;
      setConfirmModal({
        title: 'Заблокировать пользователя',
        message: `Заблокировать «${title}»? Пользователь больше не сможет писать вам и звонить.`,
        confirmLabel: 'Заблокировать',
        danger: true,
        onConfirm: async () => {
          try {
            await apiClient.blockPeer(chatId, true);
            markPeerBlocked(chatId, true);
            showToast(`Пользователь «${title}» заблокирован`, 'info');
          } catch (e) {
            showToast(
              e instanceof Error ? `Ошибка блокировки: ${e.message}` : 'Не удалось заблокировать пользователя',
              'danger'
            );
          }
        },
      });
    },
    [apiClient, showToast]
  );

  const handleOpenPeerProfile = useCallback(
    (userId: number, title?: string | null) => {
      if (profileRef.current && userId === profileRef.current.user_id) {
        setInspectorTarget('self');
        return;
      }
      setInspectorTarget({ userId, title: title || undefined });
    },
    []
  );

  const handleOpenMention = useCallback(async (username: string) => {
    const clean = username.replace(/^@/, '').trim().toLowerCase();
    if (!clean) return;
    const local = chatsRef.current.find((c) => c.username?.toLowerCase() === clean);
    if (local) {
      if (profileRef.current && local.chat_id === profileRef.current.user_id) {
        setInspectorTarget('self');
      } else {
        setInspectorTarget({ userId: local.chat_id, title: local.title });
      }
      return;
    }
    if (apiClientRef.current) {
      try {
        const found = await apiClientRef.current.searchGlobalPeers(clean, 8);
        const exact = found.find((c) => c.username?.toLowerCase() === clean);
        if (exact) {
          setInspectorTarget({ userId: exact.chat_id, title: exact.title });
          return;
        }
      } catch {
        // fallback to external link below
      }
    }
    void openExternalUrl(`https://t.me/${encodeURIComponent(clean)}`);
  }, []);

  const handleSearchSelect = (chatId: number, messageId: number) => {
    setSelectedChatId(chatId);
    setDockTab('chats');
    setHighlightMessageId(messageId);
    if (searchHighlightTimerRef.current !== null) {
      window.clearTimeout(searchHighlightTimerRef.current);
    }
    searchHighlightTimerRef.current = window.setTimeout(() => {
      searchHighlightTimerRef.current = null;
      setHighlightMessageId(null);
    }, 2600);
  };

  const handleUnlock = async (passcode: string) => {
    if (!apiClient) return false;
    const ok = await apiClient.unlock(passcode);
    if (ok) {
      lastUserActivityRef.current = Date.now();
      setLockStatus((p) => ({ ...p, locked: false }));
      await loadWorkspaceData(apiClient);
    }
    return ok;
  };

  const handleLock = useCallback(async () => {
    if (!apiClient) return;
    await apiClient.lock();
    messagesCacheRef.current.clear();
    pendingBgChatsRef.current.clear();
    pendingBgMessagesRef.current = [];
    setChats([]);
    setMessages([]);
    setProfile(null);
    setShowcaseData(null);
    setFolders([]);
    setInspectorTarget(null);
    clearAllTypingLabels();
    clearAllUploadProgress();
    setLockStatus((p) => ({ ...p, locked: true }));
  }, [apiClient]);

  // Auto-lock by inactivity when privacy.auto_lock_minutes > 0
  useEffect(() => {
    const minutes = settings.privacy.auto_lock_minutes ?? 0;
    if (!apiClient || !lockStatus.passcode_enabled || lockStatus.locked || minutes <= 0) {
      return;
    }
    lastUserActivityRef.current = Date.now();
    let lastMoveStamp = 0;
    const markActivity = () => {
      lastUserActivityRef.current = Date.now();
    };
    const markMove = () => {
      const now = Date.now();
      if (now - lastMoveStamp > 2000) {
        lastMoveStamp = now;
        lastUserActivityRef.current = now;
      }
    };
    window.addEventListener('pointerdown', markActivity, { passive: true });
    window.addEventListener('keydown', markActivity, { passive: true });
    window.addEventListener('wheel', markActivity, { passive: true });
    window.addEventListener('mousemove', markMove, { passive: true });
    const timer = window.setInterval(() => {
      const inCall = Boolean(activeCallRef.current && activeCallRef.current.state !== 'ended');
      if (inCall) {
        lastUserActivityRef.current = Date.now();
        return;
      }
      if (Date.now() - lastUserActivityRef.current >= minutes * 60_000) {
        void handleLock();
      }
    }, 15_000);
    return () => {
      window.removeEventListener('pointerdown', markActivity);
      window.removeEventListener('keydown', markActivity);
      window.removeEventListener('wheel', markActivity);
      window.removeEventListener('mousemove', markMove);
      window.clearInterval(timer);
    };
  }, [apiClient, lockStatus.passcode_enabled, lockStatus.locked, settings.privacy.auto_lock_minutes, handleLock]);

  const resolveTrackEntry = useCallback(
    (track: MusicTrack): MusicTrack => {
      if (!apiClient) return track;
      return {
        ...track,
        url: apiClient.resolveStreamUrl(track.url),
        cover_url: track.cover_url ? apiClient.resolveResourceUrl(track.cover_url) : null,
      };
    },
    [apiClient]
  );

  const playResolvedTrack = useCallback(
    (track: MusicTrack, queue?: MusicTrack[]) => {
      if (activeTrack && activeTrack.id === track.id) {
        setPlayerToggleTick((t) => t + 1);
        return;
      }
      const resolved = resolveTrackEntry(track);
      if (queue && queue.length > 0) {
        setTrackQueue(queue.map(resolveTrackEntry));
      } else if (!trackQueue.some((t) => t.id === resolved.id)) {
        setTrackQueue([resolved]);
      }
      setActiveTrack(resolved);
    },
    [activeTrack, resolveTrackEntry, trackQueue]
  );

  const activeQueueIndex = useMemo(
    () => (activeTrack ? trackQueue.findIndex((t) => t.id === activeTrack.id) : -1),
    [activeTrack, trackQueue]
  );

  const handlePrevTrack = useMemo(() => {
    if (activeQueueIndex <= 0) return undefined;
    return () => {
      const target = trackQueue[activeQueueIndex - 1];
      if (target) setActiveTrack(target);
    };
  }, [activeQueueIndex, trackQueue]);

  const handleNextTrack = useMemo(() => {
    if (activeQueueIndex < 0 || activeQueueIndex >= trackQueue.length - 1) return undefined;
    return () => {
      const target = trackQueue[activeQueueIndex + 1];
      if (target) setActiveTrack(target);
    };
  }, [activeQueueIndex, trackQueue]);

  // Mark any voice/round_video track read on Telegram whenever it starts playing in TopMusicPlayer
  // (covers clicks, profile playback, AND auto-advance to next voice/round video in queue!)
  useEffect(() => {
    if (!activeTrack) return;
    if (activeTrack.kind !== 'voice' && activeTrack.kind !== 'round_video') return;
    if (!activeTrack.chat_id || !activeTrack.message_id) return;
    const g = settingsRef.current.ghost;
    if (g.ghost_mode_enabled || g.dont_listen_voice) return;
    // Skip own outgoing voice/round messages
    const isOwn = activeTrack.title === 'Вы';
    if (isOwn) return;
    void handleMarkMediaRead(activeTrack.chat_id, activeTrack.message_id);
  }, [activeTrack, handleMarkMediaRead]);

  const handleBulkMuteChats = useCallback(
    async (muted: boolean) => {
      if (!apiClient) return;
      await apiClient.bulkMuteChats(muted);
      setChats((prev) => prev.map((c) => ({ ...c, is_muted: muted })));
    },
    [apiClient]
  );

  const handleToggleTranscribe = useCallback(
    (chatId: number, messageId: number) => {
      const trKey = `${chatId}_${messageId}`;
      const existing = transcriptionsRef.current[trKey];
      if (existing && !existing.loading) {
        if (!existing.error && existing.text && !existing.pending) {
          setTranscriptions((prev) => ({
            ...prev,
            [trKey]: { ...prev[trKey], expanded: !prev[trKey].expanded },
          }));
          return;
        }
        if (existing.pending && existing.expanded) {
          setTranscriptions((prev) => ({
            ...prev,
            [trKey]: { ...prev[trKey], expanded: false },
          }));
          return;
        }
      }
      if (!apiClient || existing?.loading) return;

      const clearTimers = () => {
        const t = transcriptionFallbackTimersRef.current[trKey];
        if (t?.refetch) window.clearTimeout(t.refetch);
        if (t?.expire) window.clearTimeout(t.expire);
        delete transcriptionFallbackTimersRef.current[trKey];
      };
      clearTimers();

      setTranscriptions((prev) => {
        const keys = Object.keys(prev);
        const base =
          keys.length >= 128
            ? Object.fromEntries(keys.slice(-96).map((k) => [k, prev[k]]))
            : { ...prev };
        base[trKey] = {
          text: prev[trKey]?.text || '',
          pending: prev[trKey]?.pending ?? false,
          expanded: true,
          loading: true,
          error: null,
        };
        return base;
      });

      const scheduleFallback = () => {
        clearTimers();
        const refetch = window.setTimeout(() => {
          void apiClient
            .transcribeVoice(chatId, messageId)
            .then((r) => {
              if (!r.pending) clearTimers();
              setTranscriptions((prev) => {
                const cur = prev[trKey];
                if (cur && !cur.pending && cur.text && r.pending && !r.text) {
                  return prev;
                }
                return {
                  ...prev,
                  [trKey]: {
                    text: r.text || cur?.text || '',
                    pending: r.pending,
                    expanded: cur?.expanded ?? true,
                    loading: false,
                    error: null,
                  },
                };
              });
            })
            .catch(() => {});
        }, 8000);
        const expire = window.setTimeout(() => {
          delete transcriptionFallbackTimersRef.current[trKey];
          setTranscriptions((prev) => {
            const cur = prev[trKey];
            if (!cur || !cur.pending || cur.text) return prev;
            return {
              ...prev,
              [trKey]: {
                ...cur,
                pending: false,
                loading: false,
                error: 'Расшифровка заняла слишком много времени — нажмите снова',
              },
            };
          });
        }, 35000);
        transcriptionFallbackTimersRef.current[trKey] = { refetch, expire };
      };

      void apiClient
        .transcribeVoice(chatId, messageId)
        .then((res) => {
          if (!res.pending) {
            clearTimers();
          } else {
            scheduleFallback();
          }
          setTranscriptions((prev) => {
            const cur = prev[trKey];
            if (cur && !cur.pending && cur.text && res.pending && !res.text) {
              return prev;
            }
            return {
              ...prev,
              [trKey]: {
                text: res.text || cur?.text || '',
                pending: res.pending,
                expanded: true,
                loading: false,
                error: null,
              },
            };
          });
        })
        .catch((err) => {
          clearTimers();
          const msg = err instanceof Error ? err.message : 'Не удалось расшифровать сообщение';
          setTranscriptions((prev) => ({
            ...prev,
            [trKey]: {
              text: prev[trKey]?.text || '',
              pending: false,
              expanded: true,
              loading: false,
              error: msg,
            },
          }));
        });
    },
    [apiClient]
  );

  const selectedChat = useMemo(
    () =>
      chats.find((c) => c.chat_id === selectedChatId) ||
      (previewChat && previewChat.chat_id === selectedChatId ? previewChat : null),
    [chats, selectedChatId, previewChat]
  );

  const inspectedChat = useMemo<ChatRecord | null>(() => {
    if (inspectorTarget === 'self' || inspectorTarget === null) return null;
    if (inspectorTarget === 'chat') return selectedChat;
    const existing = chats.find((c) => c.chat_id === inspectorTarget.userId);
    if (existing) return existing;
    return {
      chat_id: inspectorTarget.userId,
      chat_type: 'private',
      title: inspectorTarget.title || `Пользователь ${inspectorTarget.userId}`,
      username: null,
      last_message_id: null,
      unread_count: 0,
      updated_at: Math.floor(Date.now() / 1000),
      is_pinned: false,
      is_archived: false,
      is_muted: false,
    };
  }, [inspectorTarget, selectedChat, chats]);

  const isGhostActive =
    settings.ghost.ghost_mode_enabled ||
    settings.ghost.hide_read_receipts ||
    settings.ghost.hide_online_status ||
    settings.ghost.hide_typing ||
    settings.ghost.hide_story_views ||
    settings.ghost.dont_listen_voice;
  const isCurrentlyLocked = lockStatus.passcode_enabled && lockStatus.locked;
  const inspectorMode: 'column' | 'modal' =
    inspectorTarget !== 'self' && inspectorTarget !== null && isWideViewport ? 'column' : 'modal';

  const latestActionsRef = useRef({
    handleSwitchAccount,
    handleQuickToggleThemeMode,
    handleToggleGhostMode,
    handleTrimRam,
    handleLock,
    handleMarkAllRead,
    handleArchiveChat,
    handleLeaveChat,
    handleBlockPeer,
    handleSearchSelect,
    handleDraftChange,
    loadMessages,
  });
  latestActionsRef.current = {
    handleSwitchAccount,
    handleQuickToggleThemeMode,
    handleToggleGhostMode,
    handleTrimRam,
    handleLock,
    handleMarkAllRead,
    handleArchiveChat,
    handleLeaveChat,
    handleBlockPeer,
    handleSearchSelect,
    handleDraftChange,
    loadMessages,
  };

  const handleSelectDockTabCb = useCallback((t: 'chats' | 'contacts' | 'calls' | 'settings') => setDockTab(t), []);
  const handleSelectChatCb = useCallback((id: number) => {
    setSelectedChatId(id);
    setDockTab('chats');
  }, []);
  const handleSwitchAccountCb = useCallback((id: string) => {
    void latestActionsRef.current.handleSwitchAccount(id);
  }, []);
  const handleOpenSelfQrCb = useCallback(() => {
    setQrTarget(null);
    setIsQrModalOpen(true);
  }, []);
  const handleOpenSelfInspectorCb = useCallback(() => setInspectorTarget('self'), []);
  const handleCloseInspectorCb = useCallback(() => setInspectorTarget(null), []);
  const handleInspectorAvatarUploadedCb = useCallback((newPhotoId?: string | null) => {
    clearMediaNegativeCache();
    setAvatarRefreshKey((k) => k + 1);
    if (newPhotoId) {
      setProfile((prev) => (prev ? { ...prev, photo_id_str: newPhotoId } : prev));
    }
  }, []);
  const handleInspectorProfileStyleAppliedCb = useCallback(
    (updated: {
      fullName?: string;
      bio?: string | null;
      profileBackdrop?: AccountProfile['profile_backdrop'];
      nameColor?: ProfileShowcaseResponse['name_color'];
      emojiStatusDoc?: string | null;
      username?: string | null;
    }) => {
      setShowcaseData((prev) =>
        prev
          ? {
              ...prev,
              ...(updated.profileBackdrop !== undefined
                ? { profile_backdrop: updated.profileBackdrop }
                : {}),
              ...(updated.nameColor !== undefined ? { name_color: updated.nameColor } : {}),
              ...(updated.bio !== undefined ? { bio: updated.bio } : {}),
            }
          : prev
      );
      setProfile((prev) =>
        prev
          ? {
              ...prev,
              ...(updated.fullName ? { full_name: updated.fullName } : {}),
              ...(updated.bio !== undefined ? { bio: updated.bio } : {}),
              ...(updated.profileBackdrop !== undefined
                ? { profile_backdrop: updated.profileBackdrop }
                : {}),
              ...(updated.emojiStatusDoc !== undefined
                ? { emoji_status_doc_id_str: updated.emojiStatusDoc }
                : {}),
              ...(updated.username !== undefined ? { username: updated.username } : {}),
            }
          : prev
      );
    },
    []
  );
  const handleInspectorGiftVisibilityChangedCb = useCallback(
    (giftId: number, savedToProfile: boolean) => {
      setShowcaseData((prev) =>
        prev
          ? {
              ...prev,
              gifts: prev.gifts.map((g) =>
                g.id === giftId ? { ...g, saved_to_profile: savedToProfile } : g
              ),
            }
          : prev
      );
    },
    []
  );
  const emptyInspectorMessagesRef = useRef<MessageRecord[]>([]);
  const handleOpenChatInspectorCb = useCallback(() => setInspectorTarget('chat'), []);
  const handleToggleChatInspectorCb = useCallback(
    () => setInspectorTarget((prev) => (prev === 'chat' ? null : 'chat')),
    []
  );
  const handleOpenContactsModalCb = useCallback(() => setIsContactsModalOpen(true), []);
  const handleOpenCallsModalCb = useCallback(() => setIsCallsModalOpen(true), []);
  const handleArchiveChatCb = useCallback((cid: number, arch: boolean) => {
    void latestActionsRef.current.handleArchiveChat(cid, arch);
  }, []);
  const handleLeaveChatCb = useCallback((cid: number, title: string, isCh: boolean) => {
    void latestActionsRef.current.handleLeaveChat(cid, title, isCh);
  }, []);
  const handleBlockPeerCb = useCallback((cid: number, title: string) => {
    void latestActionsRef.current.handleBlockPeer(cid, title);
  }, []);
  const handleSelectSettingsSectionCb = useCallback((sec: string) => {
    setSettingsSection(sec as SettingsSectionId);
    setDockTab('settings');
  }, []);
  const handlePlayResolvedTrackCb = useCallback(
    (track: MusicTrack, queue?: MusicTrack[]) => {
      playResolvedTrack(track, queue);
    },
    [playResolvedTrack]
  );

  const handleToggleThemeModeCb = useCallback(() => {
    void latestActionsRef.current.handleQuickToggleThemeMode();
  }, []);
  const handleToggleGhostModeCb = useCallback(() => {
    void latestActionsRef.current.handleToggleGhostMode();
  }, []);
  const handleTrimRamCb = useCallback(() => {
    void latestActionsRef.current.handleTrimRam();
  }, []);
  const handleMarkAllReadCb = useCallback(() => {
    void latestActionsRef.current.handleMarkAllRead();
  }, []);
  const handleClearDraftCb = useCallback((cid: number) => {
    latestActionsRef.current.handleDraftChange(cid, '');
  }, []);
  const handleLockCb = useCallback(() => {
    void latestActionsRef.current.handleLock();
  }, []);
  const handleAccountsChangedCb = useCallback(() => {
    if (!apiClient) return;
    void apiClient.listAccounts().then((accs) => {
      setAccounts(accs);
      setActiveAccount(accs.find((a) => a.is_active) || accs[0] || null);
    });
  }, [apiClient]);
  const handleRefreshChatCb = useCallback(() => {
    if (selectedChatIdRef.current !== null) {
      void latestActionsRef.current.loadMessages(selectedChatIdRef.current);
    }
  }, []);
  const handleNavigateToChatCb = useCallback((chatId: number, messageId?: number) => {
    if (messageId) {
      latestActionsRef.current.handleSearchSelect(chatId, messageId);
    } else {
      setSelectedChatId(chatId);
      setDockTab('chats');
    }
  }, []);
  const handleOpenWallpapersCb = useCallback(() => {
    setSettingsSection('appearance');
    setDockTab('settings');
  }, []);

  return (
    <I18nProvider lang={settings.advanced.ui_language || 'ru'}>
    <div className="ios-app-shell">
      <TitleBar
        status={status}
        unreadTotal={settings.advanced.show_unread_in_title ? unreadTotal : 0}
        onTrimRam={handleTrimRam}
      />

      <ActiveCallBar
        call={activeCall}
        onRestore={() => setActiveCall((c) => (c ? { ...c, isMinimized: false } : null))}
        onToggleMute={handleToggleCallMute}
        onToggleCamera={() => void handleToggleCallCamera()}
        onHangup={handleHangupCall}
      />

      <PanelErrorBoundary panelName="TopMusicPlayer">
        <TopMusicPlayer
          track={activeTrack}
          toggleTick={playerToggleTick}
          onPlaybackStateChange={setPlaybackState}
          onPrev={handlePrevTrack}
          onNext={handleNextTrack}
          onJumpToTrack={(t) => {
            if (t.chat_id && t.message_id) {
              handleSearchSelect(t.chat_id, t.message_id);
            }
          }}
          onClose={() => {
            setActiveTrack(null);
            setTrackQueue([]);
          }}
        />
      </PanelErrorBoundary>

      {!apiClient ? (
        <div className="td-boot-splash td-boot-calm" role="status" aria-label="Запуск Mirage">
          <div className="td-boot-card">
            <div className="td-boot-calm-emblem">M</div>
            <div className="td-boot-title">Mirage</div>
            <div className="td-boot-sub">
              {isConnecting ? t('tb_connecting') : t('conn_lost_title')}
            </div>
            <div className="td-boot-bar">
              <div className="td-boot-bar-fill" />
            </div>
            {connError && !isConnecting && (
              <>
                <div className="td-boot-error">{connError}</div>
                <button
                  type="button"
                  className="td-boot-retry-btn"
                  onClick={() => void connect()}
                >
                  {t('conn_retry')}
                </button>
              </>
            )}
          </div>
        </div>
      ) : isCurrentlyLocked ? (
        <LockScreen onUnlock={handleUnlock} />
      ) : status?.needs_auth ? (
        <AuthScreen
          apiClient={apiClient}
          hasApiCredentials={Boolean(status?.has_api_credentials)}
          initialProxyUrl={settings.network.proxy_url}
          onAuthorized={async () => {
            clearMediaNegativeCache();
            const st = await apiClient.getStatus();
            setStatus(st);
            await loadWorkspaceData(apiClient);
          }}
        />
      ) : (
        <div className="ios-workspace td-workspace-enter">
          <PanelErrorBoundary panelName="IosLeftPane">
          <IosLeftPane
            activeDockTab={dockTab}
            onSelectDockTab={handleSelectDockTabCb}
            chats={chats}
            selectedChatId={selectedChatId}
            onSelectChat={handleSelectChatCb}
            folders={folders}
            selectedFolderId={selectedFolderId}
            onSelectFolder={setSelectedFolderId}
            unreadTotal={unreadTotal}
            activeAccount={activeAccount}
            accounts={accounts}
            onSwitchAccount={handleSwitchAccountCb}
            profile={profile}
            apiClient={apiClient}
            status={status}
            avatarRefreshKey={avatarRefreshKey}
            onOpenQrModal={handleOpenSelfQrCb}
            onOpenInspector={handleOpenSelfInspectorCb}
            onOpenChatInspector={handleOpenChatInspectorCb}
            onOpenSavedMessages={handleOpenSavedMessages}
            onOpenContactsModal={handleOpenContactsModalCb}
            onOpenCallsModal={handleOpenCallsModalCb}
            onStartCall={handleStartCall}
            onChatUpdated={handleChatUpdated}
            onArchiveChat={handleArchiveChatCb}
            onLeaveChat={handleLeaveChatCb}
            onBlockPeer={handleBlockPeerCb}
            onSelectSettingsSection={handleSelectSettingsSectionCb}
            activeSettingsSection={settingsSection}
            currentAccent={currentAccent}
            onAccentChange={handleAccentChange}
            themeMode={settings.theme.theme_mode || 'oled'}
            onToggleThemeMode={handleToggleThemeModeCb}
            ghostModeActive={isGhostActive}
            onToggleGhostMode={handleToggleGhostModeCb}
            onTrimRam={handleTrimRamCb}
            onSearchSelect={handleSearchSelect}
            onLock={lockStatus.passcode_enabled ? handleLockCb : undefined}
            onAccountsChanged={handleAccountsChangedCb}
            onMarkAllRead={handleMarkAllReadCb}
            onForceMarkChatRead={handleForceMarkChatRead}
            onOpenExternalPeer={handleOpenExternalPeer}
            hideAllChatsFolder={settings.theme.hide_all_chats_folder}
            hideFolderBadges={settings.theme.hide_folder_badges}
            showFolderTags={settings.theme.show_folder_tags ?? true}
            onClearDraft={handleClearDraftCb}
            hasProxy={Boolean(settings.network.proxy_url?.trim())}
          />
          </PanelErrorBoundary>

          {dockTab === 'settings' ? (
            <div className="tg-scroll-shell" style={{ flex: 1, height: '100%', minWidth: 0, position: 'relative', display: 'flex' }}>
              <div ref={settingsScrollRef} className="ios-scroll" style={{ flex: 1, height: '100%', padding: '16px 22px' }}>
                <div style={{ maxWidth: 700, margin: '0 auto' }}>
                  <PanelErrorBoundary panelName="SettingsView">
                  <SettingsView
                    settings={settings}
                    onSave={handleSaveSettings}
                    onThemeChangeRealtime={(t) =>
                      applyThemeCss(t, settings.advanced.power_saving_disable_animations)
                    }
                    onApplyCustomIcons={tryLoadIcons}
                    customIcons={customIcons}
                    status={status}
                    onTrimRam={handleTrimRam}
                    onClose={() => setDockTab('chats')}
                    apiClient={apiClient}
                    onOpenSavedMessages={handleOpenSavedMessages}
                    onMarkAllRead={() => void handleMarkAllRead()}
                    folders={folders}
                    onFoldersChange={setFolders}
                    chats={chats}
                    selfChatId={profile?.saved_messages_chat_id ?? null}
                    onBulkMuteChats={handleBulkMuteChats}
                    onPlayTrack={handlePlayResolvedTrackCb}
                    activeSection={settingsSection}
                    onSelectSection={(sec: SettingsSectionId) => setSettingsSection(sec)}
                    currentAccent={currentAccent}
                    onAccentChange={handleAccentChange}
                    wallpaperPreset={wallpaperPreset}
                    customWallpaperUrl={customWallpaperUrl}
                    onWallpaperChange={handleWallpaperChange}
                    onPasscodeChanged={() => {
                      if (!apiClientRef.current) return;
                      void apiClientRef.current.getLockStatus().then((ls) => {
                        setLockStatus(ls);
                        syncTauriLocked(Boolean(ls.passcode_enabled && ls.locked));
                        setPasscodeCacheBlocked(Boolean(ls.passcode_enabled));
                        if (ls.passcode_enabled) {
                          clearDraftsMemoryAndStorage();
                          clearPeerSwrStorageAndMemory();
                          try {
                            localStorage.removeItem(RECENT_MSGS_STORAGE_KEY);
                          } catch {
                            // ignore
                          }
                        }
                      }).catch(() => {});
                    }}
                  />
                  </PanelErrorBoundary>
                </div>
              </div>
              <CustomScrollbar scrollRef={settingsScrollRef} variant="list" contentVersion={settingsSection} />
            </div>
          ) : (
            <>
              <PanelErrorBoundary panelName="ChatView" resetKey={selectedChatId}>
                <ChatView
                  chat={selectedChat}
                isSavedMessages={Boolean(
                  selectedChat && profile && selectedChat.chat_id === profile.saved_messages_chat_id
                )}
                telegramConnected={Boolean(status?.telegram_connected)}
                messages={messages}
                apiClient={apiClient}
                availableReactions={availableReactions}
                customIcons={customIcons}
                highlightMessageId={highlightMessageId}
                pinnedEvent={pinnedEvent}
                onMessageUpdated={handleMessageUpdated}
                onChatUpdated={handleChatUpdated}
                onRefresh={handleRefreshChatCb}
                onLoadOlder={handleLoadOlder}
                hasMoreOlder={hasMoreOlder}
                loadingOlder={loadingOlder}
                onLoadNewer={handleLoadNewer}
                hasMoreNewer={hasMoreNewer}
                loadingNewer={loadingNewer}
                onJumpToLatestTail={handleJumpToLatestTail}
                onJumpToMessage={handleJumpToMessage}
                savedScrollState={activeScrollState}
                onSaveScrollState={handleSaveScrollState}
                onNavigateToChat={handleNavigateToChatCb}
                avatarRefreshKey={avatarRefreshKey}
                searchTriggerTick={chatSearchTick}
                settings={settings}
                wallpaperPreset={wallpaperPreset}
                customWallpaperUrl={customWallpaperUrl}
                onGlobalWallpaperChange={handleWallpaperChange}
                onPlayTrack={handlePlayResolvedTrackCb}
                transcriptions={transcriptions}
                onToggleTranscribe={handleToggleTranscribe}
                isInspectorOpen={isInspectorOpen && inspectorTarget === 'chat'}
                onOpenInspector={handleToggleChatInspectorCb}
                onOpenPeerProfile={handleOpenPeerProfile}
                onOpenMention={handleOpenMention}
                onOpenWallpapers={handleOpenWallpapersCb}
                onLeaveChat={handleLeaveChatCb}
                onBlockPeer={handleBlockPeerCb}
                onStartCall={handleStartCall}
                onVisibleMaxMessageId={handleVisibleMaxMessageId}
                onMarkMediaRead={handleMarkMediaReadCb}
                onJoinChannel={handleJoinChannel}
                isSelfPremium={Boolean(profile?.is_premium)}
                selfNameColor={showcaseData?.name_color ?? null}
                selfUserId={profile?.user_id ?? null}
                selfFullName={profile?.full_name ?? null}
                onOpenSelfProfile={handleOpenSelfInspectorCb}
              />
              </PanelErrorBoundary>

              {inspectorTarget !== null && (
                <PanelErrorBoundary
                  panelName="ProfileInspector"
                  resetKey={`${inspectorMode}_${
                    inspectorTarget === 'self'
                      ? 'self'
                      : inspectorTarget === 'chat'
                        ? (selectedChatId ?? 'self')
                        : `peer_${inspectorTarget.userId}`
                  }`}
                >
                <ProfileInspector
                  key={`${inspectorMode}_${
                    inspectorTarget === 'self'
                      ? 'self'
                      : inspectorTarget === 'chat'
                        ? (selectedChatId ?? 'self')
                        : `peer_${inspectorTarget.userId}`
                  }`}
                  chat={inspectedChat}
                  profile={profile}
                  profileMusic={showcaseData?.profile_music}
                  profileBio={showcaseData?.bio ?? profile?.bio ?? null}
                  profileBackdrop={showcaseData?.profile_backdrop ?? profile?.profile_backdrop ?? null}
                  nameColor={
                    inspectorTarget === 'self' && !profile?.is_premium
                      ? null
                      : (showcaseData?.name_color ?? null)
                  }
                  gifts={showcaseData?.gifts}
                  messages={
                    inspectorTarget === 'chat' ||
                    (typeof inspectorTarget === 'object' && inspectorTarget.userId === selectedChatId)
                      ? messages
                      : emptyInspectorMessagesRef.current
                  }
                  apiClient={apiClient}
                  mode={inspectorMode}
                  activeTrackId={playbackState.trackId}
                  isTrackPlaying={playbackState.isPlaying}
                  isTrackBuffering={playbackState.isBuffering}
                  onAvatarUploaded={handleInspectorAvatarUploadedCb}
                  onProfileStyleApplied={handleInspectorProfileStyleAppliedCb}
                  onGiftVisibilityChanged={handleInspectorGiftVisibilityChangedCb}
                  onClose={handleCloseInspectorCb}
                  onSelectChat={(chatId) => {
                    setSelectedChatId(chatId);
                    if (inspectorMode === 'modal') setInspectorTarget(null);
                  }}
                  onOpenExternalPeer={(peer) => {
                    handleOpenExternalPeer(peer);
                    if (inspectorMode === 'modal') setInspectorTarget(null);
                  }}
                  onOpenPeerProfile={handleOpenPeerProfile}
                  onLeaveChat={(cid, title, isCh) => void handleLeaveChat(cid, title, isCh)}
                  onBlockPeer={(cid, title) => void handleBlockPeer(cid, title)}
                  onOpenSavedMessages={handleOpenSavedMessages}
                  onOpenQrModal={(targetPeer) => {
                    setQrTarget(targetPeer);
                    setIsQrModalOpen(true);
                  }}
                  onOpenChat={(chatId) => {
                    setInspectorTarget(null);
                    setDockTab('chats');
                    setSelectedChatId(chatId);
                    void loadWorkspaceData(apiClient);
                  }}
                  onPlayTrack={playResolvedTrack}
                  onOpenMedia={(url, kind, fileName, date, items, initialIndex) =>
                    setInspectorLightbox({ url, kind, fileName, date, items, initialIndex })
                  }
                  onTriggerChatSearch={() => {
                    if (inspectorMode === 'modal') setInspectorTarget(null);
                    setChatSearchTick((t) => t + 1);
                  }}
                  onStartCall={handleStartCall}
                />
                </PanelErrorBoundary>
              )}
            </>
          )}
        </div>
      )}

      {!isCurrentlyLocked && !status?.needs_auth && apiClient && (
        <>
          <ContactsModal
            isOpen={isContactsModalOpen}
            onClose={() => setIsContactsModalOpen(false)}
            apiClient={apiClient}
            chats={chats}
            avatarRefreshKey={avatarRefreshKey}
            onSelectChat={(chatId) => {
              setSelectedChatId(chatId);
              setDockTab('chats');
            }}
            onStartCall={handleStartCall}
          />

          <CallsModal
            isOpen={isCallsModalOpen}
            onClose={() => setIsCallsModalOpen(false)}
            apiClient={apiClient}
            chats={chats}
            avatarRefreshKey={avatarRefreshKey}
            onSelectChat={(chatId) => {
              setSelectedChatId(chatId);
              setDockTab('chats');
            }}
            onStartCall={handleStartCall}
            onOpenNewCallPicker={() => setIsContactsModalOpen(true)}
          />

          <CallOverlayModal
            call={activeCall}
            localStream={callLocalStream}
            remoteStream={callRemoteStream}
            subscribeAudioLevel={subscribeCallAudioLevel}
            onMeterActiveChange={handleCallMeterActiveChange}
            onMinimize={() => setActiveCall((c) => (c ? { ...c, isMinimized: true } : null))}
            onHangup={handleHangupCall}
            onAcceptIncoming={(withVideo) => void handleAcceptIncomingCall(withVideo)}
            onToggleMute={handleToggleCallMute}
            onToggleCamera={() => void handleToggleCallCamera()}
            onToggleScreen={() => void handleToggleCallScreen()}
            onCycleRnnoise={() => {
              const cur = activeCallRef.current;
              if (!cur) return;
              const order: NoiseSuppressionLevel[] = ['off', 'soft', 'max'];
              const next = order[(order.indexOf(cur.rnnoiseLevel) + 1) % order.length];
              setActiveCall((c) => (c ? { ...c, rnnoiseLevel: next } : null));
              void callEngineRef.current?.setRnnoiseLevel(next);
              void handleSaveSettings({
                ...settingsRef.current,
                audio: { ...settingsRef.current.audio, rnnoise_level: next },
              });
            }}
            onSwitchAudioDevice={(deviceId) => {
              void callEngineRef.current?.switchAudioInput(deviceId);
            }}
            onSwitchVideoDevice={(deviceId) => {
              void callEngineRef.current?.switchVideoInput(deviceId);
            }}
            preferredMicId={settings.advanced.preferred_mic_id}
            preferredSpeakerId={settings.advanced.preferred_speaker_id}
          />

          <ConfirmDialog
            isOpen={Boolean(confirmModal)}
            title={confirmModal?.title || ''}
            message={confirmModal?.message || ''}
            confirmLabel={confirmModal?.confirmLabel}
            danger={confirmModal?.danger}
            onCancel={() => setConfirmModal(null)}
            onConfirm={() => {
              const fn = confirmModal?.onConfirm;
              setConfirmModal(null);
              if (fn) void fn();
            }}
          />

          <QrProfileModal
            isOpen={isQrModalOpen}
            onClose={() => setIsQrModalOpen(false)}
            profile={profile}
            target={qrTarget}
            currentAccent={currentAccent}
            onAccentChange={handleAccentChange}
          />

          <MediaLightbox
            mediaUrl={inspectorLightbox?.url ?? null}
            mediaKind={inspectorLightbox?.kind}
            fileName={inspectorLightbox?.fileName}
            date={inspectorLightbox?.date}
            items={inspectorLightbox?.items}
            initialIndex={inspectorLightbox?.initialIndex ?? 0}
            onClose={() => setInspectorLightbox(null)}
          />
        </>
      )}
    </div>
    </I18nProvider>
  );
};

export default App;
