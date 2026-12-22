import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
  AccountProfile,
  ChatRecord,
  GroupMemberRecord,
  MediaRecord,
  MessageRecord,
  MusicTrack,
  PeerInfoDetails,
  PeerPhotoRecord,
  ProfileBackdropInfo,
  StarGiftRecord,
  StoryItemRecord,
} from '../types/mirage';
import { LightboxMediaItem } from './MediaLightbox';
import { MirageApiClient } from '../api/mirageClient';
import { Avatar } from './Avatar';
import { CachedImg } from './CachedImg';
import { CustomScrollbar } from './CustomScrollbar';
import { GiftBackdropPattern } from './GiftBackdropPattern';
import { GiftCardTile, resolveGiftMediaUrls } from './GiftCardTile';
import { StickerPlayer, trimStickerAssetCache } from './StickerPlayer';
import { trimPatternMaskCache } from './GiftBackdropPattern';
import { VoiceNotePlayer } from './VoiceNotePlayer';
import { GiftDetailModal } from './GiftDetailModal';
import { ProfileColorEditorModal } from './ProfileColorEditorModal';
import { ProfileMusicPlaylistModal } from './ProfileMusicPlaylistModal';
import { StoryArchiveModal } from './StoryArchiveModal';
import { QrPeerTarget } from './QrProfileModal';
import { getCurrentUiLocale, useI18n } from '../utils/i18n';
import { SendGiftModal } from './SendGiftModal';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { ExtractedDominantTone, getDominantColorFromUrl } from '../utils/dominantColor';
import { downloadMediaFileSafe, openExternalUrl } from '../utils/openExternal';
import { useHorizontalDragScroll } from '../utils/useHorizontalDragScroll';
import { globalAudioStore } from '../audio/globalAudioStore';
import {
  computeLivePresence,
  lookupFallbackAlbumArt,
  usePresenceClock,
} from '../utils/presenceStatus';
import { useToast } from './LiquidToast';
import {
  IconBell,
  IconBellOff,
  IconBookmark,
  IconCamera,
  IconClose,
  IconCopy,
  IconDownload,
  IconEdit,
  IconFile,
  IconGift,
  IconHistory,
  IconMoreHorizontal,
  IconMusic,
  IconPalette,
  IconPause,
  IconPhone,
  IconPlay,
  IconPremiumBadge,
  IconQr,
  IconSearch,
  IconTrash,
  IconVerifiedBadge,
  IconVideo,
} from './Icons';

interface ProfileInspectorProps {
  chat: ChatRecord | null;
  profile: AccountProfile | null;
  profileMusic?: MusicTrack | null;
  profileBio?: string | null;
  profileBackdrop?: ProfileBackdropInfo | null;
  nameColor?: ProfileBackdropInfo | null;
  gifts?: StarGiftRecord[];
  messages?: MessageRecord[];
  apiClient: MirageApiClient | null;
  mode?: 'column' | 'modal';
  activeTrackId?: string | null;
  isTrackPlaying?: boolean;
  isTrackBuffering?: boolean;
  onAvatarUploaded?: (photoIdStr?: string | null) => void;
  onProfileStyleApplied?: (updated: {
    profileBackdrop?: ProfileBackdropInfo | null;
    nameColor?: ProfileBackdropInfo | null;
    bio?: string | null;
    fullName?: string;
    emojiStatusDoc?: string | null;
    username?: string | null;
  }) => void;
  onGiftVisibilityChanged?: (giftId: number, savedToProfile: boolean) => void;
  onClose: () => void;
  onSelectChat?: (chatId: number) => void;
  onOpenExternalPeer?: (peer: ChatRecord) => void;
  onOpenPeerProfile?: (userId: number, title?: string | null) => void;
  onLeaveChat?: (chatId: number, title: string, isChannel: boolean) => void;
  onBlockPeer?: (chatId: number, title: string) => void;
  onOpenSavedMessages?: () => void;
  onOpenQrModal?: (target: QrPeerTarget) => void;
  onOpenChat?: (chatId: number) => void;
  onPlayTrack?: (track: MusicTrack, queue?: MusicTrack[]) => void;
  onOpenMedia?: (
    url: string,
    kind?: string,
    fileName?: string,
    date?: number,
    galleryItems?: LightboxMediaItem[],
    initialIndex?: number
  ) => void;
  onTriggerChatSearch?: () => void;
  onStartCall?: (peerId: number, peerTitle: string, isVideo?: boolean) => void;
}

type InspectorTab = 'members' | 'media' | 'gifts' | 'stories' | 'files' | 'music' | 'voice' | 'links';

function formatInspectorDuration(secs?: number | null): string | null {
  if (!secs || secs <= 0) return null;
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s < 10 ? '0' : ''}${s}`;
}

const dateFormatterCache = new Map<string, Intl.DateTimeFormat>();
function formatInspectorDate(unixSec: number, withTime: boolean): string {
  const locale = getCurrentUiLocale();
  const key = `${locale}_${withTime ? 't' : 'd'}`;
  let fmt = dateFormatterCache.get(key);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(
      locale,
      withTime
        ? { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' }
        : { day: 'numeric', month: 'short' }
    );
    dateFormatterCache.set(key, fmt);
  }
  return fmt.format(new Date(unixSec * 1000));
}

const ProfileInspectorInner: React.FC<ProfileInspectorProps> = ({
  chat,
  profile,
  profileMusic = null,
  profileBio = null,
  profileBackdrop = null,
  nameColor = null,
  gifts = [],
  messages = [],
  apiClient,
  mode = 'modal',
  activeTrackId = null,
  isTrackPlaying = false,
  isTrackBuffering = false,
  onAvatarUploaded,
  onProfileStyleApplied,
  onGiftVisibilityChanged,
  onClose,
  onSelectChat,
  onOpenExternalPeer,
  onOpenPeerProfile,
  onLeaveChat,
  onBlockPeer,
  onOpenSavedMessages,
  onOpenQrModal,
  onOpenChat,
  onPlayTrack,
  onOpenMedia,
  onTriggerChatSearch,
  onStartCall,
}) => {
  const { showToast } = useToast();
  const { t, lang } = useI18n();
  const targetChatId = chat?.chat_id ?? profile?.user_id ?? profile?.saved_messages_chat_id ?? 0;
  const [activeTab, setActiveTab] = useState<InspectorTab>(() => (!chat ? 'gifts' : 'media'));
  const [giftsGridReady, setGiftsGridReady] = useState(false);
  useEffect(() => {
    setGiftsGridReady(false);
    const tId = window.setTimeout(() => setGiftsGridReady(true), 90);
    return () => window.clearTimeout(tId);
  }, [targetChatId]);
  const [showMoreMenu, setShowMoreMenu] = useState(false);
  const [peerInfo, setPeerInfo] = useState<PeerInfoDetails | null>(() =>
    chat && apiClient ? apiClient.peekCachedChatInfo(chat.chat_id) : null
  );
  const [peerGifts, setPeerGifts] = useState<StarGiftRecord[]>(() =>
    chat && apiClient ? apiClient.peekCachedPeerGifts(chat.chat_id) ?? [] : []
  );
  const [loadingGifts, setLoadingGifts] = useState<boolean>(false);
  const [selectedGift, setSelectedGift] = useState<StarGiftRecord | null>(null);
  const [chatMedia, setChatMedia] = useState<MediaRecord[]>([]);
  const [isMuted, setIsMuted] = useState(false);
  const [musicCoverFailed, setMusicCoverFailed] = useState(false);
  const [fallbackMusicCover, setFallbackMusicCover] = useState<string | null>(null);
  const [musicTone, setMusicTone] = useState<ExtractedDominantTone | null>(null);
  const [playlistOpen, setPlaylistOpen] = useState(false);
  const [playlistTracks, setPlaylistTracks] = useState<MusicTrack[]>([]);
  const [playlistLoading, setPlaylistLoading] = useState(false);
  const [sendGiftModalOpen, setSendGiftModalOpen] = useState(false);
  const nowSec = usePresenceClock(30000);
  const [audioSnap, setAudioSnap] = useState(() => globalAudioStore.getState());
  useEffect(() => {
    return globalAudioStore.subscribe((next) => {
      setAudioSnap((prev) =>
        prev.trackId === next.trackId &&
        prev.isPlaying === next.isPlaying &&
        prev.isBuffering === next.isBuffering
          ? prev
          : next
      );
    });
  }, []);
  const [uploadingAvatar, setUploadingAvatar] = useState(false);
  const [editorView, setEditorView] = useState<'info' | 'color' | null>(null);
  const [groupMembers, setGroupMembers] = useState<GroupMemberRecord[]>([]);
  const [loadingMembers, setLoadingMembers] = useState(false);
  const [peerPhotos, setPeerPhotos] = useState<PeerPhotoRecord[]>([]);
  const [sharedTabItems, setSharedTabItems] = useState<Record<string, MessageRecord[]>>({});
  const sharedTabItemsRef = useRef<Record<string, MessageRecord[]>>({});
  sharedTabItemsRef.current = sharedTabItems;
  const [sharedTabMeta, setSharedTabMeta] = useState<
    Record<string, { hasMore: boolean; nextOffsetId: number | null }>
  >({});
  const [loadingSharedTab, setLoadingSharedTab] = useState<string | null>(null);
  const [loadingMoreTab, setLoadingMoreTab] = useState<string | null>(null);
  const loadingMoreTabRef = useRef<string | null>(null);
  const loadMoreAbortRef = useRef<AbortController | null>(null);
  const [archiveStoriesCount, setArchiveStoriesCount] = useState<number>(0);
  const [pinnedStories, setPinnedStories] = useState<StoryItemRecord[]>([]);
  const [loadingStories, setLoadingStories] = useState<boolean>(false);
  const [storyArchiveOpen, setStoryArchiveOpen] = useState<boolean>(false);
  const sharedTabCacheRef = useRef<
    Map<string, { items: MessageRecord[]; hasMore: boolean; nextOffsetId: number | null }>
  >(new Map());

  useEffect(() => {
    const onRamTrim = () => {
      sharedTabCacheRef.current.clear();
    };
    window.addEventListener('mirage:ram-trim', onRamTrim);
    return () => window.removeEventListener('mirage:ram-trim', onRamTrim);
  }, []);

  const activePeerIdRef = useRef<number>(targetChatId);
  const bodyScrollRef = useRef<HTMLDivElement | null>(null);
  const tabPanelRef = useRef<HTMLDivElement | null>(null);
  const [tabPanelOffsetTop, setTabPanelOffsetTop] = useState<number>(240);
  const tabsRef = useRef<HTMLDivElement | null>(null);
  useHorizontalDragScroll(tabsRef, true);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);
  const moreBtnRef = useRef<HTMLButtonElement | null>(null);
  const avatarFileInputRef = useRef<HTMLInputElement | null>(null);
  activePeerIdRef.current = targetChatId;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (showMoreMenu) {
          e.preventDefault();
          e.stopPropagation();
          setShowMoreMenu(false);
          return;
        }
        if (!selectedGift && !playlistOpen && !sendGiftModalOpen && !storyArchiveOpen && !editorView) {
          onClose();
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, [
    onClose,
    selectedGift,
    showMoreMenu,
    playlistOpen,
    sendGiftModalOpen,
    storyArchiveOpen,
    editorView,
  ]);

  useEffect(() => {
    return () => {
      loadMoreAbortRef.current?.abort();
      loadMoreAbortRef.current = null;
      trimStickerAssetCache(false);
      trimPatternMaskCache();
    };
  }, []);

  useLayoutEffect(() => {
    if (activeTab !== 'gifts') {
      trimStickerAssetCache(false);
    }
    const scroller = bodyScrollRef.current;
    const panel = tabPanelRef.current;
    if (scroller && panel) {
      const top =
        panel.getBoundingClientRect().top -
        scroller.getBoundingClientRect().top +
        scroller.scrollTop;
      if (Number.isFinite(top) && top >= 0) {
        setTabPanelOffsetTop(top);
      }
    }
  }, [activeTab, targetChatId]);

  // Light-dismiss "Ещё" dropdown when clicking anywhere outside the menu or button
  useEffect(() => {
    if (!showMoreMenu) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (moreMenuRef.current?.contains(target)) return;
      if (moreBtnRef.current?.contains(target)) return;
      setShowMoreMenu(false);
    };
    window.addEventListener('mousedown', onPointerDown, true);
    return () => window.removeEventListener('mousedown', onPointerDown, true);
  }, [showMoreMenu]);

  useEffect(() => {
    const isGroupChatTarget = Boolean(
      chat && (chat.chat_type === 'group' || chat.chat_type === 'supergroup')
    );
    setIsMuted(Boolean(chat?.is_muted) || localStorage.getItem(`mirage_muted_${targetChatId}`) === '1');
    setActiveTab(
      !chat
        ? 'gifts'
        : isGroupChatTarget
          ? 'members'
          : 'media'
    );
    setShowMoreMenu(false);
    setSelectedGift(null);
    setSendGiftModalOpen(false);
    setStoryArchiveOpen(false);
    // Synchronous SWR seed from per-peer cache (0ms backdrop, music, bio & gifts; ZERO cross-chat bleed!)
    const swrInfo = chat && apiClient ? apiClient.peekCachedChatInfo(chat.chat_id) : null;
    const swrGifts = chat && apiClient ? apiClient.peekCachedPeerGifts(chat.chat_id) : null;
    setPeerInfo(swrInfo);
    setChatMedia([]);
    setPeerGifts(swrGifts ?? []);
    setGroupMembers([]);
    setPeerPhotos([]);
    setSharedTabItems({});
    setSharedTabMeta({});
    setLoadingSharedTab(null);
    setLoadingMoreTab(null);
    loadingMoreTabRef.current = null;
    loadMoreAbortRef.current?.abort();
    loadMoreAbortRef.current = null;

    if (!apiClient) {
      setLoadingGifts(false);
      setLoadingMembers(false);
      setLoadingStories(false);
      return;
    }

    const ac = new AbortController();
    const photoPeerId = chat?.chat_id ?? profile?.user_id ?? 0;
    const isSavedForPhotos = Boolean(profile && chat && chat.chat_id === profile.saved_messages_chat_id);
    if (photoPeerId !== 0 && !isSavedForPhotos) {
      apiClient
        .getPeerPhotos(photoPeerId, ac.signal)
        .then((list) => {
          if (!ac.signal.aborted && activePeerIdRef.current === targetChatId) {
            setPeerPhotos(list);
          }
        })
        .catch(() => {});
    }

    if (!chat) {
      setLoadingGifts(false);
      setLoadingMembers(false);
      if (profile?.user_id) {
        setLoadingStories(true);
        apiClient
          .getStoriesArchive(0, 20, ac.signal)
          .then((res) => {
            if (!ac.signal.aborted) {
              setArchiveStoriesCount(res.count || res.stories?.length || 0);
            }
          })
          .catch(() => {});
        apiClient
          .getPinnedStories(profile.user_id, 0, 40, ac.signal)
          .then((res) => {
            if (!ac.signal.aborted) {
              setPinnedStories(res.stories || []);
            }
          })
          .catch(() => {
            if (!ac.signal.aborted) setPinnedStories([]);
          })
          .finally(() => {
            if (!ac.signal.aborted) setLoadingStories(false);
          });
      } else {
        setLoadingStories(false);
      }
      return () => {
        ac.abort();
      };
    }

    const requestChatId = chat.chat_id;
    const isSavedPeer = Boolean(profile && chat.chat_id === profile.saved_messages_chat_id);
    setLoadingGifts(!isSavedPeer && swrGifts === null);
    setLoadingMembers(isGroupChatTarget);

    apiClient
      .getChatInfo(requestChatId, ac.signal)
      .then((res) => {
        if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
        setPeerInfo(res);
      })
      .catch(() => {
        if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
        setPeerInfo((prev) => prev ?? null);
      });

    apiClient
      .listChatMedia(requestChatId, undefined, 120, ac.signal)
      .then((res) => {
        if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
        setChatMedia(res);
      })
      .catch(() => {
        if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
        setChatMedia([]);
      });

    if (isGroupChatTarget) {
      apiClient
        .getChatParticipants(requestChatId, ac.signal)
        .then((res) => {
          if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
          setGroupMembers(res);
          setLoadingMembers(false);
        })
        .catch(() => {
          if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
          setGroupMembers([]);
          setLoadingMembers(false);
        });
    } else {
      setLoadingMembers(false);
    }

    if (!isSavedPeer) {
      apiClient
        .getPeerGifts(requestChatId, ac.signal)
        .then((res) => {
          if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
          setPeerGifts(res);
          setLoadingGifts(false);
        })
        .catch(() => {
          if (ac.signal.aborted || activePeerIdRef.current !== requestChatId) return;
          setPeerGifts((prev) => prev);
          setLoadingGifts(false);
        });
    } else {
      setLoadingGifts(false);
    }

    return () => {
      ac.abort();
    };
  }, [apiClient, chat?.chat_id, targetChatId]);

  // On-demand MTProto search for Shared Media / Files / Links / Music / Voice tabs (200 per page + cached)
  useEffect(() => {
    if (!apiClient || !chat) return;
    if (activeTab === 'gifts' || activeTab === 'members' || activeTab === 'stories') return;
    const reqChatId = chat.chat_id;
    const cacheKey = `${reqChatId}:${activeTab}`;
    const cached = sharedTabCacheRef.current.get(cacheKey);
    if (cached) {
      setSharedTabItems((prev) => ({ ...prev, [activeTab]: cached.items }));
      setSharedTabMeta((prev) => ({
        ...prev,
        [activeTab]: { hasMore: cached.hasMore, nextOffsetId: cached.nextOffsetId },
      }));
      setLoadingSharedTab(null);
      return;
    }
    const ac = new AbortController();
    setLoadingSharedTab(activeTab);
    apiClient
      .getChatSharedTab(reqChatId, activeTab, 200, 0, ac.signal)
      .then((res) => {
        if (ac.signal.aborted || activePeerIdRef.current !== reqChatId) return;
        const rows = res.items || [];
        const last = rows[rows.length - 1];
        const nextOffsetId = res.next_offset_id ?? (last ? last.message_id : null);
        const entry = {
          items: rows,
          hasMore: Boolean(res.has_more),
          nextOffsetId,
        };
        if (rows.length > 0) {
          sharedTabCacheRef.current.set(cacheKey, entry);
          if (sharedTabCacheRef.current.size > 12) {
            const oldest = sharedTabCacheRef.current.keys().next().value;
            if (oldest !== undefined) sharedTabCacheRef.current.delete(oldest);
          }
        }
        setSharedTabItems((prev) => ({ ...prev, [activeTab]: rows }));
        setSharedTabMeta((prev) => ({
          ...prev,
          [activeTab]: { hasMore: entry.hasMore, nextOffsetId: entry.nextOffsetId },
        }));
      })
      .catch(() => {})
      .finally(() => {
        if (!ac.signal.aborted) {
          setLoadingSharedTab((cur) => (cur === activeTab ? null : cur));
        }
      });
    return () => {
      ac.abort();
    };
  }, [apiClient, chat?.chat_id, activeTab]);

  const loadMoreSharedTab = () => {
    if (!apiClient || !chat) return;
    if (activeTab === 'gifts' || activeTab === 'members' || activeTab === 'stories') return;
    const meta = sharedTabMeta[activeTab];
    if (!meta || !meta.hasMore || !meta.nextOffsetId) return;
    if (loadingMoreTabRef.current === activeTab) return;
    const reqChatId = chat.chat_id;
    const tab = activeTab;
    loadMoreAbortRef.current?.abort();
    const ac = new AbortController();
    loadMoreAbortRef.current = ac;
    loadingMoreTabRef.current = tab;
    setLoadingMoreTab(tab);
    apiClient
      .getChatSharedTab(reqChatId, tab, 200, meta.nextOffsetId, ac.signal)
      .then((res) => {
        if (ac.signal.aborted || activePeerIdRef.current !== reqChatId) return;
        const incoming = res.items || [];
        const current = sharedTabItemsRef.current[tab] || [];
        const seen = new Set(current.map((m) => m.message_id));
        const merged = [...current];
        for (const item of incoming) {
          if (!seen.has(item.message_id)) {
            seen.add(item.message_id);
            merged.push(item);
          }
        }
        const last = merged[merged.length - 1];
        const nextOff = res.next_offset_id ?? (last ? last.message_id : null);
        const nextEntry = {
          items: merged,
          hasMore: Boolean(res.has_more) && incoming.length > 0,
          nextOffsetId: nextOff,
        };
        const tabKey = `${reqChatId}:${tab}`;
        sharedTabCacheRef.current.delete(tabKey);
        sharedTabCacheRef.current.set(tabKey, nextEntry);
        if (sharedTabCacheRef.current.size > 12) {
          const oldest = sharedTabCacheRef.current.keys().next().value;
          if (oldest !== undefined) sharedTabCacheRef.current.delete(oldest);
        }
        setSharedTabItems((prev) => ({ ...prev, [tab]: merged }));
        setSharedTabMeta((mPrev) => ({
          ...mPrev,
          [tab]: { hasMore: nextEntry.hasMore, nextOffsetId: nextEntry.nextOffsetId },
        }));
      })
      .catch(() => {})
      .finally(() => {
        if (loadMoreAbortRef.current === ac) {
          loadMoreAbortRef.current = null;
        }
        loadingMoreTabRef.current = null;
        setLoadingMoreTab((cur) => (cur === tab ? null : cur));
      });
  };

  const isSavedChat = Boolean(
    chat && profile && chat.chat_id === profile.saved_messages_chat_id
  );
  // STRICT: Saved Messages ("Избранное") is cloud notes, NOT own personal profile!
  const isSelfProfile = !chat;
  const isGroupOrSupergroup = Boolean(
    chat && (chat.chat_type === 'group' || chat.chat_type === 'supergroup')
  );
  const isBroadcastChannel = Boolean(chat && chat.chat_type === 'channel');

  const title = isSavedChat
    ? 'Избранное'
    : peerInfo?.title || chat?.title || profile?.full_name || 'Мой профиль';
  const username = isSavedChat
    ? ''
    : peerInfo?.username ?? chat?.username ?? (!chat ? profile?.username : '') ?? '';
  const bioText = isSavedChat
    ? null
    : peerInfo?.bio || (!chat ? (profileBio || profile?.bio) : null) || null;
  const phoneText = isSavedChat
    ? null
    : peerInfo?.phone || (!chat ? profile?.phone_masked : null) || null;
  const effectiveProfileMusic = isSavedChat
    ? null
    : peerInfo?.profile_music || (!chat ? profileMusic : null) || null;
  const effectiveDcLabel =
    peerInfo?.dc_label ||
    (!chat ? profile?.dc_label || (profile?.dc_id ? `DC${profile.dc_id}` : null) : null);
  const currentQrTarget: QrPeerTarget = {
    id: targetChatId,
    title,
    username: username || null,
    dcLabel: effectiveDcLabel,
    chatType: chat?.chat_type || 'private',
  };
  const effTrackId = audioSnap.trackId ?? activeTrackId;
  const effPlaying = audioSnap.trackId ? audioSnap.isPlaying : isTrackPlaying;
  const effBuffering = audioSnap.trackId ? audioSnap.isBuffering : isTrackBuffering;
  const isProfileMusicActive = Boolean(
    effectiveProfileMusic && effTrackId === effectiveProfileMusic.id
  );
  const isProfileMusicPlaying = isProfileMusicActive && effPlaying;
  const isProfileMusicBuffering = isProfileMusicActive && effBuffering;
  const profileMusicCoverUrl =
    effectiveProfileMusic?.cover_url && apiClient
      ? apiClient.resolveResourceUrl(effectiveProfileMusic.cover_url)
      : null;

  useEffect(() => {
    setMusicCoverFailed(false);
    setFallbackMusicCover(null);
    setMusicTone(null);
    if (!effectiveProfileMusic) return;
    let cancelled = false;
    if (profileMusicCoverUrl) {
      void getDominantColorFromUrl(profileMusicCoverUrl).then((tone) => {
        if (!cancelled && tone) setMusicTone(tone);
      });
    } else {
      void lookupFallbackAlbumArt(
        effectiveProfileMusic.artist,
        effectiveProfileMusic.title
      ).then((artUrl) => {
        if (cancelled || !artUrl) return;
        setFallbackMusicCover(artUrl);
        void getDominantColorFromUrl(artUrl).then((tone) => {
          if (!cancelled && tone) setMusicTone(tone);
        });
      });
    }
    return () => {
      cancelled = true;
    };
  }, [effectiveProfileMusic?.id, effectiveProfileMusic?.artist, effectiveProfileMusic?.title, profileMusicCoverUrl]);

  useEffect(() => {
    if (!musicCoverFailed || !effectiveProfileMusic || fallbackMusicCover) return;
    let cancelled = false;
    void lookupFallbackAlbumArt(
      effectiveProfileMusic.artist,
      effectiveProfileMusic.title
    ).then((artUrl) => {
      if (cancelled || !artUrl) return;
      setFallbackMusicCover(artUrl);
      void getDominantColorFromUrl(artUrl).then((tone) => {
        if (!cancelled && tone) setMusicTone(tone);
      });
    });
    return () => {
      cancelled = true;
    };
  }, [musicCoverFailed, effectiveProfileMusic, fallbackMusicCover]);

  const openProfilePlaylist = () => {
    const seed = effectiveProfileMusic ? [effectiveProfileMusic] : [];
    setPlaylistTracks(seed);
    setPlaylistOpen(true);
    if (!apiClient || !targetChatId) return;
    setPlaylistLoading(true);
    void apiClient
      .getPeerSavedMusic(targetChatId)
      .then((list) => {
        if (activePeerIdRef.current !== targetChatId) return;
        if (list.length > 0) {
          setPlaylistTracks(list);
        } else if (seed.length > 0) {
          setPlaylistTracks(seed);
        }
      })
      .catch(() => {})
      .finally(() => {
        setPlaylistLoading(false);
      });
  };

  const handleAvatarFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file || !apiClient || uploadingAvatar) return;
    setUploadingAvatar(true);
    try {
      const res = await apiClient.uploadProfileAvatar(file);
      onAvatarUploaded?.(res.photo_id_str ?? null);
      showToast('Фото профиля обновлено', 'success');
    } catch {
      showToast('Не удалось обновить фото профиля', 'danger');
    } finally {
      setUploadingAvatar(false);
    }
  };

  // Fix self profile avatar: NEVER mark own profile as Saved bookmark, and use immutable photo_id_str!
  const avatarUrl =
    chat && apiClient
      ? apiClient.getChatAvatarUrl(chat.chat_id, chat.photo_id_str ?? chat.photo_id, 'big')
      : apiClient && profile?.user_id
        ? apiClient.getChatAvatarUrl(profile.user_id, profile.photo_id_str, 'big')
        : apiClient?.getProfileAvatarUrl('big') || null;
  const avatarPlaceholder = chat
    ? chat.avatar_stripped_thumb
    : profile?.avatar_stripped_thumb || null;

  const rawEmojiStatusDoc =
    peerInfo?.emoji_status_doc_id_str ||
    chat?.emoji_status_doc_id_str ||
    (!chat ? profile?.emoji_status_doc_id_str : null) ||
    null;
  const targetIsPremium =
    !isSavedChat &&
    (chat ? Boolean(peerInfo?.is_premium ?? chat.is_premium) : Boolean(profile?.is_premium));
  const emojiStatusDoc = !isSavedChat && targetIsPremium ? rawEmojiStatusDoc : null;

  const isPrivateUser = Boolean(chat && chat.chat_type === 'private' && !chat.is_bot && !isSavedChat);
  const livePresence = computeLivePresence(
    chat
      ? {
          chat_id: chat.chat_id,
          chat_type: chat.chat_type,
          is_bot: peerInfo?.is_bot ?? chat.is_bot,
          is_online: peerInfo?.is_online ?? chat.is_online,
          last_seen_text: peerInfo?.last_seen_text ?? chat.last_seen_text,
          status_was_online_at: peerInfo?.status_was_online_at ?? chat.status_was_online_at,
          status_online_expires_at:
            peerInfo?.status_online_expires_at ?? chat.status_online_expires_at,
        }
      : null,
    nowSec,
    profile?.user_id
  );
  const isUserOnline = isPrivateUser && livePresence.isOnline;

  const isAudioRecord = (kind: string) => kind === 'audio';
  const isVoiceRecord = (kind: string) => kind === 'voice';
  const isDocRecord = (kind: string) => kind === 'document';
  const isVisualRecord = (kind: string) =>
    kind === 'photo' || kind === 'video' || kind === 'gif' || kind === 'round_video';

  const resolveRecordMediaUrl = (m: MediaRecord): string => {
    if (!apiClient) return '';
    return m.id > 0
      ? apiClient.getMediaUrl(m.id)
      : apiClient.getMessageMediaUrl(m.chat_id, m.message_id);
  };

  const resolveStreamUrl = (m: MediaRecord): string => {
    const raw = resolveRecordMediaUrl(m);
    if (!apiClient || !raw) return raw;
    return apiClient.resolveStreamUrl(raw);
  };

  const visualMedia = useMemo(() => chatMedia.filter((m) => isVisualRecord(m.kind)), [chatMedia]);
  const fallbackVisualMsgs = useMemo(
    () =>
      visualMedia.length > 0
        ? []
        : messages.filter((m) => m.has_media && isVisualRecord(String(m.media_kind || ''))),
    [visualMedia.length, messages]
  );

  const fileItems = useMemo(() => chatMedia.filter((m) => isDocRecord(m.kind)), [chatMedia]);
  const musicItems = useMemo(() => chatMedia.filter((m) => isAudioRecord(m.kind)), [chatMedia]);
  const voiceItems = useMemo(() => chatMedia.filter((m) => isVoiceRecord(m.kind)), [chatMedia]);
  const linkMessages = useMemo(
    () =>
      messages.filter(
        (m) =>
          Boolean(m.web_page?.url) ||
          Boolean(m.entities?.some((e) => e.kind === 'url' || e.kind === 'text_url')) ||
          /https?:\/\/|t\.me\/|www\./i.test(m.text)
      ),
    [messages]
  );
  const displayGifts = isSavedChat
    ? []
    : isSelfProfile
      ? peerGifts.length > 0
        ? peerGifts
        : gifts
      : peerGifts;

  const remoteMedia = sharedTabItems['media'] || [];
  const remoteFiles = sharedTabItems['files'] || [];
  const remoteMusic = sharedTabItems['music'] || [];
  const remoteVoices = sharedTabItems['voice'] || [];
  const remoteLinks = sharedTabItems['links'] || [];
  const displayLinks = remoteLinks.length > 0 ? remoteLinks : linkMessages;
  const mediaTotalCount =
    remoteMedia.length > 0
      ? remoteMedia.length
      : visualMedia.length > 0
        ? visualMedia.length
        : fallbackVisualMsgs.length;
  const giftRowHeight = mode === 'modal' ? 138 : 118;

  const activeVirtualRowCount =
    activeTab === 'members'
      ? groupMembers.length
      : activeTab === 'media'
        ? Math.ceil(mediaTotalCount / 3)
        : activeTab === 'gifts'
          ? Math.ceil(displayGifts.length / 3)
          : activeTab === 'files'
            ? remoteFiles.length > 0
              ? remoteFiles.length
              : fileItems.length
            : activeTab === 'music'
              ? remoteMusic.length > 0
                ? remoteMusic.length
                : musicItems.length
              : activeTab === 'voice'
                ? remoteVoices.length > 0
                  ? remoteVoices.length
                  : voiceItems.length
                : activeTab === 'links'
                  ? displayLinks.length
                  : 0;

  const tabVirtualizer = useVirtualizer({
    count: activeVirtualRowCount,
    getScrollElement: () => bodyScrollRef.current,
    estimateSize: () =>
      activeTab === 'gifts'
        ? giftRowHeight
        : activeTab === 'media'
          ? mode === 'modal'
            ? 148
            : 108
          : activeTab === 'voice'
            ? 82
            : activeTab === 'links'
              ? 74
              : 54,
    overscan: activeTab === 'gifts' ? 1 : 3,
    scrollMargin: tabPanelOffsetTop,
    getItemKey: (idx) => `${activeTab}:${targetChatId}:${idx}`,
  });

  // Keep profile tabs anchored to the left edge so prepended "Подарки" / "Участники" NEVER scroll off-screen left!
  useLayoutEffect(() => {
    const resetLeft = () => {
      if (tabsRef.current) {
        tabsRef.current.scrollLeft = 0;
      }
    };
    resetLeft();
    const raf = window.requestAnimationFrame(resetLeft);
    return () => window.cancelAnimationFrame(raf);
  }, [targetChatId, displayGifts.length, groupMembers.length, activeTab === 'gifts']);

  // Strictly follow server-provided profile_backdrop (from User.emoji_status Collectible or User.profile_color).
  // Never synthesize a profile backdrop from unequipped saved gifts!
  const activeBackdrop: ProfileBackdropInfo | null = isSavedChat
    ? null
    : peerInfo?.profile_backdrop ??
      chat?.profile_backdrop ??
      (!chat ? (profileBackdrop ?? profile?.profile_backdrop ?? null) : null);

  // Only show floating gifts around avatar when explicitly pinned_to_top by the user (matching Telegram Desktop).
  const floatingGifts = useMemo(
    () =>
      displayGifts
        .filter((g) => g.is_unique && g.saved_to_profile && g.pinned_to_top)
        .slice(0, 3),
    [displayGifts]
  );

  const heroBackdropStyle = useMemo<React.CSSProperties | undefined>(() => {
    const colors = activeBackdrop?.bg_colors?.filter(Boolean) || [];
    if (colors.length >= 2) {
      return {
        background: `radial-gradient(circle at 50% 24%, ${colors[0]} 0%, ${colors[1]} 58%, color-mix(in oklab, ${colors[1]} 45%, var(--bg-elevated)) 100%)`,
      };
    }
    if (colors.length === 1) {
      return {
        background: `linear-gradient(180deg, ${colors[0]} 0%, color-mix(in oklab, ${colors[0]} 42%, var(--bg-elevated)) 100%)`,
      };
    }
    return undefined;
  }, [activeBackdrop]);

  const heroPatternUrl = useMemo(() => {
    if (!apiClient) return null;
    if (activeBackdrop?.background_emoji_id_str) {
      return apiClient.getDocumentUrl(activeBackdrop.background_emoji_id_str);
    }
    return null;
  }, [apiClient, activeBackdrop]);

  const heroPatternThumbUrl = useMemo(() => {
    if (!apiClient) return null;
    if (activeBackdrop?.background_emoji_id_str) {
      return apiClient.getDocumentThumbUrl(activeBackdrop.background_emoji_id_str);
    }
    return null;
  }, [apiClient, activeBackdrop]);

  const heroPatternColor =
    activeBackdrop?.accent_color || 'rgba(255, 255, 255, 0.34)';

  const toggleMute = async () => {
    const next = !isMuted;
    setIsMuted(next);
    localStorage.setItem(`mirage_muted_${targetChatId}`, next ? '1' : '0');
    if (apiClient && targetChatId) {
      try {
        await apiClient.muteChat(targetChatId, next);
      } catch {
        // keep optimistic local preference if offline
      }
    }
    showToast(next ? 'Уведомления чата отключены' : 'Уведомления включены', 'info');
  };

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      showToast(`Скопировано: ${label}`, 'success');
    } catch {
      showToast('Не удалось скопировать', 'danger');
    }
    setShowMoreMenu(false);
  };

  const participantLabel = chat?.chat_type === 'channel' ? 'подписчиков' : 'участников';
  const effectiveParticipants = peerInfo?.participants_count ?? chat?.participants_count ?? null;
  const statusLastSeen = livePresence.text || peerInfo?.last_seen_text || chat?.last_seen_text || null;
  const subtitleNode = !chat ? (
    <span style={{ color: 'var(--tg-accent)' }}>в сети</span>
  ) : isSavedChat ? (
    <span>облачные заметки</span>
  ) : isUserOnline ? (
    <span style={{ color: 'var(--tg-accent)' }}>в сети</span>
  ) : effectiveParticipants ? (
    <span>
      {effectiveParticipants.toLocaleString('ru-RU')} {participantLabel}
      {peerInfo?.online_count ? `, ${peerInfo.online_count} в сети` : ''}
    </span>
  ) : statusLastSeen ? (
    <span>{statusLastSeen}</span>
  ) : chat.is_bot ? (
    <span>бот</span>
  ) : username ? (
    <span>@{username}</span>
  ) : (
    <span>ID {targetChatId}</span>
  );

  const headerTitle = !chat
    ? 'Мой профиль'
    : chat.chat_type === 'channel'
      ? 'Информация о канале'
      : chat.chat_type === 'group' || chat.chat_type === 'supergroup'
        ? 'Информация о группе'
        : 'Информация';

  const inspectorInner = (
    <>
      {/* Hidden input for uploading a new profile avatar on self profile */}
      {isSelfProfile && (
        <input
          ref={avatarFileInputRef}
          type="file"
          accept="image/png,image/jpeg,image/webp"
          style={{ display: 'none' }}
          onChange={(e) => void handleAvatarFileSelected(e)}
        />
      )}

      {/* Top Header + Hero with Telegram Premium Profile Color & Floating Collectible Gifts */}
      <div
        className={`td-profile-hero ${heroBackdropStyle ? 'has-custom-backdrop' : ''}`}
        style={heroBackdropStyle}
      >
        {heroPatternUrl && (
          <GiftBackdropPattern
            patternUrl={heroPatternUrl}
            patternThumbUrl={heroPatternThumbUrl}
            patternColor={heroPatternColor}
            variant="hero"
          />
        )}

        <div className="td-profile-hero-top" style={{ position: 'relative', zIndex: 2 }}>
          <span className="td-profile-modal-title">{headerTitle}</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            {isSelfProfile && (
              <button
                type="button"
                className="td-tool-ico-btn td-profile-hero-ico-btn"
                onClick={() => setEditorView('info')}
                title="Редактировать профиль и цвет"
                aria-label="Редактировать профиль"
              >
                <IconEdit size={16} />
              </button>
            )}
            <button
              type="button"
              className="td-tool-ico-btn td-profile-hero-ico-btn"
              onClick={onClose}
              aria-label="Закрыть панель информации"
            >
              <IconClose size={17} />
            </button>
          </div>
        </div>

        <div className="td-profile-hero-center" style={{ position: 'relative', zIndex: 2 }}>
          <div className="td-profile-avatar-stage">
            {/* Floating Collectible Gift(s) orbiting the avatar (matching Telegram Premium profile) */}
            {floatingGifts.map((fg, idx) => {
              const media = resolveGiftMediaUrls(fg, apiClient);
              return (
                <button
                  key={`fg_${fg.id}`}
                  type="button"
                  className={`td-profile-floating-gift slot-${idx}`}
                  style={{
                    '--gift-halo': media.center || 'rgba(82, 168, 255, 0.45)',
                  } as React.CSSProperties}
                  title={`${fg.title}${fg.unique_number ? ` #${fg.unique_number}` : ''}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    setSelectedGift(fg);
                  }}
                >
                  <StickerPlayer
                    src={media.stickerSrc}
                    fallbackSrc={media.stickerThumbSrc}
                    format="auto"
                    emoji={fg.emoji || '🎁'}
                    size={30}
                    playMode="once"
                  />
                </button>
              );
            })}
            {floatingGifts.length === 0 && activeBackdrop?.gift_emoji_id_str && apiClient && (
              <span className="td-profile-floating-gift slot-0" aria-hidden="true">
                <StickerPlayer
                  src={apiClient.getDocumentUrl(activeBackdrop.gift_emoji_id_str)}
                  fallbackSrc={apiClient.getDocumentThumbUrl(activeBackdrop.gift_emoji_id_str)}
                  format="auto"
                  emoji="✨"
                  size={28}
                  playMode="once"
                />
              </span>
            )}

            <button
              type="button"
              className="td-profile-avatar-btn"
              title={avatarUrl ? 'Открыть фотографию' : title}
              onClick={() => {
                if (!isSavedChat && onOpenMedia) {
                  if (peerPhotos.length > 0 && apiClient) {
                    const items: LightboxMediaItem[] = peerPhotos.map((ph, idx) => ({
                      url: apiClient.resolveResourceUrl(ph.url),
                      thumbUrl: apiClient.resolveResourceUrl(ph.thumb_url),
                      kind: 'avatar',
                      fileName: `${title} · Фотография ${idx + 1} из ${peerPhotos.length}`,
                      date: ph.date,
                    }));
                    onOpenMedia(items[0].url, 'avatar', items[0].fileName, peerPhotos[0].date, items, 0);
                  } else if (avatarUrl) {
                    onOpenMedia(avatarUrl, 'avatar', title);
                  }
                }
              }}
            >
              <Avatar
                src={avatarUrl}
                placeholderThumb={avatarPlaceholder}
                idSeed={chat?.chat_id || profile?.user_id || 1}
                title={title}
                size={84}
                isSaved={isSavedChat}
                isOnline={isUserOnline}
              />
            </button>

            {isSelfProfile && (
              <button
                type="button"
                className="td-profile-avatar-edit-btn"
                title={uploadingAvatar ? 'Загрузка...' : 'Изменить фото профиля'}
                aria-label="Изменить фото профиля"
                disabled={uploadingAvatar}
                onClick={(e) => {
                  e.stopPropagation();
                  avatarFileInputRef.current?.click();
                }}
              >
                <IconCamera size={13} />
              </button>
            )}
          </div>

          <div className="td-profile-name-row">
            {renderTextWithAppleEmojis(title, 17, `pn_${targetChatId}`)}
            {!isSavedChat &&
              (peerInfo?.verified ||
                chat?.is_verified ||
                emojiStatusDoc ||
                targetIsPremium) && (
                <span className="td-profile-inline-badge">
                  {(peerInfo?.verified || chat?.is_verified) && <IconVerifiedBadge size={16} />}
                  {emojiStatusDoc && apiClient ? (
                    <StickerPlayer
                      src={apiClient.getDocumentUrl(emojiStatusDoc)}
                      fallbackSrc={apiClient.getDocumentThumbUrl(emojiStatusDoc)}
                      format="auto"
                      emoji="✨"
                      size={18}
                      playMode="once"
                    />
                  ) : (
                    targetIsPremium && <IconPremiumBadge size={15} />
                  )}
                </span>
              )}
          </div>
          <div className="td-profile-sub">{subtitleNode}</div>
        </div>

        {/* Context-Aware Action Tiles */}
        <div className="td-profile-actions-row" style={{ position: 'relative', zIndex: 3 }}>
          {!chat ? (
            <>
              <button
                type="button"
                className="td-profile-action-tile"
                onClick={() => {
                  setShowMoreMenu(false);
                  onClose();
                  onOpenSavedMessages?.();
                }}
              >
                <IconBookmark size={16} />
                <span>Избранное</span>
              </button>
              <button
                type="button"
                className="td-profile-action-tile"
                onClick={() => {
                  setShowMoreMenu(false);
                  onOpenQrModal?.(currentQrTarget);
                }}
              >
                <IconQr size={16} />
                <span>QR-код</span>
              </button>
              <button
                type="button"
                className="td-profile-action-tile"
                onClick={() =>
                  void copyText(
                    username ? `https://t.me/${username}` : String(targetChatId),
                    username ? `t.me/${username}` : `ID ${targetChatId}`
                  )
                }
              >
                <IconCopy size={16} />
                <span>Ссылка</span>
              </button>
              <button
                ref={moreBtnRef}
                type="button"
                className="td-profile-action-tile"
                onClick={() => setShowMoreMenu((prev) => !prev)}
              >
                <IconMoreHorizontal size={16} />
                <span>Ещё</span>
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="td-profile-action-tile"
                onClick={() => {
                  setShowMoreMenu(false);
                  if (onTriggerChatSearch) onTriggerChatSearch();
                  else showToast('Поиск доступен в шапке чата', 'info');
                }}
              >
                <IconSearch size={16} />
                <span>Поиск</span>
              </button>

              <button
                type="button"
                className="td-profile-action-tile"
                onClick={() => {
                  setShowMoreMenu(false);
                  void toggleMute();
                }}
              >
                {isMuted ? <IconBellOff size={16} /> : <IconBell size={16} />}
                <span>{isMuted ? 'Вкл. звук' : 'Без звука'}</span>
              </button>

              {isPrivateUser && onStartCall ? (
                <button
                  type="button"
                  className="td-profile-action-tile"
                  onClick={() => {
                    setShowMoreMenu(false);
                    onStartCall(chat.chat_id, title, false);
                  }}
                >
                  <IconPhone size={16} />
                  <span>Звонок</span>
                </button>
              ) : (
                <button
                  type="button"
                  className="td-profile-action-tile"
                  onClick={() =>
                    void copyText(
                      username ? `https://t.me/${username}` : String(targetChatId),
                      username ? `t.me/${username}` : `ID ${targetChatId}`
                    )
                  }
                >
                  <IconCopy size={16} />
                  <span>Ссылка</span>
                </button>
              )}

              <button
                ref={moreBtnRef}
                type="button"
                className="td-profile-action-tile"
                onClick={() => setShowMoreMenu((prev) => !prev)}
              >
                <IconMoreHorizontal size={16} />
                <span>Ещё</span>
              </button>
            </>
          )}

          {showMoreMenu && (
            <div
              ref={moreMenuRef}
              className="ios-context-menu"
              style={{ position: 'absolute', top: 'calc(100% + 4px)', right: 8, zIndex: 50 }}
            >
              {isSelfProfile && (
                <>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setShowMoreMenu(false);
                      setEditorView('color');
                    }}
                  >
                    <IconPalette size={14} />
                    <span>Цвет имени и профиля</span>
                  </button>
                  <button
                    type="button"
                    className="ios-context-item"
                    onClick={() => {
                      setShowMoreMenu(false);
                      avatarFileInputRef.current?.click();
                    }}
                  >
                    <IconCamera size={14} />
                    <span>Изменить фото профиля</span>
                  </button>
                </>
              )}
              {isPrivateUser && onStartCall && chat && (
                <button
                  type="button"
                  className="ios-context-item"
                  onClick={() => {
                    setShowMoreMenu(false);
                    onStartCall(chat.chat_id, title, true);
                  }}
                >
                  <IconVideo size={14} />
                  <span>Видеозвонок</span>
                </button>
              )}
              <button
                type="button"
                className="ios-context-item"
                onClick={() =>
                  void copyText(
                    username ? `@${username}` : String(targetChatId),
                    username ? `@${username}` : `ID ${targetChatId}`
                  )
                }
              >
                <IconCopy size={14} />
                <span>Копировать {username ? '@username' : 'ID'}</span>
              </button>
              {onOpenQrModal && (
                <button
                  type="button"
                  className="ios-context-item"
                  onClick={() => {
                    setShowMoreMenu(false);
                    onOpenQrModal(currentQrTarget);
                  }}
                >
                  <IconQr size={14} />
                  <span>QR-код</span>
                </button>
              )}
              {isPrivateUser && chat && !isSelfProfile && !isSavedChat && (
                <button
                  type="button"
                  className="ios-context-item"
                  onClick={() => {
                    setShowMoreMenu(false);
                    setSendGiftModalOpen(true);
                  }}
                >
                  <IconGift size={14} />
                  <span>Отправить подарок</span>
                </button>
              )}
              {isPrivateUser && chat && onBlockPeer && (
                <button
                  type="button"
                  className="ios-context-item danger"
                  onClick={() => {
                    setShowMoreMenu(false);
                    onBlockPeer(chat.chat_id, title);
                  }}
                >
                  <IconTrash size={14} />
                  <span>Заблокировать</span>
                </button>
              )}
              {(isGroupOrSupergroup || isBroadcastChannel) && chat && onLeaveChat && (
                <button
                  type="button"
                  className="ios-context-item danger"
                  onClick={() => {
                    setShowMoreMenu(false);
                    onLeaveChat(chat.chat_id, title, isBroadcastChannel);
                  }}
                >
                  <IconTrash size={14} />
                  <span>{isBroadcastChannel ? 'Покинуть канал' : 'Покинуть группу'}</span>
                </button>
              )}
            </div>
          )}
        </div>
      </div>

      <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0, position: 'relative', display: 'flex', flexDirection: 'column' }}>
        <div
          ref={bodyScrollRef}
          className="td-profile-body ios-scroll"
          onScroll={(e) => {
            const el = e.currentTarget;
            if (el.scrollHeight - el.scrollTop - el.clientHeight < 360) {
              if (
                !isSelfProfile &&
                (activeTab === 'media' ||
                  activeTab === 'files' ||
                  activeTab === 'links' ||
                  activeTab === 'music' ||
                  activeTab === 'voice')
              ) {
                loadMoreSharedTab();
              }
            }
          }}
        >
          {/* Profile Music Band (with clean full-bleed cover art + dynamic dominant-color background) */}
          {effectiveProfileMusic && (
            <div
              className={`td-profile-band td-profile-music-band ${musicTone ? 'has-dynamic-tone' : ''} ${isProfileMusicPlaying ? 'is-playing' : ''} ${isProfileMusicBuffering ? 'is-buffering' : ''}`}
              style={
                musicTone
                  ? ({
                      '--music-band-bg': musicTone.bg,
                      '--music-band-bg-hover': musicTone.bgHover,
                      '--music-band-accent': musicTone.accent,
                    } as React.CSSProperties)
                  : undefined
              }
              onClick={openProfilePlaylist}
              role="button"
              tabIndex={0}
              title="Открыть плейлист профиля"
            >
              <span
                className="td-profile-music-badge"
                onClick={(e) => {
                  e.stopPropagation();
                  onPlayTrack?.(effectiveProfileMusic);
                }}
                title={isProfileMusicPlaying ? 'Пауза' : 'Воспроизвести'}
              >
                {profileMusicCoverUrl && !musicCoverFailed ? (
                  <CachedImg
                    src={profileMusicCoverUrl}
                    alt=""
                    className="td-profile-music-cover-img"
                    onResolveError={() => setMusicCoverFailed(true)}
                  />
                ) : fallbackMusicCover ? (
                  <img
                    src={fallbackMusicCover}
                    alt=""
                    className="td-profile-music-cover-img"
                    decoding="async"
                  />
                ) : (
                  <IconMusic size={15} />
                )}
                {isProfileMusicPlaying && (
                  <span className="td-music-cover-overlay" aria-hidden="true">
                    <span className="td-eq-bars">
                      <i />
                      <i />
                      <i />
                    </span>
                  </span>
                )}
              </span>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div
                  className="td-profile-row-val td-profile-music-title"
                  style={{
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    color: !musicTone && isProfileMusicActive ? 'var(--tg-accent)' : undefined,
                  }}
                >
                  {effectiveProfileMusic.title}
                </div>
                <div className="td-profile-row-lbl td-profile-music-sub" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                  {isProfileMusicBuffering
                    ? 'Загрузка трека...'
                    : isProfileMusicPlaying
                      ? `Воспроизводится · ${effectiveProfileMusic.artist}`
                      : effectiveProfileMusic.artist}
                </div>
              </div>
              <button
                type="button"
                className="td-profile-music-play-ico"
                onClick={(e) => {
                  e.stopPropagation();
                  onPlayTrack?.(effectiveProfileMusic);
                }}
                aria-label={isProfileMusicPlaying ? 'Пауза' : 'Воспроизвести'}
                title={isProfileMusicPlaying ? 'Пауза' : 'Воспроизвести'}
                style={{ background: 'transparent', border: 'none', padding: 0, cursor: 'pointer' }}
              >
                {isProfileMusicBuffering ? (
                  <span className="td-mini-spinner" aria-hidden="true" />
                ) : isProfileMusicPlaying ? (
                  <IconPause size={15} />
                ) : (
                  <IconPlay size={15} />
                )}
              </button>
            </div>
          )}

          {/* Personal Channel Row (with real channel avatar!) */}
          {peerInfo?.personal_channel_title && (
            <div
              className="td-profile-band td-profile-channel-band"
              onClick={() => {
                if (!peerInfo.personal_channel_id) return;
                if (onOpenExternalPeer) {
                  onOpenExternalPeer({
                    chat_id: peerInfo.personal_channel_id,
                    chat_type: 'channel',
                    title: peerInfo.personal_channel_title || 'Канал',
                    username: null,
                    unread_count: 0,
                    last_message_id: null,
                    last_message_preview: peerInfo.personal_channel_last_post || null,
                    last_message_date: null,
                    updated_at: Math.floor(Date.now() / 1000),
                    is_pinned: false,
                    is_archived: false,
                    is_muted: false,
                    can_send_messages: false,
                    is_member: false,
                    participants_count: peerInfo.personal_channel_subscribers ?? null,
                    photo_id_str: peerInfo.personal_channel_photo_id_str ?? null,
                  });
                  if (mode === 'modal') onClose();
                } else if (onSelectChat) {
                  onSelectChat(peerInfo.personal_channel_id);
                }
              }}
              role="button"
              tabIndex={0}
            >
              <Avatar
                src={
                  apiClient && peerInfo.personal_channel_id
                    ? apiClient.getChatAvatarUrl(
                        peerInfo.personal_channel_id,
                        peerInfo.personal_channel_photo_id_str,
                        'small'
                      )
                    : null
                }
                idSeed={peerInfo.personal_channel_id || 1}
                title={peerInfo.personal_channel_title}
                size={36}
              />
              <div style={{ minWidth: 0, flex: 1 }}>
                <div className="td-profile-row-val" style={{ display: 'flex', justifyContent: 'space-between', gap: 6 }}>
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {renderTextWithAppleEmojis(peerInfo.personal_channel_title, 14, 'pch_title')}
                  </span>
                  {peerInfo.personal_channel_subscribers != null && (
                    <span className="td-profile-row-lbl" style={{ flexShrink: 0 }}>
                      {peerInfo.personal_channel_subscribers.toLocaleString('ru-RU')} подп.
                    </span>
                  )}
                </div>
                {peerInfo.personal_channel_last_post && (
                  <div className="td-profile-row-lbl" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                    {renderTextWithAppleEmojis(peerInfo.personal_channel_last_post, 13, 'pch_post')}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* Flat Info Rows */}
          <div className="td-profile-info-list">
            {phoneText && (
              <div
                className="td-profile-info-row clickable"
                onClick={() => void copyText(phoneText, phoneText)}
              >
                <div className="td-profile-row-val" style={{ userSelect: 'text' }}>{phoneText}</div>
                <div className="td-profile-row-lbl">Телефон</div>
              </div>
            )}

            {bioText && (
              <div className="td-profile-info-row">
                <div className="td-profile-row-val" style={{ whiteSpace: 'pre-wrap', userSelect: 'text' }}>
                  {bioText}
                </div>
                <div className="td-profile-row-lbl">
                  {chat?.chat_type === 'channel' || chat?.chat_type === 'group' || chat?.chat_type === 'supergroup'
                    ? 'Описание'
                    : 'О себе'}
                </div>
              </div>
            )}

            {username && (
              <div
                className="td-profile-info-row clickable"
                style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}
                onClick={() => void copyText(`@${username}`, `@${username}`)}
              >
                <div style={{ minWidth: 0 }}>
                  <div className="td-profile-row-val" style={{ userSelect: 'text', color: 'var(--tg-accent)' }}>
                    @{username}
                  </div>
                  <div className="td-profile-row-lbl">Имя пользователя</div>
                </div>
                {onOpenQrModal && (
                  <button
                    type="button"
                    className="td-tool-ico-btn"
                    onClick={(e) => {
                      e.stopPropagation();
                      onOpenQrModal(currentQrTarget);
                    }}
                    title="Показать QR-код"
                  >
                    <IconQr size={16} />
                  </button>
                )}
              </div>
            )}

            {peerInfo?.birthday && (
              <div className="td-profile-info-row">
                <div className="td-profile-row-val">{peerInfo.birthday}</div>
                <div className="td-profile-row-lbl">День рождения</div>
              </div>
            )}

            <div className="td-profile-info-row">
              <div className="td-profile-row-val" style={{ userSelect: 'text', fontVariantNumeric: 'tabular-nums' }}>
                {targetChatId}
              </div>
              <div className="td-profile-row-lbl">
                {effectiveDcLabel || 'ID'}
              </div>
            </div>
          </div>

          {isSelfProfile && (
            <div className="td-profile-self-links">
              <button
                type="button"
                className="td-profile-self-link-row"
                onClick={() => setActiveTab('gifts')}
              >
                <IconGift size={16} />
                <span className="td-profile-self-link-label">{t('prof_gifts')}</span>
                <span className="td-profile-self-link-count">{displayGifts.length}</span>
              </button>
              <button
                type="button"
                className="td-profile-self-link-row"
                onClick={() => setStoryArchiveOpen(true)}
              >
                <IconHistory size={16} />
                <span className="td-profile-self-link-label">{t('prof_story_archive')}</span>
                <span className="td-profile-self-link-count">{archiveStoriesCount}</span>
              </button>
            </div>
          )}

          {/* Flat Underlined Media Tabs (wheel + LMB drag-scrollable) */}
          <div
            ref={tabsRef}
            className="td-profile-tabs td-drag-scroll-strip"
          >
            {(isSelfProfile
              ? [
                  {
                    id: 'gifts' as const,
                    label:
                      displayGifts.length > 0
                        ? `${t('prof_gifts')} ${displayGifts.length}`
                        : t('prof_gifts'),
                  },
                  {
                    id: 'stories' as const,
                    label:
                      pinnedStories.length > 0
                        ? `${t('prof_stories')} ${pinnedStories.length}`
                        : t('prof_stories'),
                  },
                ]
              : [
                  ...(isGroupOrSupergroup
                    ? [
                        {
                          id: 'members' as const,
                          label:
                            groupMembers.length > 0
                              ? `${t('prof_members')} ${groupMembers.length}`
                              : t('prof_members'),
                        },
                      ]
                    : []),
                  ...(!isSavedChat &&
                  (displayGifts.length > 0 || (loadingGifts && (isPrivateUser || isBroadcastChannel)))
                    ? [
                        {
                          id: 'gifts' as const,
                          label:
                            displayGifts.length > 0
                              ? `${t('prof_gifts')} ${displayGifts.length}`
                              : t('prof_gifts'),
                        },
                      ]
                    : []),
                  { id: 'media' as const, label: t('prof_media') },
                  { id: 'files' as const, label: t('prof_files') },
                  { id: 'links' as const, label: t('prof_links') },
                  { id: 'music' as const, label: t('prof_music') },
                  { id: 'voice' as const, label: t('prof_voice') },
                ]
            ).map((tabItem) => (
              <button
                key={tabItem.id}
                type="button"
                className={`td-profile-tab ${activeTab === tabItem.id ? 'active' : ''}`}
                onClick={(e) => {
                  setShowMoreMenu(false);
                  setActiveTab(tabItem.id);
                  e.currentTarget.scrollIntoView({ behavior: 'smooth', inline: 'nearest', block: 'nearest' });
                }}
              >
                {tabItem.label}
              </button>
            ))}
          </div>

          {/* Tab Panels */}
          <div ref={tabPanelRef} className="td-profile-tab-panel">
            {activeTab === 'members' && (
              loadingMembers ? (
                <div className="td-profile-empty">Загрузка участников...</div>
              ) : groupMembers.length === 0 ? (
                <div className="td-profile-empty">Список участников недоступен</div>
              ) : (
                <div
                  className="td-flat-list"
                  style={{
                    position: 'relative',
                    width: '100%',
                    height: tabVirtualizer.getTotalSize(),
                  }}
                >
                  {tabVirtualizer.getVirtualItems().map((vRow) => {
                    const member = groupMembers[vRow.index];
                    if (!member) return null;
                    return (
                      <div
                        key={vRow.key}
                        ref={tabVirtualizer.measureElement}
                        data-index={vRow.index}
                        style={{
                          position: 'absolute',
                          top: 0,
                          left: 0,
                          width: '100%',
                          transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                        }}
                      >
                        <button
                          type="button"
                          className="td-flat-list-row clickable td-member-row-btn"
                          style={{ width: '100%' }}
                          onClick={() => {
                            if (onOpenPeerProfile) {
                              onOpenPeerProfile(member.user_id, member.full_name);
                            } else if (onSelectChat) {
                              onSelectChat(member.user_id);
                            }
                          }}
                        >
                          <Avatar
                            src={
                              apiClient
                                ? apiClient.getChatAvatarUrl(member.user_id, member.photo_id_str, 'small')
                                : null
                            }
                            idSeed={member.user_id}
                            title={member.full_name}
                            size={38}
                            isOnline={member.is_online}
                          />
                          <div style={{ minWidth: 0, flex: 1, textAlign: 'left' }}>
                            <div className="td-profile-row-val" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                {renderTextWithAppleEmojis(member.full_name, 14, `gm_${member.user_id}`)}
                              </span>
                              {member.is_premium && <IconPremiumBadge size={13} />}
                            </div>
                            <div
                              className="td-profile-row-lbl"
                              style={{ color: member.is_online ? 'var(--tg-accent)' : undefined }}
                            >
                              {member.status_text || (member.username ? `@${member.username}` : 'был(а) недавно')}
                            </div>
                          </div>
                          {member.role && (
                            <span className="td-member-role-badge">
                              {member.role === 'owner' ? 'владелец' : 'админ'}
                            </span>
                          )}
                        </button>
                      </div>
                    );
                  })}
                </div>
              )
            )}

            {activeTab === 'media' && (() => {
              if (loadingSharedTab === 'media' && visualMedia.length === 0 && remoteMedia.length === 0) {
                return <div className="td-profile-empty">Загрузка медиа...</div>;
              }
              if (mediaTotalCount === 0) {
                return <div className="td-profile-empty">Фото и видео пока нет</div>;
              }
              return (
                <div
                  style={{
                    position: 'relative',
                    width: '100%',
                    height: tabVirtualizer.getTotalSize(),
                  }}
                >
                  {tabVirtualizer.getVirtualItems().map((vRow) => {
                    const start = vRow.index * 3;
                    return (
                      <div
                        key={vRow.key}
                        ref={tabVirtualizer.measureElement}
                        data-index={vRow.index}
                        className="ios-inspector-grid"
                        style={{
                          position: 'absolute',
                          top: 0,
                          left: 0,
                          width: '100%',
                          padding: '1.5px 2px',
                          transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                        }}
                      >
                        {[0, 1, 2].map((colIdx) => {
                          const idx = start + colIdx;
                          if (remoteMedia.length > 0) {
                            const msg = remoteMedia[idx];
                            if (!msg) return null;
                            const thumbSrc = apiClient
                              ? apiClient.getMessageThumbUrl(msg.chat_id, msg.message_id)
                              : '';
                            const fullUrl = apiClient
                              ? apiClient.getMessageMediaUrl(msg.chat_id, msg.message_id)
                              : '';
                            const k = String(msg.media_kind || 'photo');
                            const isVid = k === 'video' || k === 'gif' || k === 'round_video';
                            const durBadge = formatInspectorDuration(msg.media_duration_secs);
                            return (
                              <div
                                key={`rm_${msg.chat_id}_${msg.message_id}`}
                                className="ios-inspector-media-thumb"
                                onClick={() =>
                                  onOpenMedia?.(fullUrl, k, msg.media_file_name || undefined, msg.sent_at)
                                }
                              >
                                <CachedImg src={thumbSrc} alt="" negativeOn404 />
                                {isVid && (
                                  <span className="td-thumb-video-badge">
                                    <IconPlay size={9} />
                                    <span>{k === 'gif' ? 'GIF' : durBadge || 'Видео'}</span>
                                  </span>
                                )}
                              </div>
                            );
                          }
                          if (visualMedia.length > 0) {
                            const m = visualMedia[idx];
                            if (!m) return null;
                            const thumbSrc = apiClient
                              ? apiClient.getMessageThumbUrl(m.chat_id, m.message_id)
                              : '';
                            const fullUrl = resolveRecordMediaUrl(m);
                            const isVid = m.kind === 'video' || m.kind === 'gif' || m.kind === 'round_video';
                            const durBadge = formatInspectorDuration(m.duration_secs);
                            return (
                              <div
                                key={`${m.chat_id}_${m.message_id}_${m.id}`}
                                className="ios-inspector-media-thumb"
                                onClick={() =>
                                  onOpenMedia?.(fullUrl, m.kind, m.original_name || undefined, m.saved_at)
                                }
                              >
                                <CachedImg src={thumbSrc} alt="" negativeOn404 />
                                {isVid && (
                                  <span className="td-thumb-video-badge">
                                    <IconPlay size={9} />
                                    <span>{m.kind === 'gif' ? 'GIF' : durBadge || 'Видео'}</span>
                                  </span>
                                )}
                              </div>
                            );
                          }
                          const msg = fallbackVisualMsgs[idx];
                          if (!msg) return null;
                          const thumbSrc = apiClient
                            ? apiClient.getMessageThumbUrl(msg.chat_id, msg.message_id)
                            : '';
                          const fullUrl = apiClient
                            ? apiClient.getMessageMediaUrl(msg.chat_id, msg.message_id)
                            : '';
                          return (
                            <div
                              key={msg.message_id}
                              className="ios-inspector-media-thumb"
                              onClick={() =>
                                onOpenMedia?.(
                                  fullUrl,
                                  String(msg.media_kind || 'photo'),
                                  msg.media_file_name || undefined,
                                  msg.sent_at
                                )
                              }
                            >
                              <CachedImg src={thumbSrc} alt="" negativeOn404 />
                            </div>
                          );
                        })}
                      </div>
                    );
                  })}
                </div>
              );
            })()}

            {activeTab === 'gifts' && (
              loadingGifts ? (
                <div className="td-profile-empty">Загрузка подарков...</div>
              ) : displayGifts.length === 0 ? (
                <div className="td-profile-empty">Подарков нет</div>
              ) : (
                <div
                  style={{
                    position: 'relative',
                    width: '100%',
                    height: tabVirtualizer.getTotalSize(),
                    marginTop: 8,
                  }}
                >
                  {giftsGridReady && tabVirtualizer.getVirtualItems().map((vRow) => {
                    const slice = displayGifts.slice(vRow.index * 3, (vRow.index + 1) * 3);
                    return (
                      <div
                        key={vRow.key}
                        className="ios-gift-grid"
                        style={{
                          position: 'absolute',
                          top: 0,
                          left: 0,
                          right: 0,
                          marginTop: 0,
                          transform: `translateY(${vRow.start - tabVirtualizer.options.scrollMargin}px)`,
                        }}
                      >
                        {slice.map((g, colIdx) => (
                          <GiftCardTile
                            key={`${targetChatId}_${vRow.index * 3 + colIdx}_${g.saved_id ?? g.msg_id ?? g.id}`}
                            gift={g}
                            apiClient={apiClient}
                            stickerSize={mode === 'modal' ? 60 : 52}
                            lazy={true}
                            onSelect={setSelectedGift}
                          />
                        ))}
                      </div>
                    );
                  })}
                </div>
              )
            )}

            {activeTab === 'files' && (() => {
              if (loadingSharedTab === 'files' && remoteFiles.length === 0 && fileItems.length === 0) {
                return <div className="td-profile-empty">Загрузка файлов...</div>;
              }
              if (remoteFiles.length === 0 && fileItems.length === 0) {
                return <div className="td-profile-empty">Файлы не найдены</div>;
              }
              return (
                <div
                  className="td-flat-list"
                  style={{
                    position: 'relative',
                    width: '100%',
                    height: tabVirtualizer.getTotalSize(),
                  }}
                >
                  {tabVirtualizer.getVirtualItems().map((vRow) => {
                    if (remoteFiles.length > 0) {
                      const f = remoteFiles[vRow.index];
                      if (!f) return null;
                      const raw = apiClient
                        ? apiClient.getMessageMediaUrl(f.chat_id, f.message_id)
                        : '';
                      const name = f.media_file_name || `file_${f.message_id}`;
                      const isVisualDoc = /\.(png|jpe?g|webp|gif|mp4|webm|mov)$/i.test(name);
                      const isVideoDoc = /\.(mp4|webm|mov)$/i.test(name);
                      return (
                        <div
                          key={vRow.key}
                          ref={tabVirtualizer.measureElement}
                          data-index={vRow.index}
                          role="button"
                          tabIndex={0}
                          className="td-flat-list-row clickable"
                          style={{
                            position: 'absolute',
                            top: 0,
                            left: 0,
                            width: '100%',
                            transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                          }}
                          onClick={() => {
                            if (isVisualDoc && onOpenMedia && raw) {
                              onOpenMedia(raw, isVideoDoc ? 'video' : 'photo', name, f.sent_at);
                            } else if (raw) {
                              void downloadMediaFileSafe(raw, name).then((ok) => {
                                showToast(
                                  ok ? `Файл сохранён: ${name}` : 'Не удалось скачать файл',
                                  ok ? 'success' : 'danger'
                                );
                              });
                            }
                          }}
                        >
                          <span className="td-flat-ico"><IconFile size={15} /></span>
                          <div style={{ minWidth: 0, flex: 1 }}>
                            <div className="td-profile-row-val" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                              {f.media_file_name || `Файл #${f.message_id}`}
                            </div>
                            {f.media_size_bytes != null && f.media_size_bytes > 0 && (
                              <div className="td-profile-row-lbl">{(f.media_size_bytes / 1024).toFixed(1)} KB</div>
                            )}
                          </div>
                          <button
                            type="button"
                            className="td-composer-ico-btn"
                            style={{ width: 28, height: 28 }}
                            title="Скачать файл"
                            onClick={(e) => {
                              e.stopPropagation();
                              if (!raw) return;
                              void downloadMediaFileSafe(raw, name).then((ok) => {
                                showToast(
                                  ok ? `Файл сохранён: ${name}` : 'Не удалось скачать файл',
                                  ok ? 'success' : 'danger'
                                );
                              });
                            }}
                          >
                            <IconDownload size={14} />
                          </button>
                        </div>
                      );
                    }
                    const f = fileItems[vRow.index];
                    if (!f) return null;
                    const raw = resolveRecordMediaUrl(f);
                    const name = f.original_name || `file_${f.message_id}`;
                    const isVisualDoc = /\.(png|jpe?g|webp|gif|mp4|webm|mov)$/i.test(name);
                    const isVideoDoc = /\.(mp4|webm|mov)$/i.test(name);
                    return (
                      <div
                        key={vRow.key}
                        ref={tabVirtualizer.measureElement}
                        data-index={vRow.index}
                        role="button"
                        tabIndex={0}
                        className="td-flat-list-row clickable"
                        style={{
                          position: 'absolute',
                          top: 0,
                          left: 0,
                          width: '100%',
                          transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                        }}
                        onClick={() => {
                          if (isVisualDoc && onOpenMedia && raw) {
                            onOpenMedia(raw, isVideoDoc ? 'video' : 'photo', name, f.saved_at);
                          } else if (raw) {
                            void downloadMediaFileSafe(raw, name).then((ok) => {
                              showToast(
                                ok ? `Файл сохранён: ${name}` : 'Не удалось скачать файл',
                                ok ? 'success' : 'danger'
                              );
                            });
                          }
                        }}
                      >
                        <span className="td-flat-ico"><IconFile size={15} /></span>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <div className="td-profile-row-val" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                            {f.original_name || `Файл #${f.message_id}`}
                          </div>
                          {f.size_bytes > 0 && (
                            <div className="td-profile-row-lbl">{(f.size_bytes / 1024).toFixed(1)} KB</div>
                          )}
                        </div>
                        <button
                          type="button"
                          className="td-composer-ico-btn"
                          style={{ width: 28, height: 28 }}
                          title="Скачать файл"
                          onClick={(e) => {
                            e.stopPropagation();
                            if (!raw) return;
                            void downloadMediaFileSafe(raw, name).then((ok) => {
                              showToast(
                                ok ? `Файл сохранён: ${name}` : 'Не удалось скачать файл',
                                ok ? 'success' : 'danger'
                              );
                            });
                          }}
                        >
                          <IconDownload size={14} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              );
            })()}

            {activeTab === 'music' && (() => {
              if (loadingSharedTab === 'music' && remoteMusic.length === 0 && musicItems.length === 0 && !effectiveProfileMusic) {
                return <div className="td-profile-empty">Загрузка аудиозаписей...</div>;
              }
              if (remoteMusic.length === 0 && musicItems.length === 0 && !effectiveProfileMusic) {
                return <div className="td-profile-empty">Аудиозаписи не найдены</div>;
              }
              return (
                <div className="td-flat-list">
                  {effectiveProfileMusic && (
                    <div
                      className="td-flat-list-row clickable"
                      onClick={() => onPlayTrack?.(effectiveProfileMusic)}
                    >
                      <span className="td-flat-ico"><IconMusic size={15} /></span>
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div className="td-profile-row-val" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                          {effectiveProfileMusic.title}
                        </div>
                        <div className="td-profile-row-lbl">
                          {effectiveProfileMusic.artist} · В профиле
                        </div>
                      </div>
                    </div>
                  )}
                  <div
                    style={{
                      position: 'relative',
                      width: '100%',
                      height: tabVirtualizer.getTotalSize(),
                    }}
                  >
                    {tabVirtualizer.getVirtualItems().map((vRow) => {
                      if (remoteMusic.length > 0) {
                        const tr = remoteMusic[vRow.index];
                        if (!tr) return null;
                        const raw = apiClient
                          ? apiClient.getMessageMediaUrl(tr.chat_id, tr.message_id)
                          : '';
                        const trUrl = apiClient && raw ? apiClient.resolveStreamUrl(raw) : raw;
                        return (
                          <div
                            key={vRow.key}
                            ref={tabVirtualizer.measureElement}
                            data-index={vRow.index}
                            className="td-flat-list-row clickable"
                            style={{
                              position: 'absolute',
                              top: 0,
                              left: 0,
                              width: '100%',
                              transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                            }}
                            onClick={() => {
                              if (onPlayTrack && trUrl) {
                                onPlayTrack({
                                  id: `shared_${tr.chat_id}_${tr.message_id}`,
                                  title: tr.media_file_name || `Аудио #${tr.message_id}`,
                                  artist: tr.sender_name || title,
                                  duration_secs: tr.media_duration_secs || 0,
                                  url: trUrl,
                                  chat_id: tr.chat_id,
                                  message_id: tr.message_id,
                                  is_profile_track: false,
                                });
                              }
                            }}
                          >
                            <span className="td-flat-ico"><IconMusic size={15} /></span>
                            <div style={{ minWidth: 0, flex: 1 }}>
                              <div className="td-profile-row-val" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                                {tr.media_file_name || `Аудиозапись #${tr.message_id}`}
                              </div>
                              <div className="td-profile-row-lbl">
                                {formatInspectorDuration(tr.media_duration_secs) || 'Аудио'}
                              </div>
                            </div>
                          </div>
                        );
                      }
                      const tr = musicItems[vRow.index];
                      if (!tr) return null;
                      const trUrl = resolveStreamUrl(tr);
                      return (
                        <div
                          key={vRow.key}
                          ref={tabVirtualizer.measureElement}
                          data-index={vRow.index}
                          className="td-flat-list-row clickable"
                          style={{
                            position: 'absolute',
                            top: 0,
                            left: 0,
                            width: '100%',
                            transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                          }}
                          onClick={() => {
                            if (onPlayTrack && trUrl) {
                              onPlayTrack({
                                id: String(tr.id),
                                title: tr.original_name || `Аудио #${tr.message_id}`,
                                artist: title,
                                duration_secs: tr.duration_secs || 0,
                                url: trUrl,
                                chat_id: tr.chat_id,
                                message_id: tr.message_id,
                                is_profile_track: false,
                              });
                            }
                          }}
                        >
                          <span className="td-flat-ico"><IconMusic size={15} /></span>
                          <div style={{ minWidth: 0, flex: 1 }}>
                            <div className="td-profile-row-val" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                              {tr.original_name || `Аудиозапись #${tr.message_id}`}
                            </div>
                            <div className="td-profile-row-lbl">
                              {formatInspectorDuration(tr.duration_secs) ||
                                (tr.size_bytes > 0 ? `${(tr.size_bytes / 1024).toFixed(0)} KB` : 'Аудио')}
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })()}

            {activeTab === 'voice' && (() => {
              if (loadingSharedTab === 'voice' && remoteVoices.length === 0 && voiceItems.length === 0) {
                return <div className="td-profile-empty">Загрузка голосовых...</div>;
              }
              if (remoteVoices.length === 0 && voiceItems.length === 0) {
                return <div className="td-profile-empty">Голосовые сообщения не найдены</div>;
              }
              return (
                <div
                  className="ios-inspector-voice-list"
                  style={{
                    position: 'relative',
                    width: '100%',
                    height: tabVirtualizer.getTotalSize(),
                  }}
                >
                  {tabVirtualizer.getVirtualItems().map((vRow) => {
                    if (remoteVoices.length > 0) {
                      const v = remoteVoices[vRow.index];
                      if (!v) return null;
                      const raw = apiClient
                        ? apiClient.getMessageMediaUrl(v.chat_id, v.message_id)
                        : '';
                      const vUrl = apiClient && raw ? apiClient.resolveStreamUrl(raw) : raw;
                      const sentDate = formatInspectorDate(v.sent_at, true);
                      return (
                        <div
                          key={vRow.key}
                          ref={tabVirtualizer.measureElement}
                          data-index={vRow.index}
                          style={{
                            position: 'absolute',
                            top: 0,
                            left: 0,
                            width: '100%',
                            padding: '0 10px 6px',
                            transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                          }}
                        >
                          <div className="ios-inspector-voice-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 4 }}>
                            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 11, color: 'var(--text-tertiary)' }}>
                              <span>{v.sender_name || title}</span>
                              <span>{sentDate}</span>
                            </div>
                            <VoiceNotePlayer
                              src={vUrl}
                              seedId={v.message_id}
                              trackId={`voice_${v.chat_id}_${v.message_id}`}
                              durationSecs={v.media_duration_secs}
                              sizeBytes={v.media_size_bytes}
                              waveform={v.voice_waveform}
                              onPlayGlobal={
                                onPlayTrack
                                  ? () =>
                                      onPlayTrack({
                                        id: `voice_${v.chat_id}_${v.message_id}`,
                                        title: v.sender_name || title,
                                        artist: title,
                                        subtitle: sentDate,
                                        sent_at: v.sent_at,
                                        duration_secs: v.media_duration_secs || 0,
                                        url: vUrl,
                                        chat_id: v.chat_id,
                                        message_id: v.message_id,
                                        is_profile_track: false,
                                        kind: 'voice',
                                      })
                                  : undefined
                              }
                            />
                          </div>
                        </div>
                      );
                    }
                    const v = voiceItems[vRow.index];
                    if (!v) return null;
                    const vUrl = resolveStreamUrl(v);
                    const sentDate = formatInspectorDate(v.date || v.saved_at, true);
                    return (
                      <div
                        key={vRow.key}
                        ref={tabVirtualizer.measureElement}
                        data-index={vRow.index}
                        style={{
                          position: 'absolute',
                          top: 0,
                          left: 0,
                          width: '100%',
                          padding: '0 10px 6px',
                          transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                        }}
                      >
                        <div className="ios-inspector-voice-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 4 }}>
                          <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 11, color: 'var(--text-tertiary)' }}>
                            <span>{title}</span>
                            <span>{sentDate}</span>
                          </div>
                          <VoiceNotePlayer
                            src={vUrl}
                            seedId={v.message_id}
                            trackId={`voice_${v.chat_id}_${v.message_id}`}
                            durationSecs={v.duration_secs}
                            sizeBytes={v.size_bytes}
                            onPlayGlobal={
                              onPlayTrack
                                ? () =>
                                    onPlayTrack({
                                      id: `voice_${v.chat_id}_${v.message_id}`,
                                      title: title,
                                      artist: title,
                                      subtitle: sentDate,
                                      sent_at: v.date || v.saved_at,
                                      duration_secs: v.duration_secs || 0,
                                      url: vUrl,
                                      chat_id: v.chat_id,
                                      message_id: v.message_id,
                                      is_profile_track: false,
                                      kind: 'voice',
                                    })
                                : undefined
                            }
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              );
            })()}

            {activeTab === 'links' && (() => {
              if (loadingSharedTab === 'links' && displayLinks.length === 0) {
                return <div className="td-profile-empty">Загрузка ссылок...</div>;
              }
              if (displayLinks.length === 0) {
                return <div className="td-profile-empty">Ссылки не найдены</div>;
              }
              return (
                <div className="td-flat-list">
                  <div
                    style={{
                      position: 'relative',
                      width: '100%',
                      height: tabVirtualizer.getTotalSize(),
                    }}
                  >
                    {tabVirtualizer.getVirtualItems().map((vRow) => {
                      const m = displayLinks[vRow.index];
                      if (!m) return null;
                      const entUrl = m.entities?.find((e) => e.kind === 'text_url' && e.url)?.url || null;
                      const urlMatch = m.text.match(/https?:\/\/[^\s<>"']+|t\.me\/[^\s<>"']+|www\.[^\s<>"']+/i);
                      const href = m.web_page?.url || entUrl || (urlMatch ? urlMatch[0] : null);
                      const titleOrUrl = m.web_page?.title || href;
                      return (
                        <div
                          key={vRow.key}
                          ref={tabVirtualizer.measureElement}
                          data-index={vRow.index}
                          className={`td-flat-list-row ${href ? 'clickable' : ''}`}
                          style={{
                            position: 'absolute',
                            top: 0,
                            left: 0,
                            width: '100%',
                            transform: `translate3d(0, ${vRow.start - tabVirtualizer.options.scrollMargin}px, 0)`,
                          }}
                          onClick={() => {
                            if (href) void openExternalUrl(href);
                          }}
                        >
                          <div style={{ minWidth: 0, flex: 1 }}>
                            {titleOrUrl && (
                              <div
                                style={{
                                  fontSize: 13,
                                  color: 'var(--tg-accent)',
                                  fontWeight: 600,
                                  wordBreak: 'break-all',
                                }}
                              >
                                {titleOrUrl}
                              </div>
                            )}
                            {href && titleOrUrl !== href && (
                              <div style={{ fontSize: 11.5, color: 'var(--text-tertiary)', wordBreak: 'break-all' }}>
                                {href}
                              </div>
                            )}
                            {m.text && (
                              <div style={{ fontSize: 12.5, color: 'var(--text-secondary)', wordBreak: 'break-word', marginTop: 2 }}>
                                {renderTextWithAppleEmojis(m.text.slice(0, 180), 13, `lk_${m.message_id}`)}
                              </div>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                  {loadingMoreTab === 'links' && (
                    <div className="td-profile-empty" style={{ padding: 10 }}>{t('stg_loading')}</div>
                  )}
                </div>
              );
            })()}

            {activeTab === 'stories' && (
              <div className="td-profile-stories-panel">
                {loadingStories ? (
                  <div className="td-profile-empty">{t('stg_loading')}</div>
                ) : pinnedStories.length === 0 ? (
                  <div className="td-profile-stories-empty">
                    <div className="td-profile-empty" style={{ paddingBottom: 10 }}>
                      {t('prof_stories_empty')}
                    </div>
                    <button
                      type="button"
                      className="td-gift-visibility-btn is-accent"
                      onClick={() => setStoryArchiveOpen(true)}
                    >
                      {t('prof_open_archive')}
                    </button>
                  </div>
                ) : (
                  <div className="td-story-archive-grid cols-3">
                    {pinnedStories.map((story) => {
                      const thumbSrc =
                        story.thumb_url || (apiClient ? apiClient.getStoryThumbUrl(story.id) : '');
                      return (
                        <button
                          key={`ps_${story.id}`}
                          type="button"
                          className="td-story-tile"
                          onClick={() => setStoryArchiveOpen(true)}
                        >
                          <CachedImg src={thumbSrc} alt="" negativeOn404 className="td-story-tile-img" />
                          <span className="td-story-date-badge">
                            {formatInspectorDate(story.date, false)}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
        <CustomScrollbar
          scrollRef={bodyScrollRef}
          variant="list"
          contentVersion={`${activeTab}_${chat?.chat_id ?? 'self'}_${displayGifts.length}_${chatMedia.length}`}
        />
      </div>
    </>
  );

  const inspectorModals = (
    <>
      <GiftDetailModal
        gift={selectedGift}
        apiClient={apiClient}
        isOwnProfile={isSelfProfile}
        onOpenPeerProfile={
          onOpenPeerProfile
            ? (uid, title) => {
                setSelectedGift(null);
                onOpenPeerProfile(uid, title);
              }
            : undefined
        }
        onToggleSaved={async (gift, hide) => {
          if (!apiClient) return;
          try {
            const res = await apiClient.toggleStarGiftVisibility({
              msg_id: gift.msg_id ?? null,
              saved_id: gift.saved_id ?? null,
              slug: gift.slug ?? null,
              unsave: hide,
            });
            const nextSaved = res.saved_to_profile;
            setPeerGifts((prev) =>
              prev.map((g) => (g.id === gift.id ? { ...g, saved_to_profile: nextSaved } : g))
            );
            setSelectedGift((cur) =>
              cur && cur.id === gift.id ? { ...cur, saved_to_profile: nextSaved } : cur
            );
            if (targetChatId) {
              apiClient.updateCachedPeerGifts(targetChatId, (prev) =>
                prev.map((g) => (g.id === gift.id ? { ...g, saved_to_profile: nextSaved } : g))
              );
            }
            onGiftVisibilityChanged?.(gift.id, nextSaved);
            showToast(
              nextSaved
                ? lang === 'en'
                  ? 'Gift added to profile'
                  : 'Подарок добавлен в профиль'
                : lang === 'en'
                  ? 'Gift hidden from profile'
                  : 'Подарок скрыт из профиля',
              'info'
            );
          } catch {
            showToast(
              lang === 'en' ? 'Failed to update gift visibility' : 'Не удалось изменить видимость подарка',
              'danger'
            );
          }
        }}
        onClose={() => setSelectedGift(null)}
      />

      {isSelfProfile && apiClient && (
        <StoryArchiveModal
          open={storyArchiveOpen}
          apiClient={apiClient}
          onClose={() => setStoryArchiveOpen(false)}
          onStoryPinChanged={(story, pinned) => {
            setPinnedStories((prev) => {
              if (pinned) {
                if (prev.some((s) => s.id === story.id)) {
                  return prev.map((s) => (s.id === story.id ? story : s));
                }
                return [story, ...prev];
              }
              return prev.filter((s) => s.id !== story.id);
            });
          }}
        />
      )}

      {isSelfProfile && (
        <ProfileColorEditorModal
          isOpen={editorView !== null}
          initialView={editorView || 'info'}
          profile={profile}
          bio={bioText}
          avatarUrl={avatarUrl}
          avatarPlaceholder={avatarPlaceholder}
          emojiStatusDoc={emojiStatusDoc}
          profileBackdrop={activeBackdrop}
          nameColor={nameColor}
          gifts={displayGifts}
          apiClient={apiClient}
          onClose={() => setEditorView(null)}
          onUploadAvatar={() => avatarFileInputRef.current?.click()}
          onOpenQr={onOpenQrModal ? () => onOpenQrModal(currentQrTarget) : undefined}
          onOpenChat={onOpenChat}
          onProfileStyleApplied={(updated) => {
            onProfileStyleApplied?.(updated);
          }}
        />
      )}

      <ProfileMusicPlaylistModal
        open={playlistOpen}
        title={isSelfProfile ? 'Ваш плейлист' : `Плейлист · ${title}`}
        tracks={playlistTracks}
        loading={playlistLoading}
        currentTrackId={effTrackId}
        isPlaying={effPlaying}
        onPlayTrack={(track) => {
          onPlayTrack?.(track);
        }}
        onClose={() => setPlaylistOpen(false)}
      />

      {isPrivateUser && chat && !isSelfProfile && !isSavedChat && (
        <SendGiftModal
          isOpen={sendGiftModalOpen}
          onClose={() => setSendGiftModalOpen(false)}
          apiClient={apiClient}
          peerId={chat.chat_id}
          peerTitle={title}
          peerAvatarUrl={avatarUrl}
          peerStrippedThumb={avatarPlaceholder}
        />
      )}
    </>
  );

  if (mode === 'column') {
    return (
      <>
        <aside className="td-profile-column" aria-label={title}>
          {inspectorInner}
        </aside>
        {inspectorModals}
      </>
    );
  }

  return (
    <>
      <div
        className="td-profile-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget) onClose();
        }}
      >
        <div
          className="td-profile-modal"
          role="dialog"
          aria-modal="true"
          aria-label={title}
        >
          {inspectorInner}
        </div>
      </div>
      {inspectorModals}
    </>
  );
};

export const ProfileInspector = React.memo(ProfileInspectorInner);
