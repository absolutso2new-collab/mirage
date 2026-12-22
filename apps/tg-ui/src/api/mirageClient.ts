import {
  AccountMetadata,
  AccountProfile,
  AccountSlot,
  ActiveSessionRecord,
  AddAccountRequest,
  AudioDenoiseRequest,
  AudioDenoiseResponse,
  AuthFlowResult,
  AuthStateResponse,
  AvailableReactionsResponse,
  BackgroundEmojisResponse,
  BatchDeleteRequest,
  BatchDeleteResponse,
  BlockedPeerRecord,
  CallLogRecord,
  ChatExportRequest,
  ChatExportResponse,
  ChatFolderRecord,
  ChatRecord,
  ChatScrollState,
  CheckUsernameResponse,
  ContactRecord,
  DaemonPushEvent,
  DaemonStatus,
  ForwardMessagesResponse,
  GifItem,
  GiftCatalogResponse,
  GlobalSearchResponse,
  IpcConnectionInfo,
  LockStatusResponse,
  MediaRecord,
  MessageEditRecord,
  MessageReactionRecord,
  MessageRecord,
  MessagesPageResponse,
  MirageSettings,
  MusicTrack,
  PeerInfoDetails,
  PrivacySecurityOverviewResponse,
  ProfileExtendedInfoResponse,
  ProfileShowcaseResponse,
  SearchHit,
  SendDocumentRequest,
  SendMessageRequest,
  SendMessageResponse,
  SendVoiceRequest,
  SetPasscodeRequest,
  SharedTabResponse,
  StarGiftRecord,
  StickerCatalogResponse,
  StoriesListResponse,
  TrimRamResponse,
  UpdateAccountRequest,
  VaultItemRecord,
  WallpaperItem,
  WebAuthorizationRecord,
} from '../types/mirage';

import { setMediaAuth } from './mediaCache';
import { isPasscodeCacheBlocked } from '../utils/uiStores';

const PEER_INFO_SWR_KEY = 'mirage_peer_info_swr_v1';
const PEER_GIFTS_SWR_KEY = 'mirage_peer_gifts_swr_v1';

const peerInfoSwrMap = new Map<number, PeerInfoDetails>();
const peerGiftsSwrMap = new Map<number, StarGiftRecord[]>();
const peerPrefetchTsMap = new Map<number, number>();
let swrHydrated = false;

export function clearPeerSwrStorageAndMemory(): void {
  peerInfoSwrMap.clear();
  peerGiftsSwrMap.clear();
  peerPrefetchTsMap.clear();
  if (typeof window !== 'undefined') {
    try {
      localStorage.removeItem(PEER_INFO_SWR_KEY);
      localStorage.removeItem(PEER_GIFTS_SWR_KEY);
    } catch {
      // ignore
    }
  }
}

function ensureSwrHydrated(): void {
  if (swrHydrated || typeof window === 'undefined' || isPasscodeCacheBlocked()) return;
  swrHydrated = true;
  try {
    const rawInfo = localStorage.getItem(PEER_INFO_SWR_KEY);
    if (rawInfo) {
      const parsed = JSON.parse(rawInfo) as Record<string, PeerInfoDetails>;
      if (parsed && typeof parsed === 'object') {
        for (const [k, v] of Object.entries(parsed)) {
          const id = Number(k);
          if (Number.isFinite(id) && v && typeof v === 'object') {
            peerInfoSwrMap.set(id, v);
          }
        }
      }
    }
  } catch {
    // ignore storage parse error
  }
  try {
    const rawGifts = localStorage.getItem(PEER_GIFTS_SWR_KEY);
    if (rawGifts) {
      const parsed = JSON.parse(rawGifts) as Record<string, StarGiftRecord[]>;
      if (parsed && typeof parsed === 'object') {
        for (const [k, v] of Object.entries(parsed)) {
          const id = Number(k);
          if (Number.isFinite(id) && Array.isArray(v)) {
            peerGiftsSwrMap.set(id, v);
          }
        }
      }
    }
  } catch {
    // ignore storage parse error
  }
}

let swrPersistTimer: number | null = null;
function scheduleSwrPersist(): void {
  if (typeof window === 'undefined' || isPasscodeCacheBlocked()) return;
  if (swrPersistTimer !== null) {
    window.clearTimeout(swrPersistTimer);
  }
  swrPersistTimer = window.setTimeout(() => {
    swrPersistTimer = null;
    try {
      const infoObj: Record<string, PeerInfoDetails> = {};
      for (const [k, v] of Array.from(peerInfoSwrMap.entries()).slice(-60)) {
        infoObj[String(k)] = v;
      }
      localStorage.setItem(PEER_INFO_SWR_KEY, JSON.stringify(infoObj));
    } catch {
      // ignore quota error
    }
    try {
      const giftsObj: Record<string, StarGiftRecord[]> = {};
      for (const [k, v] of Array.from(peerGiftsSwrMap.entries()).slice(-45)) {
        giftsObj[String(k)] = v.slice(0, 60);
      }
      localStorage.setItem(PEER_GIFTS_SWR_KEY, JSON.stringify(giftsObj));
    } catch {
      // ignore quota error
    }
  }, 500);
}

export async function resolveIpcConnection(): Promise<IpcConnectionInfo | null> {
  // 1. Try Tauri invoke if in Tauri environment
  try {
    const isTauri =
      typeof window !== 'undefined' &&
      ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
    if (isTauri) {
      const { invoke } = await import('@tauri-apps/api/core');
      let conn = await invoke<IpcConnectionInfo | null>('get_ipc_connection');
      if (!conn) {
        try {
          await invoke('ensure_daemon_running');
          conn = await invoke<IpcConnectionInfo | null>('get_ipc_connection');
        } catch (e) {
          console.debug('ensure_daemon_running error:', e);
        }
      }
      if (conn) {
        return conn;
      }
    }
  } catch (err) {
    console.debug('Tauri invoke get_ipc_connection skipped or failed:', err);
  }

  // 2. Try window.location.search (?port=...&token=...)
  const isTauriEnv =
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);
  if (typeof window !== 'undefined' && window.location) {
    const params = new URLSearchParams(window.location.search);
    const portStr = params.get('port');
    const token = params.get('token');
    const rawHost = (params.get('host') || '127.0.0.1').trim();
    const host = rawHost === '127.0.0.1' || rawHost === 'localhost' ? rawHost : '127.0.0.1';
    if (portStr && token) {
      const port = parseInt(portStr, 10);
      if (!isNaN(port) && port > 0 && port <= 65535) {
        const info: IpcConnectionInfo = { host, port, token, pid: 0 };
        try {
          const cleanUrl = new URL(window.location.href);
          cleanUrl.searchParams.delete('token');
          window.history.replaceState(null, '', cleanUrl.pathname + cleanUrl.search + cleanUrl.hash);
        } catch (_) {}
        if (!isTauriEnv) {
          try {
            localStorage.setItem('mirage_ipc', JSON.stringify(info));
          } catch (_) {}
        }
        return info;
      }
    }

    // 3. Try localStorage (non-Tauri fallback)
    if (!isTauriEnv) {
      try {
        const cached = localStorage.getItem('mirage_ipc');
        if (cached) {
          const parsed = JSON.parse(cached) as IpcConnectionInfo;
          if (parsed && (parsed.host === '127.0.0.1' || parsed.host === 'localhost')) {
            return parsed;
          }
        }
      } catch (_) {}
    }
  }

  return null;
}

export class MirageApiError extends Error {
  status: number;
  code: string | null;
  waitSeconds: number | null;

  constructor(
    message: string,
    status: number,
    code: string | null = null,
    waitSeconds: number | null = null
  ) {
    super(message);
    this.name = 'MirageApiError';
    this.status = status;
    this.code = code;
    this.waitSeconds = waitSeconds;
  }
}

export class MirageApiClient {
  private baseUrl: string;
  private token: string;

  constructor(conn: IpcConnectionInfo) {
    this.baseUrl = `http://${conn.host}:${conn.port}`;
    this.token = conn.token;
    setMediaAuth(this.baseUrl, this.token);
  }

  getToken(): string {
    return this.token;
  }

  getBaseUrl(): string {
    return this.baseUrl;
  }

  private async request<T>(path: string, options: RequestInit = {}): Promise<T> {
    const url = `${this.baseUrl}${path}`;
    const headers = new Headers(options.headers || {});
    headers.set('X-Mirage-Token', this.token);
    if (!headers.has('Content-Type') && options.body && typeof options.body === 'string') {
      headers.set('Content-Type', 'application/json');
    }

    const isHeavyTransfer =
      path.includes('/media') ||
      path.includes('/document') ||
      path.includes('/stickers/catalog') ||
      path.includes('/export') ||
      path.includes('/voice') ||
      path.includes('/avatar') ||
      path.includes('/wallpapers') ||
      path.includes('/notification-sound') ||
      path.includes('/call-ringtone');
    const timeoutMs = isHeavyTransfer ? 60_000 : 15_000;

    const controller = new AbortController();
    let externalAbortCleanup: (() => void) | undefined;
    if (options.signal) {
      if (options.signal.aborted) {
        controller.abort(options.signal.reason);
      } else {
        const onAbort = () => controller.abort(options.signal?.reason);
        options.signal.addEventListener('abort', onAbort, { once: true });
        externalAbortCleanup = () => options.signal?.removeEventListener('abort', onAbort);
      }
    }
    const timeoutId =
      typeof window !== 'undefined'
        ? window.setTimeout(() => controller.abort(new Error(`Request timeout (${timeoutMs}ms): ${path}`)), timeoutMs)
        : undefined;

    try {
      const res = await fetch(url, { ...options, headers, signal: controller.signal });
      if (!res.ok) {
        const body = await res.text().catch(() => '');
        if (body) {
          try {
            const parsed = JSON.parse(body) as {
              error?: string;
              error_code?: string | null;
              wait_seconds?: number | null;
            };
            if (parsed && typeof parsed.error === 'string' && parsed.error.length > 0) {
              throw new MirageApiError(
                parsed.error,
                res.status,
                parsed.error_code ?? null,
                parsed.wait_seconds ?? null
              );
            }
          } catch (e) {
            if (e instanceof MirageApiError) throw e;
          }
        }
        throw new MirageApiError(
          body || res.statusText || `HTTP ${res.status}`,
          res.status
        );
      }
      if (res.status === 204) {
        return null as unknown as T;
      }
      return res.json() as Promise<T>;
    } finally {
      if (timeoutId !== undefined) {
        window.clearTimeout(timeoutId);
      }
      externalAbortCleanup?.();
    }
  }

  async getStatus(): Promise<DaemonStatus> {
    return this.request<DaemonStatus>('/api/status');
  }

  async listChats(limit = 1000): Promise<ChatRecord[]> {
    return this.request<ChatRecord[]>(`/api/chats?limit=${limit}`);
  }

  async listMessages(
    chatId: number,
    limit = 60,
    offset = 0,
    offsetId?: number,
    refresh = false,
    signal?: AbortSignal
  ): Promise<MessageRecord[]> {
    const params = new URLSearchParams();
    params.set('limit', String(limit));
    params.set('offset', String(offset));
    if (offsetId !== undefined) params.set('offset_id', String(offsetId));
    if (refresh) params.set('refresh', 'true');
    return this.request<MessageRecord[]>(
      `/api/chats/${chatId}/messages?${params.toString()}`,
      signal ? { signal } : undefined
    );
  }

  async listMessagesBefore(
    chatId: number,
    beforeId: number,
    limit = 30,
    signal?: AbortSignal
  ): Promise<MessagesPageResponse> {
    const params = new URLSearchParams();
    params.set('before_id', String(beforeId));
    params.set('limit', String(limit));
    return this.request<MessagesPageResponse>(
      `/api/chats/${chatId}/messages?${params.toString()}`,
      signal ? { signal } : undefined
    );
  }

  async listMessagesAround(
    chatId: number,
    aroundId: number,
    limit = 44,
    signal?: AbortSignal
  ): Promise<MessagesPageResponse> {
    const params = new URLSearchParams();
    params.set('around_id', String(aroundId));
    params.set('limit', String(limit));
    return this.request<MessagesPageResponse>(
      `/api/chats/${chatId}/messages?${params.toString()}`,
      signal ? { signal } : undefined
    );
  }

  async listMessagesAfter(
    chatId: number,
    afterId: number,
    limit = 30,
    signal?: AbortSignal
  ): Promise<MessagesPageResponse> {
    const params = new URLSearchParams();
    params.set('after_id', String(afterId));
    params.set('limit', String(limit));
    return this.request<MessagesPageResponse>(
      `/api/chats/${chatId}/messages?${params.toString()}`,
      signal ? { signal } : undefined
    );
  }

  async getScrollState(chatId: number): Promise<ChatScrollState> {
    return this.request<ChatScrollState>(`/api/chats/${chatId}/scroll-state`);
  }

  async saveScrollState(
    chatId: number,
    req: { anchor_message_id: number | null; anchor_offset_px: number; at_bottom: boolean }
  ): Promise<ChatScrollState> {
    return this.request<ChatScrollState>(`/api/chats/${chatId}/scroll-state`, {
      method: 'PUT',
      body: JSON.stringify(req),
    });
  }

  async editMessage(chatId: number, messageId: number, text: string): Promise<MessageRecord> {
    return this.request<MessageRecord>(`/api/chats/${chatId}/messages/${messageId}`, {
      method: 'PATCH',
      body: JSON.stringify({ text }),
    });
  }

  async forwardMessages(
    fromChatId: number,
    toChatId: number,
    messageIds: number[]
  ): Promise<ForwardMessagesResponse> {
    return this.request<ForwardMessagesResponse>(`/api/chats/${fromChatId}/messages/forward`, {
      method: 'POST',
      body: JSON.stringify({ to_chat_id: toChatId, message_ids: messageIds }),
    });
  }

  async pinMessage(
    chatId: number,
    messageId: number,
    options: { silent?: boolean; unpin?: boolean } = {}
  ): Promise<{ success: boolean; delivered_to_telegram: boolean; unpinned: boolean }> {
    return this.request<{ success: boolean; delivered_to_telegram: boolean; unpinned: boolean }>(
      `/api/chats/${chatId}/messages/${messageId}/pin`,
      {
        method: 'POST',
        body: JSON.stringify({
          silent: options.silent ?? true,
          unpin: options.unpin ?? false,
        }),
      }
    );
  }

  async sendReaction(
    chatId: number,
    messageId: number,
    req: { emoji?: string | null; custom_emoji_id?: number | string | null; remove?: boolean }
  ): Promise<MessageReactionRecord[]> {
    return this.request<MessageReactionRecord[]>(
      `/api/chats/${chatId}/messages/${messageId}/reaction`,
      {
        method: 'POST',
        body: JSON.stringify({
          emoji: req.emoji ?? null,
          custom_emoji_id: req.custom_emoji_id != null ? String(req.custom_emoji_id) : null,
          remove: req.remove ?? false,
        }),
      }
    );
  }

  async getEditHistory(chatId: number, messageId: number): Promise<MessageEditRecord[]> {
    return this.request<MessageEditRecord[]>(
      `/api/chats/${chatId}/messages/${messageId}/edits`
    );
  }

  async listMedia(chatId: number, messageId: number, signal?: AbortSignal): Promise<MediaRecord[]> {
    return this.request<MediaRecord[]>(
      `/api/chats/${chatId}/messages/${messageId}/media-records`,
      signal ? { signal } : undefined
    );
  }

  async listMediaBatch(
    chatId: number,
    messageIds: number[],
    signal?: AbortSignal
  ): Promise<Record<string, MediaRecord[]>> {
    if (messageIds.length === 0) return {};
    return this.request<Record<string, MediaRecord[]>>('/api/media/batch', {
      method: 'POST',
      body: JSON.stringify({ chat_id: chatId, message_ids: messageIds }),
      ...(signal ? { signal } : {}),
    });
  }

  getDocumentUrl(documentId: number | string): string {
    return `/api/documents/${documentId}`;
  }

  getDocumentThumbUrl(documentId: number | string): string {
    return `/api/documents/${documentId}/thumb`;
  }

  resolveResourceUrl(url: string): string {
    if (!url) return '';
    if (url.startsWith('blob:') || url.startsWith('data:')) return url;
    try {
      if (url.startsWith('http://') || url.startsWith('https://')) {
        return new URL(url).pathname;
      }
    } catch {
      // ignore
    }
    const qIdx = url.indexOf('?');
    return qIdx >= 0 ? url.slice(0, qIdx) : url;
  }

  resolveStreamUrl(url: string): string {
    if (!url) return '';
    if (url.startsWith('blob:') || url.startsWith('data:')) return url;
    if (url.startsWith('http://') || url.startsWith('https://')) {
      try {
        const parsed = new URL(url);
        const base = new URL(this.baseUrl);
        if (parsed.origin !== base.origin) {
          return url;
        }
      } catch {
        return url;
      }
      if (url.includes('token=')) return url;
      const sep = url.includes('?') ? '&' : '?';
      return `${url}${sep}token=${encodeURIComponent(this.token)}`;
    }
    const sep = url.includes('?') ? '&' : '?';
    return `${this.baseUrl}${url}${sep}token=${encodeURIComponent(this.token)}`;
  }

  getMediaUrl(mediaId: number): string {
    return `/api/media/${mediaId}`;
  }

  getChatAvatarUrl(
    chatId: number,
    photoId?: number | string | null,
    size: 'small' | 'big' = 'small'
  ): string {
    if (photoId !== null && photoId !== undefined && String(photoId) !== '' && String(photoId) !== '0') {
      return `/api/avatars/${chatId}/${photoId}?size=${size}`;
    }
    return size === 'big' ? `/api/avatars/${chatId}?size=big` : `/api/avatars/${chatId}`;
  }

  getProfileAvatarUrl(size: 'small' | 'big' = 'small'): string {
    return size === 'big' ? '/api/profile/avatar?size=big' : '/api/profile/avatar';
  }

  getAccountAvatarUrl(accountId: string, size: 'small' | 'big' = 'small'): string {
    const base = `/api/accounts/${encodeURIComponent(accountId)}/avatar`;
    return size === 'big' ? `${base}?size=big` : base;
  }

  getLottieUrl(documentId: number | string): string {
    return `/api/lottie/${documentId}`;
  }

  async getAvailableReactions(): Promise<AvailableReactionsResponse> {
    return this.request<AvailableReactionsResponse>('/api/reactions/available');
  }

  getMessageMediaUrl(chatId: number, messageId: number): string {
    return `/api/chats/${chatId}/messages/${messageId}/media`;
  }

  getMessageThumbUrl(chatId: number, messageId: number): string {
    return `/api/chats/${chatId}/messages/${messageId}/thumb`;
  }

  resolveAudioUrl(url: string): string {
    return this.resolveStreamUrl(url);
  }

  async searchMessages(query: string, includeDeleted = true, limit = 50): Promise<SearchHit[]> {
    const q = encodeURIComponent(query);
    return this.request<SearchHit[]>(
      `/api/search?q=${q}&include_deleted=${includeDeleted}&limit=${limit}`
    );
  }

  async globalSearch(
    query: string,
    limit = 20,
    options?: {
      signal?: AbortSignal;
      localOnly?: boolean;
      includeMessages?: boolean;
    }
  ): Promise<GlobalSearchResponse> {
    const params = new URLSearchParams();
    params.set('q', query);
    params.set('limit', String(limit));
    if (options?.localOnly) params.set('local_only', 'true');
    if (options?.includeMessages === false) params.set('include_messages', 'false');
    return this.request<GlobalSearchResponse>(
      `/api/search/global?${params.toString()}`,
      options?.signal ? { signal: options.signal } : undefined
    );
  }

  async joinChannel(chatId: number, username?: string | null): Promise<ChatRecord> {
    return this.request<ChatRecord>(`/api/chats/${chatId}/join`, {
      method: 'POST',
      body: JSON.stringify(username ? { username } : {}),
    });
  }

  async getSettings(): Promise<MirageSettings> {
    return this.request<MirageSettings>('/api/settings');
  }

  async saveSettings(settings: MirageSettings): Promise<MirageSettings> {
    return this.request<MirageSettings>('/api/settings', {
      method: 'PUT',
      body: JSON.stringify(settings),
    });
  }

  async trimRam(): Promise<TrimRamResponse> {
    return this.request<TrimRamResponse>('/api/system/trim-ram', {
      method: 'POST',
    });
  }

  // Multi-account
  async listAccounts(): Promise<AccountSlot[]> {
    return this.request<AccountSlot[]>('/api/accounts');
  }

  async addAccount(req: AddAccountRequest): Promise<AccountSlot> {
    return this.request<AccountSlot>('/api/accounts', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async activateAccount(id: string): Promise<AccountSlot> {
    return this.request<AccountSlot>(`/api/accounts/${encodeURIComponent(id)}/activate`, {
      method: 'POST',
    });
  }

  async updateAccount(id: string, req: UpdateAccountRequest): Promise<AccountSlot> {
    return this.request<AccountSlot>(`/api/accounts/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(req),
    });
  }

  async removeAccount(id: string): Promise<void> {
    return this.request<void>(`/api/accounts/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    });
  }

  async getProfile(): Promise<AccountProfile> {
    return this.request<AccountProfile>('/api/profile');
  }

  async getChatMetadata(chatId: number): Promise<AccountMetadata> {
    return this.request<AccountMetadata>(`/api/chats/${chatId}/metadata`);
  }

  async markAllChatsRead(): Promise<{ marked_chats: number }> {
    return this.request<{ marked_chats: number }>('/api/chats/mark-all-read', {
      method: 'POST',
    });
  }

  // Folders
  async listFolders(): Promise<ChatFolderRecord[]> {
    return this.request<ChatFolderRecord[]>('/api/folders');
  }

  async upsertFolder(folder: ChatFolderRecord): Promise<ChatFolderRecord> {
    return this.request<ChatFolderRecord>('/api/folders', {
      method: 'PUT',
      body: JSON.stringify(folder),
    });
  }

  async deleteFolder(id: number): Promise<void> {
    return this.request<void>(`/api/folders/${id}`, {
      method: 'DELETE',
    });
  }

  // Security & Sessions
  async listSessions(): Promise<ActiveSessionRecord[]> {
    return this.request<ActiveSessionRecord[]>('/api/security/sessions');
  }

  async terminateSession(hash: number | string): Promise<void> {
    return this.request<void>(`/api/security/sessions/${encodeURIComponent(String(hash))}`, {
      method: 'DELETE',
    });
  }

  async terminateAllOtherSessions(): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/security/sessions/others', {
      method: 'DELETE',
    });
  }

  async update2FaPassword(req: {
    current_password?: string | null;
    new_password?: string | null;
    hint?: string | null;
    email?: string | null;
  }): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/security/2fa', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async sendLoginEmailCode(email: string): Promise<{ ok: boolean; email_pattern: string }> {
    return this.request<{ ok: boolean; email_pattern: string }>('/api/security/email/send-code', {
      method: 'POST',
      body: JSON.stringify({ email }),
    });
  }

  async verifyLoginEmail(code: string): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/security/email/verify', {
      method: 'POST',
      body: JSON.stringify({ code }),
    });
  }

  async getStorageStats(): Promise<import('../types/mirage').StorageStatsResponse> {
    return this.request<import('../types/mirage').StorageStatsResponse>('/api/storage/stats');
  }

  async clearStorageCache(
    categories: string[]
  ): Promise<import('../types/mirage').StorageClearResponse> {
    return this.request<import('../types/mirage').StorageClearResponse>('/api/storage/clear', {
      method: 'POST',
      body: JSON.stringify({ categories }),
    });
  }

  async getLockStatus(): Promise<LockStatusResponse> {
    return this.request<LockStatusResponse>('/api/security/lock-status');
  }

  async setPasscode(req: SetPasscodeRequest): Promise<{ success: boolean }> {
    return this.request<{ success: boolean }>('/api/security/passcode', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async unlock(passcode: string): Promise<boolean> {
    try {
      await this.request<void>('/api/security/unlock', {
        method: 'POST',
        body: JSON.stringify({ passcode }),
      });
      return true;
    } catch {
      return false;
    }
  }

  async lock(): Promise<void> {
    return this.request<void>('/api/security/lock', {
      method: 'POST',
    });
  }

  async sendMessage(chatId: number, req: SendMessageRequest): Promise<SendMessageResponse> {
    return this.request<SendMessageResponse>(`/api/chats/${chatId}/messages`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getStickerCatalog(refresh = false): Promise<StickerCatalogResponse> {
    return this.request<StickerCatalogResponse>(
      `/api/stickers/catalog${refresh ? '?refresh=true' : ''}`
    );
  }

  async searchGifs(query: string, limit = 30, signal?: AbortSignal): Promise<GifItem[]> {
    const params = new URLSearchParams();
    params.set('q', query);
    params.set('limit', String(limit));
    return this.request<GifItem[]>(
      `/api/gifs/search?${params.toString()}`,
      signal ? { signal } : undefined
    );
  }

  async exportChatHistory(
    chatId: number,
    req: ChatExportRequest
  ): Promise<ChatExportResponse> {
    return this.request<ChatExportResponse>(`/api/chats/${chatId}/export`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getStickerSetByDoc(
    documentId: number | string,
    chatId?: number | null,
    messageId?: number | null
  ): Promise<import('../types/mirage').StickerSetDetailsResponse> {
    const params = new URLSearchParams();
    if (chatId != null) params.set('chat_id', String(chatId));
    if (messageId != null) params.set('message_id', String(messageId));
    const q = params.toString();
    return this.request<import('../types/mirage').StickerSetDetailsResponse>(
      `/api/stickers/set-by-doc/${encodeURIComponent(String(documentId))}${q ? `?${q}` : ''}`
    );
  }

  async installStickerSet(
    id: number | string,
    accessHash: number | string,
    shortName?: string | null
  ): Promise<{ installed: boolean }> {
    return this.request<{ installed: boolean }>('/api/stickers/set/install', {
      method: 'POST',
      body: JSON.stringify({
        id: String(id),
        access_hash: String(accessHash),
        short_name: shortName ?? null,
      }),
    });
  }

  async uninstallStickerSet(
    id: number | string,
    accessHash: number | string,
    shortName?: string | null
  ): Promise<{ installed: boolean }> {
    return this.request<{ installed: boolean }>('/api/stickers/set/uninstall', {
      method: 'POST',
      body: JSON.stringify({
        id: String(id),
        access_hash: String(accessHash),
        short_name: shortName ?? null,
      }),
    });
  }

  async uploadProfileAvatar(file: File | Blob): Promise<{ photo_id_str?: string | null }> {
    const url = `${this.baseUrl}/api/profile/avatar`;
    const res = await fetch(url, {
      method: 'POST',
      headers: {
        'X-Mirage-Token': this.token,
        'Content-Type': 'application/octet-stream',
      },
      body: await file.arrayBuffer(),
    });
    if (!res.ok) {
      const body = await res.text().catch(() => '');
      throw new Error(`Avatar upload error ${res.status}: ${body || res.statusText}`);
    }
    return res.json() as Promise<{ photo_id_str?: string | null }>;
  }

  async updateProfileInfo(req: {
    first_name?: string | null;
    last_name?: string | null;
    about?: string | null;
  }): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/profile/update', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async updateProfileColor(req: {
    for_profile: boolean;
    color_id?: number | null;
    background_emoji_id?: number | string | null;
    collectible_id?: number | string | null;
    reset?: boolean;
  }): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/profile/color', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async updateEmojiStatus(req: {
    document_id?: number | string | null;
    collectible_id?: number | string | null;
    clear?: boolean;
  }): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/profile/emoji-status', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getProfileShowcase(): Promise<ProfileShowcaseResponse> {
    return this.request<ProfileShowcaseResponse>('/api/profile/showcase');
  }

  async listWallpapers(): Promise<WallpaperItem[]> {
    return this.request<WallpaperItem[]>('/api/wallpapers');
  }

  async uploadWallpaper(file: File | Blob): Promise<WallpaperItem> {
    const url = `${this.baseUrl}/api/wallpapers`;
    const res = await fetch(url, {
      method: 'POST',
      headers: {
        'X-Mirage-Token': this.token,
        'Content-Type': 'application/octet-stream',
      },
      body: await file.arrayBuffer(),
    });
    if (!res.ok) {
      const body = await res.text().catch(() => '');
      throw new Error(`Wallpaper upload error ${res.status}: ${body || res.statusText}`);
    }
    return res.json() as Promise<WallpaperItem>;
  }

  async deleteWallpaper(filename: string): Promise<void> {
    return this.request<void>(`/api/wallpapers/${encodeURIComponent(filename)}`, {
      method: 'DELETE',
    });
  }

  async denoiseAudio(req: AudioDenoiseRequest): Promise<AudioDenoiseResponse> {
    return this.request<AudioDenoiseResponse>('/api/audio/denoise', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async sendVoice(chatId: number, req: SendVoiceRequest): Promise<SendMessageResponse> {
    return this.request<SendMessageResponse>(`/api/chats/${chatId}/voice`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async batchDeleteMessages(chatId: number, req: BatchDeleteRequest): Promise<BatchDeleteResponse> {
    return this.request<BatchDeleteResponse>(`/api/chats/${chatId}/messages/batch-delete`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async faveSticker(documentId: number | string, unfave = false): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/stickers/fave', {
      method: 'POST',
      body: JSON.stringify({ document_id: String(documentId), unfave }),
    });
  }

  async sendDocument(chatId: number, req: SendDocumentRequest): Promise<SendMessageResponse> {
    return this.request<SendMessageResponse>(`/api/chats/${chatId}/document`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async uploadMediaFile(
    chatId: number,
    file: File,
    options: {
      caption?: string;
      replyToMsgId?: number | null;
      replyToId?: number | null;
      asPhoto?: boolean;
      compress?: boolean;
      uploadId?: string;
      onProgress?: (loadedBytes: number, totalBytes: number, speedBps: number) => void;
    } = {}
  ): Promise<SendMessageResponse> {
    const params = new URLSearchParams();
    params.set('filename', file.name);
    if (file.type) params.set('mime', file.type);
    if (options.caption) params.set('caption', options.caption);
    const replyId = options.replyToId ?? options.replyToMsgId;
    if (replyId) params.set('reply_to_id', String(replyId));
    const compress = options.compress ?? options.asPhoto;
    if (compress !== undefined) params.set('compress', String(compress));
    if (options.uploadId) params.set('upload_id', options.uploadId);

    const url = `${this.baseUrl}/api/chats/${chatId}/media?${params.toString()}`;
    return new Promise<SendMessageResponse>((resolve, reject) => {
      const xhr = new XMLHttpRequest();
      xhr.open('POST', url, true);
      xhr.setRequestHeader('X-Mirage-Token', this.token);
      xhr.setRequestHeader('Content-Type', 'application/octet-stream');
      xhr.timeout = 0;

      let lastAt = performance.now();
      let lastLoaded = 0;
      let smoothedSpeed = 0;

      xhr.upload.onprogress = (ev) => {
        if (!options.onProgress) return;
        const total = ev.lengthComputable && ev.total > 0 ? ev.total : file.size;
        const now = performance.now();
        const dt = (now - lastAt) / 1000;
        if (dt >= 0.12 || ev.loaded >= total) {
          const instant = dt > 0 ? (ev.loaded - lastLoaded) / dt : 0;
          smoothedSpeed = smoothedSpeed > 0 ? smoothedSpeed * 0.6 + instant * 0.4 : instant;
          lastAt = now;
          lastLoaded = ev.loaded;
          options.onProgress(ev.loaded, total, Math.max(0, smoothedSpeed));
        }
      };

      xhr.onload = () => {
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            resolve(JSON.parse(xhr.responseText) as SendMessageResponse);
          } catch {
            reject(new Error('Некорректный JSON ответа загрузки'));
          }
        } else {
          reject(new Error(`Upload error ${xhr.status}: ${xhr.responseText || xhr.statusText}`));
        }
      };

      xhr.onerror = () => reject(new Error('Сетевая ошибка загрузки файла'));
      xhr.onabort = () => reject(new Error('Загрузка отменена'));
      xhr.send(file);
    });
  }

  async sendMedia(
    chatId: number,
    file: File,
    options: { caption?: string; reply_to_id?: number | null; compress?: boolean } = {}
  ): Promise<SendMessageResponse> {
    return this.uploadMediaFile(chatId, file, {
      caption: options.caption,
      replyToId: options.reply_to_id ?? null,
      compress: options.compress,
    });
  }

  peekCachedChatInfo(chatId: number): PeerInfoDetails | null {
    ensureSwrHydrated();
    return peerInfoSwrMap.get(chatId) ?? null;
  }

  peekCachedPeerGifts(chatId: number): StarGiftRecord[] | null {
    ensureSwrHydrated();
    return peerGiftsSwrMap.get(chatId) ?? null;
  }

  prefetchPeerProfile(chatId: number): void {
    if (!chatId || chatId === 0) return;
    const now = Date.now();
    const last = peerPrefetchTsMap.get(chatId) ?? 0;
    if (now - last < 45_000) return;
    if (peerPrefetchTsMap.size >= 120) {
      const oldest = peerPrefetchTsMap.keys().next().value;
      if (oldest !== undefined) peerPrefetchTsMap.delete(oldest);
    }
    peerPrefetchTsMap.set(chatId, now);
    void this.getChatInfo(chatId).catch(() => {});
    void this.getPeerGifts(chatId).catch(() => {});
  }

  async getChatInfo(chatId: number, signal?: AbortSignal): Promise<PeerInfoDetails> {
    ensureSwrHydrated();
    const info = await this.request<PeerInfoDetails>(
      `/api/chats/${chatId}/info`,
      signal ? { signal } : undefined
    );
    peerInfoSwrMap.delete(chatId);
    peerInfoSwrMap.set(chatId, info);
    if (peerInfoSwrMap.size > 80) {
      const first = peerInfoSwrMap.keys().next().value;
      if (first !== undefined) peerInfoSwrMap.delete(first);
    }
    scheduleSwrPersist();
    return info;
  }

  async getChatSharedTab(
    chatId: number,
    tab: 'media' | 'files' | 'links' | 'music' | 'voice',
    limit = 200,
    offsetId = 0,
    signal?: AbortSignal
  ): Promise<SharedTabResponse> {
    const raw = await this.request<SharedTabResponse | MessageRecord[]>(
      `/api/chats/${chatId}/shared?tab=${encodeURIComponent(tab)}&limit=${limit}&offset_id=${offsetId}`,
      signal ? { signal } : undefined
    );
    if (Array.isArray(raw)) {
      const last = raw[raw.length - 1];
      return {
        items: raw,
        has_more: raw.length >= limit,
        next_offset_id: last ? last.message_id : null,
      };
    }
    return raw;
  }

  async getChatParticipants(
    chatId: number,
    signal?: AbortSignal
  ): Promise<import('../types/mirage').GroupMemberRecord[]> {
    return this.request<import('../types/mirage').GroupMemberRecord[]>(
      `/api/chats/${chatId}/participants`,
      signal ? { signal } : undefined
    );
  }

  async leaveChat(chatId: number): Promise<{ left: boolean; chat_id: number }> {
    return this.request<{ left: boolean; chat_id: number }>(`/api/chats/${chatId}/leave`, {
      method: 'POST',
    });
  }

  async archiveChat(
    chatId: number,
    archived: boolean
  ): Promise<{ archived: boolean; chat_id: number }> {
    return this.request<{ archived: boolean; chat_id: number }>(`/api/chats/${chatId}/archive`, {
      method: 'POST',
      body: JSON.stringify({ archived }),
    });
  }

  async blockPeer(
    chatId: number,
    blocked: boolean
  ): Promise<{ blocked: boolean; chat_id: number }> {
    return this.request<{ blocked: boolean; chat_id: number }>(`/api/chats/${chatId}/block`, {
      method: 'POST',
      body: JSON.stringify({ blocked }),
    });
  }

  async getPeerGifts(chatId: number, signal?: AbortSignal): Promise<StarGiftRecord[]> {
    ensureSwrHydrated();
    const list = await this.request<StarGiftRecord[]>(
      `/api/chats/${chatId}/gifts`,
      signal ? { signal } : undefined
    );
    peerGiftsSwrMap.delete(chatId);
    peerGiftsSwrMap.set(chatId, list);
    if (peerGiftsSwrMap.size > 60) {
      const first = peerGiftsSwrMap.keys().next().value;
      if (first !== undefined) peerGiftsSwrMap.delete(first);
    }
    scheduleSwrPersist();
    return list;
  }

  updateCachedPeerGifts(chatId: number, updater: (prev: StarGiftRecord[]) => StarGiftRecord[]): void {
    ensureSwrHydrated();
    const prev = peerGiftsSwrMap.get(chatId);
    if (!prev) return;
    peerGiftsSwrMap.set(chatId, updater(prev));
    scheduleSwrPersist();
  }

  async toggleStarGiftVisibility(req: {
    msg_id?: number | null;
    saved_id?: number | null;
    slug?: string | null;
    peer_id?: number | null;
    unsave: boolean;
  }): Promise<{ saved_to_profile: boolean }> {
    return this.request<{ saved_to_profile: boolean }>('/api/profile/gifts/visibility', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getBackgroundEmojis(signal?: AbortSignal): Promise<BackgroundEmojisResponse> {
    return this.request<BackgroundEmojisResponse>(
      '/api/profile/background-emojis',
      signal ? { signal } : undefined
    );
  }

  async checkUsername(username: string, signal?: AbortSignal): Promise<CheckUsernameResponse> {
    return this.request<CheckUsernameResponse>(
      `/api/profile/username/check?username=${encodeURIComponent(username)}`,
      signal ? { signal } : undefined
    );
  }

  async updateUsername(username: string): Promise<{ username: string | null }> {
    return this.request<{ username: string | null }>('/api/profile/username', {
      method: 'POST',
      body: JSON.stringify({ username }),
    });
  }

  async getStoriesArchive(
    offsetId = 0,
    limit = 40,
    signal?: AbortSignal
  ): Promise<StoriesListResponse> {
    return this.request<StoriesListResponse>(
      `/api/stories/archive?offset_id=${offsetId}&limit=${limit}`,
      signal ? { signal } : undefined
    );
  }

  async getPinnedStories(
    peerId: number,
    offsetId = 0,
    limit = 40,
    signal?: AbortSignal
  ): Promise<StoriesListResponse> {
    return this.request<StoriesListResponse>(
      `/api/stories/pinned/${peerId}?offset_id=${offsetId}&limit=${limit}`,
      signal ? { signal } : undefined
    );
  }

  async toggleStoryPinned(
    storyId: number,
    pinned: boolean
  ): Promise<{ ok: boolean; pinned: boolean }> {
    return this.request<{ ok: boolean; pinned: boolean }>('/api/stories/toggle-pinned', {
      method: 'POST',
      body: JSON.stringify({ story_id: storyId, pinned }),
    });
  }

  getStoryThumbUrl(storyId: number): string {
    return `/api/stories/${storyId}/thumb`;
  }

  getStoryMediaUrl(storyId: number): string {
    return `/api/stories/${storyId}/media`;
  }

  async getPeerSavedMusic(chatId: number, signal?: AbortSignal): Promise<MusicTrack[]> {
    return this.request<MusicTrack[]>(
      `/api/chats/${chatId}/music`,
      signal ? { signal } : undefined
    );
  }

  async getPeerPhotos(
    chatId: number,
    signal?: AbortSignal
  ): Promise<import('../types/mirage').PeerPhotoRecord[]> {
    return this.request<import('../types/mirage').PeerPhotoRecord[]>(
      `/api/chats/${chatId}/photos`,
      signal ? { signal } : undefined
    );
  }

  async markChatReadLocal(chatId: number): Promise<{ chat_id: number; cleared: boolean }> {
    return this.request<{ chat_id: number; cleared: boolean }>(
      `/api/chats/${chatId}/read-local`,
      { method: 'POST' }
    );
  }

  async markChatRead(
    chatId: number,
    maxId?: number,
    force = false
  ): Promise<{
    chat_id: number;
    cleared: boolean;
    read_in_telegram: boolean;
    blocked_by_ghost?: boolean;
  }> {
    const payload: { max_id?: number; max_id_str?: string; force: boolean } = { force };
    if (maxId !== undefined && maxId > 0) {
      payload.max_id = maxId;
      payload.max_id_str = String(maxId);
    }
    return this.request<{
      chat_id: number;
      cleared: boolean;
      read_in_telegram: boolean;
      blocked_by_ghost?: boolean;
    }>(`/api/chats/${chatId}/read`, {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async markMessagesContentsRead(
    chatId: number,
    messageIds: number[],
    force = false
  ): Promise<{
    chat_id: number;
    message_ids: number[];
    read_in_telegram: boolean;
    blocked_by_ghost?: boolean;
  }> {
    return this.request<{
      chat_id: number;
      message_ids: number[];
      read_in_telegram: boolean;
      blocked_by_ghost?: boolean;
    }>(`/api/chats/${chatId}/read-contents`, {
      method: 'POST',
      body: JSON.stringify({
        message_ids: messageIds,
        message_ids_str: messageIds.map((id) => String(id)),
        force,
      }),
    });
  }

  async setOnlineStatus(online: boolean): Promise<{ ok: boolean; online: boolean }> {
    return this.request<{ ok: boolean; online: boolean }>('/api/account/presence', {
      method: 'POST',
      body: JSON.stringify({ online }),
    });
  }

  async sendTyping(chatId: number, cancel = false): Promise<{ ok: boolean; sent: boolean }> {
    return this.request<{ ok: boolean; sent: boolean }>(`/api/chats/${chatId}/typing`, {
      method: 'POST',
      body: JSON.stringify({ cancel }),
    });
  }

  async muteChat(
    chatId: number,
    muted: boolean
  ): Promise<{ chat_id: number; is_muted: boolean; delivered_to_telegram: boolean }> {
    return this.request<{ chat_id: number; is_muted: boolean; delivered_to_telegram: boolean }>(
      `/api/chats/${chatId}/mute`,
      {
        method: 'POST',
        body: JSON.stringify({ muted }),
      }
    );
  }

  async listChatMedia(
    chatId: number,
    kinds?: string[],
    limit = 100,
    signal?: AbortSignal
  ): Promise<MediaRecord[]> {
    const params = new URLSearchParams();
    params.set('limit', String(limit));
    if (kinds && kinds.length > 0) params.set('kinds', kinds.join(','));
    return this.request<MediaRecord[]>(
      `/api/chats/${chatId}/media-all?${params.toString()}`,
      signal ? { signal } : undefined
    );
  }

  async listVaultItems(filter: 'all' | 'deleted' | 'edited' = 'all', limit = 200): Promise<VaultItemRecord[]> {
    return this.request<VaultItemRecord[]>(
      `/api/vault/items?filter=${encodeURIComponent(filter)}&limit=${limit}`
    );
  }

  async listContacts(): Promise<ContactRecord[]> {
    return this.request<ContactRecord[]>('/api/contacts');
  }

  async searchGlobalPeers(query: string, limit = 20): Promise<ChatRecord[]> {
    return this.request<ChatRecord[]>(
      `/api/contacts/search?q=${encodeURIComponent(query)}&limit=${limit}`
    );
  }

  async listCalls(missedOnly = false, limit = 40): Promise<CallLogRecord[]> {
    return this.request<CallLogRecord[]>(
      `/api/calls?missed_only=${missedOnly}&limit=${limit}`
    );
  }

  async startCall(peerId: number, isVideo = false): Promise<import('../types/mirage').CallSessionInfo> {
    return this.request<import('../types/mirage').CallSessionInfo>('/api/calls/start', {
      method: 'POST',
      body: JSON.stringify({ peer_id: peerId, is_video: isVideo }),
    });
  }

  async acceptCall(callIdStr: string, isVideo = false): Promise<import('../types/mirage').CallSessionInfo> {
    return this.request<import('../types/mirage').CallSessionInfo>('/api/calls/accept', {
      method: 'POST',
      body: JSON.stringify({ call_id: callIdStr, is_video: isVideo }),
    });
  }

  async discardCall(
    callIdStr: string,
    durationSecs = 0,
    reason: 'hangup' | 'busy' | 'missed' | 'disconnect' = 'hangup',
    isVideo = false
  ): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/calls/discard', {
      method: 'POST',
      body: JSON.stringify({
        call_id: callIdStr,
        duration_secs: durationSecs,
        reason,
        is_video: isVideo,
      }),
    });
  }

  async sendCallSignaling(callIdStr: string, dataBase64: string): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/calls/signaling', {
      method: 'POST',
      body: JSON.stringify({
        call_id: callIdStr,
        data_base64: dataBase64,
      }),
    });
  }

  logCallDiag(line: string): void {
    const enabled =
      typeof window !== 'undefined' &&
      (Boolean((window as { __MIRAGE_CALL_DIAG__?: boolean }).__MIRAGE_CALL_DIAG__) ||
        (() => {
          try {
            return localStorage.getItem('mirage_call_diag') === '1';
          } catch {
            return false;
          }
        })());
    if (!enabled) return;
    void this.request<{ ok: boolean }>('/api/calls/diag', {
      method: 'POST',
      body: JSON.stringify({ line }),
    }).catch(() => {});
  }

  async transcribeVoice(
    chatId: number,
    messageId: number
  ): Promise<import('../types/mirage').TranscribeAudioResponse> {
    return this.request<import('../types/mirage').TranscribeAudioResponse>(
      `/api/chats/${chatId}/messages/${messageId}/transcribe`,
      { method: 'POST' }
    );
  }

  async uploadNotificationSound(
    file: File
  ): Promise<{ ok: boolean; file_name: string; display_name: string; url: string }> {
    const buf = new Uint8Array(await file.arrayBuffer());
    let bin = '';
    const chunkSize = 0x8000;
    for (let i = 0; i < buf.length; i += chunkSize) {
      bin += String.fromCharCode(...buf.subarray(i, i + chunkSize));
    }
    const data_base64 = btoa(bin);
    return this.request<{ ok: boolean; file_name: string; display_name: string; url: string }>(
      '/api/settings/notification-sound',
      {
        method: 'POST',
        body: JSON.stringify({
          file_name: file.name,
          data_base64,
        }),
      }
    );
  }

  async deleteNotificationSound(): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/settings/notification-sound', {
      method: 'DELETE',
    });
  }

  async bulkMuteChats(
    muted: boolean
  ): Promise<{ ok: boolean; updated: number; muted: boolean }> {
    return this.request<{ ok: boolean; updated: number; muted: boolean }>(
      '/api/notifications/bulk-mute',
      {
        method: 'POST',
        body: JSON.stringify({ muted }),
      }
    );
  }

  getNotificationSoundUrl(cacheBust?: string | number | null): string {
    const qs = new URLSearchParams();
    if (this.token) qs.set('token', this.token);
    if (cacheBust !== undefined && cacheBust !== null) qs.set('v', String(cacheBust));
    const q = qs.toString();
    return `${this.baseUrl}/api/settings/notification-sound${q ? `?${q}` : ''}`;
  }

  async uploadCallRingtone(
    file: File
  ): Promise<{ ok: boolean; file_name: string; display_name: string; url: string }> {
    const buf = new Uint8Array(await file.arrayBuffer());
    let bin = '';
    const chunkSize = 0x8000;
    for (let i = 0; i < buf.length; i += chunkSize) {
      bin += String.fromCharCode(...buf.subarray(i, i + chunkSize));
    }
    const data_base64 = btoa(bin);
    return this.request<{ ok: boolean; file_name: string; display_name: string; url: string }>(
      '/api/settings/call-ringtone',
      {
        method: 'POST',
        body: JSON.stringify({
          file_name: file.name,
          data_base64,
        }),
      }
    );
  }

  async deleteCallRingtone(): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/settings/call-ringtone', {
      method: 'DELETE',
    });
  }

  getCallRingtoneUrl(cacheBust?: string | number | null): string {
    const qs = new URLSearchParams();
    if (this.token) qs.set('token', this.token);
    if (cacheBust !== undefined && cacheBust !== null) qs.set('v', String(cacheBust));
    const q = qs.toString();
    return `${this.baseUrl}/api/settings/call-ringtone${q ? `?${q}` : ''}`;
  }

  async getAuthState(): Promise<AuthStateResponse> {
    return this.request<AuthStateResponse>('/api/auth/state');
  }

  async saveAuthConfig(req: {
    api_id?: number;
    api_hash?: string;
    proxy_url?: string;
  }): Promise<{
    ok: boolean;
    has_api_credentials: boolean;
    has_session?: boolean;
    needs_auth?: boolean;
  }> {
    return this.request<{
      ok: boolean;
      has_api_credentials: boolean;
      has_session?: boolean;
      needs_auth?: boolean;
    }>('/api/auth/config', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async startQrLogin(): Promise<AuthFlowResult> {
    return this.request<AuthFlowResult>('/api/auth/qr/start', { method: 'POST', body: '{}' });
  }

  async pollQrLogin(): Promise<AuthFlowResult> {
    return this.request<AuthFlowResult>('/api/auth/qr/poll', { method: 'POST', body: '{}' });
  }

  async requestPhoneCode(phone: string): Promise<AuthFlowResult> {
    return this.request<AuthFlowResult>('/api/auth/phone/code', {
      method: 'POST',
      body: JSON.stringify({ phone }),
    });
  }

  async verifyPhoneCode(code: string): Promise<AuthFlowResult> {
    return this.request<AuthFlowResult>('/api/auth/phone/verify', {
      method: 'POST',
      body: JSON.stringify({ code }),
    });
  }

  async verifyAuthPassword(password: string): Promise<AuthFlowResult> {
    return this.request<AuthFlowResult>('/api/auth/password', {
      method: 'POST',
      body: JSON.stringify({ password }),
    });
  }

  async logout(opts: {
    clear_cache?: boolean;
    archive_vault?: boolean;
  } = {}): Promise<import('../types/mirage').LogoutResponse> {
    return this.request<import('../types/mirage').LogoutResponse>('/api/auth/logout', {
      method: 'POST',
      body: JSON.stringify({
        clear_cache: opts.clear_cache ?? false,
        archive_vault: opts.archive_vault ?? false,
      }),
    });
  }

  async createGroup(req: {
    title: string;
    user_ids_str?: string[];
  }): Promise<{ ok: boolean; chat_id: number; chat_id_str: string }> {
    return this.request<{ ok: boolean; chat_id: number; chat_id_str: string }>(
      '/api/chats/create-group',
      {
        method: 'POST',
        body: JSON.stringify({
          title: req.title,
          user_ids_str: req.user_ids_str ?? [],
        }),
      }
    );
  }

  async createChannel(req: {
    title: string;
    about?: string;
    megagroup?: boolean;
  }): Promise<{ ok: boolean; chat_id: number; chat_id_str: string }> {
    return this.request<{ ok: boolean; chat_id: number; chat_id_str: string }>(
      '/api/chats/create-channel',
      {
        method: 'POST',
        body: JSON.stringify({
          title: req.title,
          about: req.about ?? '',
          megagroup: req.megagroup ?? false,
        }),
      }
    );
  }

  async getPrivacyOverview(): Promise<PrivacySecurityOverviewResponse> {
    return this.request<PrivacySecurityOverviewResponse>('/api/privacy/overview');
  }

  async setPrivacyRule(
    key: string,
    level: string,
    exceptions?: {
      allow_user_ids_str?: string[];
      disallow_user_ids_str?: string[];
      allow_chat_ids_str?: string[];
      disallow_chat_ids_str?: string[];
    }
  ): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/privacy/rule', {
      method: 'POST',
      body: JSON.stringify({
        key,
        level,
        ...(exceptions ?? {}),
      }),
    });
  }

  async setDefaultHistoryTtl(period: number): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/privacy/default-ttl', {
      method: 'POST',
      body: JSON.stringify({ period }),
    });
  }

  async setAccountTtl(days: number): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/privacy/account-ttl', {
      method: 'POST',
      body: JSON.stringify({ days }),
    });
  }

  async setGlobalPrivacyNoncontactPremium(requirePremium: boolean): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/privacy/global', {
      method: 'POST',
      body: JSON.stringify({ new_noncontact_peers_require_premium: requirePremium }),
    });
  }

  async getBlockedPeers(): Promise<BlockedPeerRecord[]> {
    return this.request<BlockedPeerRecord[]>('/api/privacy/blocked');
  }

  async unblockUser(userId: number): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/privacy/unblock', {
      method: 'POST',
      body: JSON.stringify({ user_id: userId }),
    });
  }

  async getWebSessions(): Promise<WebAuthorizationRecord[]> {
    return this.request<WebAuthorizationRecord[]>('/api/privacy/web-sessions');
  }

  async resetWebSession(hashStr: string): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>(`/api/privacy/web-sessions/${encodeURIComponent(hashStr)}`, {
      method: 'DELETE',
    });
  }

  async resetAllWebSessions(): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/privacy/web-sessions', {
      method: 'DELETE',
    });
  }

  async getProfileExtended(): Promise<ProfileExtendedInfoResponse> {
    return this.request<ProfileExtendedInfoResponse>('/api/profile/extended');
  }

  async updateBirthday(req: {
    day?: number;
    month?: number;
    year?: number | null;
    clear?: boolean;
  }): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/profile/birthday', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async updatePersonalChannel(channelId: number | null): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/profile/personal-channel', {
      method: 'POST',
      body: JSON.stringify({ channel_id: channelId }),
    });
  }

  async translateMessage(req: {
    chat_id: number;
    message_id: number;
    text: string;
    to_lang: string;
  }): Promise<{ translated_text: string }> {
    return this.request<{ translated_text: string }>('/api/messages/translate', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getGiftCatalog(): Promise<GiftCatalogResponse> {
    return this.request<GiftCatalogResponse>('/api/gifts/catalog');
  }

  async sendGift(req: {
    peer_id: number;
    gift_id?: string | null;
    premium_months?: number | null;
    message?: string | null;
    hide_name?: boolean;
  }): Promise<{ ok: boolean }> {
    return this.request<{ ok: boolean }>('/api/gifts/send', {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getPremiumPromo(): Promise<import('../types/mirage').PremiumPromoResponse> {
    return this.request<import('../types/mirage').PremiumPromoResponse>('/api/premium/promo');
  }

  async openPremiumBot(botUrl?: string | null): Promise<import('../types/mirage').OpenPremiumBotResponse> {
    return this.request<import('../types/mirage').OpenPremiumBotResponse>('/api/premium/open-bot', {
      method: 'POST',
      body: JSON.stringify({ bot_url: botUrl || null }),
    });
  }

  subscribeEvents(
    onEvent: (event: DaemonPushEvent) => void,
    onConnectionChange?: (connected: boolean) => void
  ): () => void {
    let es: EventSource | null = null;
    let reconnectTimeout: ReturnType<typeof setTimeout> | null = null;
    let closed = false;

    const connect = () => {
      if (closed) return;
      const url = `${this.baseUrl}/api/events?token=${encodeURIComponent(this.token)}`;
      es = new EventSource(url);

      es.onopen = () => {
        onConnectionChange?.(true);
      };

      es.onmessage = (msg) => {
        try {
          const parsed = JSON.parse(msg.data) as DaemonPushEvent;
          onEvent(parsed);
        } catch (e) {
          console.error('Failed to parse SSE event:', e, msg.data);
        }
      };

      es.onerror = () => {
        onConnectionChange?.(false);
        if (es) {
          es.close();
          es = null;
        }
        if (!closed) {
          reconnectTimeout = setTimeout(connect, 3000);
        }
      };
    };

    connect();

    return () => {
      closed = true;
      if (reconnectTimeout) {
        clearTimeout(reconnectTimeout);
      }
      if (es) {
        es.close();
        es = null;
      }
      onConnectionChange?.(false);
    };
  }
}
