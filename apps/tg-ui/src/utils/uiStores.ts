import { useSyncExternalStore } from 'react';
import type { ChatRecord, UploadProgressPayload } from '../types/mirage';

const DRAFTS_STORAGE_KEY = 'mirage_chat_drafts_v1';
const RECENT_MSGS_STORAGE_KEY = 'mirage_recent_msgs_v1';

let passcodeCacheBlocked = false;

export function isPasscodeCacheBlocked(): boolean {
  return passcodeCacheBlocked;
}

export function setPasscodeCacheBlocked(blocked: boolean): void {
  passcodeCacheBlocked = blocked;
  if (blocked && typeof window !== 'undefined') {
    try {
      localStorage.removeItem(DRAFTS_STORAGE_KEY);
      localStorage.removeItem(RECENT_MSGS_STORAGE_KEY);
    } catch {
      // ignore
    }
  }
}

// =========================================================================
// 1. Drafts External Store (debounced localStorage + per-chat subscriptions)
// =========================================================================

function readInitialDrafts(): Record<string, string> {
  if (typeof window === 'undefined' || passcodeCacheBlocked) return {};
  try {
    const raw = localStorage.getItem(DRAFTS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, string>) : {};
  } catch {
    return {};
  }
}

let draftsMap: Record<string, string> = readInitialDrafts();
const draftAllListeners = new Set<() => void>();
const draftChatListeners = new Map<number, Set<() => void>>();
let draftPersistTimer: number | null = null;

function notifyDraftListeners(chatId: number): void {
  const perChat = draftChatListeners.get(chatId);
  if (perChat) {
    perChat.forEach((cb) => cb());
  }
  draftAllListeners.forEach((cb) => cb());
}

export function flushDraftsStorageNow(): void {
  if (draftPersistTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(draftPersistTimer);
    draftPersistTimer = null;
  }
  if (typeof window === 'undefined') return;
  try {
    if (passcodeCacheBlocked) {
      localStorage.removeItem(DRAFTS_STORAGE_KEY);
    } else {
      localStorage.setItem(DRAFTS_STORAGE_KEY, JSON.stringify(draftsMap));
    }
  } catch {
    // ignore quota errors
  }
}

function scheduleDraftPersist(): void {
  if (typeof window === 'undefined' || passcodeCacheBlocked) return;
  if (draftPersistTimer !== null) {
    window.clearTimeout(draftPersistTimer);
  }
  draftPersistTimer = window.setTimeout(() => {
    draftPersistTimer = null;
    const write = () => flushDraftsStorageNow();
    const ric = (window as unknown as { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => void })
      .requestIdleCallback;
    if (typeof ric === 'function') {
      ric(write, { timeout: 1000 });
    } else {
      write();
    }
  }, 350);
}

if (typeof window !== 'undefined') {
  window.addEventListener('beforeunload', () => {
    flushDraftsStorageNow();
  });
}

export function getDraftForChat(chatId: number): string {
  return draftsMap[String(chatId)] ?? '';
}

export function setDraftForChat(chatId: number, text: string): void {
  const key = String(chatId);
  const prev = draftsMap[key] ?? '';
  if (prev === text) return;
  if (!text) {
    if (!(key in draftsMap)) return;
    const next = { ...draftsMap };
    delete next[key];
    draftsMap = next;
  } else {
    draftsMap = { ...draftsMap, [key]: text };
  }
  notifyDraftListeners(chatId);
  scheduleDraftPersist();
}

export function clearDraftsMemoryAndStorage(): void {
  if (draftPersistTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(draftPersistTimer);
    draftPersistTimer = null;
  }
  const prevIds = Object.keys(draftsMap).map((k) => Number(k));
  draftsMap = {};
  if (typeof window !== 'undefined') {
    try {
      localStorage.removeItem(DRAFTS_STORAGE_KEY);
    } catch {
      // ignore
    }
  }
  for (const id of prevIds) {
    if (Number.isFinite(id)) {
      const perChat = draftChatListeners.get(id);
      if (perChat) perChat.forEach((cb) => cb());
    }
  }
  draftAllListeners.forEach((cb) => cb());
}

export function useChatDraft(chatId: number | null | undefined): string {
  const cid = chatId ?? 0;
  return useSyncExternalStore(
    (cb) => {
      if (!cid) return () => {};
      let set = draftChatListeners.get(cid);
      if (!set) {
        set = new Set();
        draftChatListeners.set(cid, set);
      }
      set.add(cb);
      return () => {
        const cur = draftChatListeners.get(cid);
        if (cur) {
          cur.delete(cb);
          if (cur.size === 0) draftChatListeners.delete(cid);
        }
      };
    },
    () => (cid ? draftsMap[String(cid)] ?? '' : '')
  );
}

// =========================================================================
// 2. Typing External Store (per-chat subscriptions, zero App re-renders)
// =========================================================================

const typingMap = new Map<number, string>();
const typingChatListeners = new Map<number, Set<() => void>>();

function notifyTyping(chatId: number): void {
  const set = typingChatListeners.get(chatId);
  if (set) set.forEach((cb) => cb());
}

export function setTypingLabelForChat(chatId: number, label: string | null): void {
  const prev = typingMap.get(chatId) ?? null;
  if (prev === label) return;
  if (!label) {
    typingMap.delete(chatId);
  } else {
    typingMap.set(chatId, label);
  }
  notifyTyping(chatId);
}

export function clearAllTypingLabels(): void {
  const ids = Array.from(typingMap.keys());
  typingMap.clear();
  for (const id of ids) {
    notifyTyping(id);
  }
}

export function useChatTypingLabel(chatId: number | null | undefined): string | null {
  const cid = chatId ?? 0;
  return useSyncExternalStore(
    (cb) => {
      if (!cid) return () => {};
      let set = typingChatListeners.get(cid);
      if (!set) {
        set = new Set();
        typingChatListeners.set(cid, set);
      }
      set.add(cb);
      return () => {
        const cur = typingChatListeners.get(cid);
        if (cur) {
          cur.delete(cb);
          if (cur.size === 0) typingChatListeners.delete(cid);
        }
      };
    },
    () => (cid ? typingMap.get(cid) ?? null : null)
  );
}

// =========================================================================
// 3. Uploads Progress External Store (per-chat memoized slices)
// =========================================================================

const EMPTY_UPLOADS: UploadProgressPayload[] = [];
const uploadsById = new Map<string, UploadProgressPayload>();
const uploadsByChatCache = new Map<number, UploadProgressPayload[]>();
const uploadChatListeners = new Map<number, Set<() => void>>();

function rebuildChatUploadsCache(chatId: number): void {
  const list: UploadProgressPayload[] = [];
  for (const item of uploadsById.values()) {
    if (item.chat_id === chatId) {
      list.push(item);
    }
  }
  if (list.length === 0) {
    uploadsByChatCache.delete(chatId);
  } else {
    uploadsByChatCache.set(chatId, list);
  }
  const set = uploadChatListeners.get(chatId);
  if (set) set.forEach((cb) => cb());
}

export function upsertUploadProgress(payload: UploadProgressPayload): void {
  if (payload.phase === 'done') {
    removeUploadProgress(payload.upload_id);
    return;
  }
  const prev = uploadsById.get(payload.upload_id);
  uploadsById.set(payload.upload_id, payload);
  if (prev && prev.chat_id !== payload.chat_id) {
    rebuildChatUploadsCache(prev.chat_id);
  }
  rebuildChatUploadsCache(payload.chat_id);
}

export function removeUploadProgress(uploadId: string): void {
  const prev = uploadsById.get(uploadId);
  if (!prev) return;
  uploadsById.delete(uploadId);
  rebuildChatUploadsCache(prev.chat_id);
}

export function clearAllUploadProgress(): void {
  const affected = Array.from(uploadsByChatCache.keys());
  uploadsById.clear();
  uploadsByChatCache.clear();
  for (const cid of affected) {
    const set = uploadChatListeners.get(cid);
    if (set) set.forEach((cb) => cb());
  }
}

export function useChatActiveUploads(chatId: number | null | undefined): UploadProgressPayload[] {
  const cid = chatId ?? 0;
  return useSyncExternalStore(
    (cb) => {
      if (!cid) return () => {};
      let set = uploadChatListeners.get(cid);
      if (!set) {
        set = new Set();
        uploadChatListeners.set(cid, set);
      }
      set.add(cb);
      return () => {
        const cur = uploadChatListeners.get(cid);
        if (cur) {
          cur.delete(cb);
          if (cur.size === 0) uploadChatListeners.delete(cid);
        }
      };
    },
    () => (cid ? uploadsByChatCache.get(cid) ?? EMPTY_UPLOADS : EMPTY_UPLOADS)
  );
}

// =========================================================================
// 4. Chats Snapshot Store (avoids passing mutable chats array to memoized ChatView)
// =========================================================================

const EMPTY_CHATS: ChatRecord[] = [];
let chatsSnapshot: ChatRecord[] = EMPTY_CHATS;
let chatsByIdMap: Map<number, ChatRecord> = new Map();
const chatsSnapshotListeners = new Set<() => void>();

export function setChatsSnapshot(next: ChatRecord[]): void {
  if (chatsSnapshot === next) return;
  chatsSnapshot = next;
  const map = new Map<number, ChatRecord>();
  for (let i = 0; i < next.length; i++) {
    map.set(next[i].chat_id, next[i]);
  }
  chatsByIdMap = map;
  chatsSnapshotListeners.forEach((cb) => cb());
}

export function getChatsSnapshot(): ChatRecord[] {
  return chatsSnapshot;
}

export function getChatsByIdMap(): ReadonlyMap<number, ChatRecord> {
  return chatsByIdMap;
}

export function useChatsSnapshot(): ChatRecord[] {
  return useSyncExternalStore(
    (cb) => {
      chatsSnapshotListeners.add(cb);
      return () => {
        chatsSnapshotListeners.delete(cb);
      };
    },
    () => chatsSnapshot
  );
}

// =========================================================================
// 5. Blocked Peers Store (for shadow_ban_blocked_users)
// =========================================================================

const BLOCKED_PEERS_STORAGE_KEY = 'mirage_blocked_peers_v1';

function readBlockedPeers(): Set<number> {
  if (typeof window === 'undefined' || passcodeCacheBlocked) return new Set();
  try {
    const raw = localStorage.getItem(BLOCKED_PEERS_STORAGE_KEY);
    if (!raw) return new Set();
    const arr = JSON.parse(raw);
    return Array.isArray(arr) ? new Set(arr.map(Number).filter(Number.isFinite)) : new Set();
  } catch {
    return new Set();
  }
}

let blockedPeerIdsSet: Set<number> = readBlockedPeers();
const blockedPeerListeners = new Set<() => void>();

export function markPeerBlocked(peerId: number, blocked: boolean): void {
  if (!Number.isFinite(peerId)) return;
  const has = blockedPeerIdsSet.has(peerId);
  if (has === blocked) return;
  const next = new Set(blockedPeerIdsSet);
  if (blocked) next.add(peerId);
  else next.delete(peerId);
  blockedPeerIdsSet = next;
  if (typeof window !== 'undefined' && !passcodeCacheBlocked) {
    try {
      localStorage.setItem(BLOCKED_PEERS_STORAGE_KEY, JSON.stringify(Array.from(next)));
    } catch {
      // ignore
    }
  }
  blockedPeerListeners.forEach((cb) => cb());
}

export function useBlockedPeerIds(): Set<number> {
  return useSyncExternalStore(
    (cb) => {
      blockedPeerListeners.add(cb);
      return () => {
        blockedPeerListeners.delete(cb);
      };
    },
    () => blockedPeerIdsSet
  );
}
