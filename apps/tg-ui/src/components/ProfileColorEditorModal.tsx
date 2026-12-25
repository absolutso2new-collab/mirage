import React, { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  AccountProfile,
  BackgroundEmojisResponse,
  ChannelSummaryItem,
  ProfileBackdropInfo,
  StarGiftRecord,
  StickerItem,
} from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { AdaptiveEmojiGlyph } from './AdaptiveEmojiGlyph';
import { useI18n } from '../utils/i18n';
import { Avatar } from './Avatar';
import { CustomScrollbar } from './CustomScrollbar';
import { GiftBackdropPattern } from './GiftBackdropPattern';
import { resolveGiftMediaUrls } from './GiftCardTile';
import { StickerPlayer } from './StickerPlayer';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { PremiumPromoModal } from './PremiumPromoModal';
import { useToast } from './LiquidToast';
import {
  IconBroadcast,
  IconCamera,
  IconChevronLeft,
  IconClose,
  IconContacts,
  IconGift,
  IconLock,
  IconPalette,
  IconQr,
  IconSparkles,
} from './Icons';

// Official Telegram Desktop Profile Color Swatches (16 styles: 8 solid + 8 dual-tone)
export const PROFILE_COLOR_SWATCHES: { id: number; colors: [string, string]; accent: string }[] = [
  { id: 0, colors: ['#b74c45', '#87332e'], accent: '#ef766f' },
  { id: 1, colors: ['#c2762b', '#8f521a'], accent: '#f0a652' },
  { id: 2, colors: ['#8655c6', '#5c3696'], accent: '#b78ef2' },
  { id: 3, colors: ['#3e9835', '#276b22'], accent: '#75d46b' },
  { id: 4, colors: ['#2e99a3', '#1c6c75'], accent: '#62ced8' },
  { id: 5, colors: ['#347fc2', '#20558a'], accent: '#6cb3f5' },
  { id: 6, colors: ['#ad477b', '#7b2a55'], accent: '#e37ab0' },
  { id: 7, colors: ['#7d8a96', '#56616c'], accent: '#aebac4' },
  { id: 8, colors: ['#c75148', '#f08b65'], accent: '#ff9c7d' },
  { id: 9, colors: ['#c77a2b', '#e6b145'], accent: '#f5cb69' },
  { id: 10, colors: ['#7d4fc2', '#d26ee8'], accent: '#df8ef2' },
  { id: 11, colors: ['#3b963d', '#87c956'], accent: '#9ee06e' },
  { id: 12, colors: ['#298b96', '#67d1bf'], accent: '#7ee6d4' },
  { id: 13, colors: ['#2c75b8', '#6ac3f0'], accent: '#83d2fa' },
  { id: 14, colors: ['#a64072', '#ec788b'], accent: '#f592a2' },
  { id: 15, colors: ['#6c7a89', '#a6b3bf'], accent: '#c0ccd6' },
];

// Official Telegram Desktop Name / Reply Color Swatches (21 styles: 7 solid + 7 dual + 7 triple)
export const NAME_COLOR_SWATCHES: { id: number; colors: string[] }[] = [
  { id: 0, colors: ['#e06154'] },
  { id: 1, colors: ['#d8853c'] },
  { id: 2, colors: ['#9b6fe0'] },
  { id: 3, colors: ['#4ca843'] },
  { id: 4, colors: ['#3ca4ad'] },
  { id: 5, colors: ['#5b9fe6'] },
  { id: 6, colors: ['#d15c95'] },
  { id: 7, colors: ['#42a4f5', '#1b64ab'] },
  { id: 8, colors: ['#86d453', '#2e7d32'] },
  { id: 9, colors: ['#e39c34', '#9e5814'] },
  { id: 10, colors: ['#e87564', '#9c342b'] },
  { id: 11, colors: ['#b784f5', '#6838b8'] },
  { id: 12, colors: ['#47cfc0', '#186b73'] },
  { id: 13, colors: ['#f078a0', '#8f2c5b'] },
  { id: 14, colors: ['#49a5f5', '#e8515c', '#f5c249'] },
  { id: 15, colors: ['#f28c4b', '#389e47', '#f5d742'] },
  { id: 16, colors: ['#58c963', '#d94558', '#50b5e6'] },
  { id: 17, colors: ['#3bc2d9', '#389e47', '#f5d742'] },
  { id: 18, colors: ['#3cc4d4', '#f28c6b', '#9b6fe0'] },
  { id: 19, colors: ['#a47bf0', '#f07c29', '#5cc96e'] },
  { id: 20, colors: ['#4faef0', '#e8a825', '#e05a6d'] },
];

export function buildReplyStripeBackground(colors?: string[] | null): string {
  const list = (colors || []).filter(Boolean);
  if (list.length === 0) return 'var(--tg-accent)';
  if (list.length === 1) return list[0];
  if (list.length === 2) {
    return `repeating-linear-gradient(-45deg, ${list[0]} 0 6px, ${list[1]} 6px 12px)`;
  }
  return `repeating-linear-gradient(-45deg, ${list[0]} 0 5px, ${list[1]} 5px 10px, ${list[2]} 10px 15px)`;
}

export interface ProfileColorEditorModalProps {
  isOpen: boolean;
  initialView?: 'info' | 'color';
  profile: AccountProfile | null;
  bio: string | null;
  avatarUrl: string | null;
  avatarPlaceholder?: string | null;
  emojiStatusDoc?: string | null;
  profileBackdrop: ProfileBackdropInfo | null;
  nameColor: ProfileBackdropInfo | null;
  gifts: StarGiftRecord[];
  apiClient: MirageApiClient | null;
  onClose: () => void;
  onUploadAvatar: () => void;
  onOpenQr?: () => void;
  onOpenChat?: (chatId: number) => void;
  onProfileStyleApplied: (updated: {
    profileBackdrop?: ProfileBackdropInfo | null;
    nameColor?: ProfileBackdropInfo | null;
    bio?: string | null;
    fullName?: string;
    emojiStatusDoc?: string | null;
    username?: string | null;
  }) => void;
}

export const ProfileColorEditorModal: React.FC<ProfileColorEditorModalProps> = ({
  isOpen,
  initialView = 'info',
  profile,
  bio,
  avatarUrl,
  avatarPlaceholder,
  emojiStatusDoc,
  profileBackdrop,
  nameColor,
  gifts,
  apiClient,
  onClose,
  onUploadAvatar,
  onOpenQr,
  onOpenChat,
  onProfileStyleApplied,
}) => {
  const { showToast } = useToast();
  const { t, lang } = useI18n();
  const [view, setView] = useState<'info' | 'color'>(initialView);
  const [colorTab, setColorTab] = useState<'profile' | 'name'>('profile');

  // Edit info fields
  const [firstName, setFirstName] = useState('');
  const [lastName, setLastName] = useState('');
  const [aboutText, setAboutText] = useState('');
  const [savingInfo, setSavingInfo] = useState(false);

  // Username editor dialog state
  const [currentUsername, setCurrentUsername] = useState<string>(profile?.username || '');
  const [usernameDialogOpen, setUsernameDialogOpen] = useState(false);
  const [usernameDraft, setUsernameDraft] = useState('');
  const [usernameStatus, setUsernameStatus] = useState<{
    checking: boolean;
    available?: boolean;
    error?: string | null;
  }>({ checking: false });
  const [savingUsername, setSavingUsername] = useState(false);

  // Color preview fields
  const [selectedProfileColorId, setSelectedProfileColorId] = useState<number | null>(
    profileBackdrop?.color_id ?? 7
  );
  const [selectedProfileEmojiId, setSelectedProfileEmojiId] = useState<string | null>(
    profileBackdrop?.background_emoji_id_str ?? null
  );
  const [selectedCollectibleGift, setSelectedCollectibleGift] = useState<StarGiftRecord | null>(null);

  const [selectedNameColorId, setSelectedNameColorId] = useState<number>(nameColor?.color_id ?? 9);
  const [selectedNameEmojiId, setSelectedNameEmojiId] = useState<string | null>(
    nameColor?.background_emoji_id_str ?? null
  );

  const [emojiPickerOpen, setEmojiPickerOpen] = useState(false);
  const [bgEmojis, setBgEmojis] = useState<BackgroundEmojisResponse | null>(null);
  const [applying, setApplying] = useState(false);
  const [premiumPromoStep, setPremiumPromoStep] = useState<'feature' | 'plans' | null>(null);

  // Extended Profile (Personal Channel + Birthday)
  const [adminChannels, setAdminChannels] = useState<ChannelSummaryItem[]>([]);
  const [personalChannelId, setPersonalChannelId] = useState<number | null>(null);
  const [personalChannelTitle, setPersonalChannelTitle] = useState<string | null>(null);
  const [channelPickerOpen, setChannelPickerOpen] = useState(false);
  const [birthdayEditorOpen, setBirthdayEditorOpen] = useState(false);
  const [bDay, setBDay] = useState<string>('');
  const [bMonth, setBMonth] = useState<string>('');
  const [bYear, setBYear] = useState<string>('');
  const [savingExt, setSavingExt] = useState(false);

  const scrollRef = useRef<HTMLDivElement | null>(null);
  const emojiPopoverRef = useRef<HTMLDivElement | null>(null);
  const emojiPopoverScrollRef = useRef<HTMLDivElement | null>(null);
  const packSectionRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const hasRealPremium = Boolean(profile?.is_premium);

  useEffect(() => {
    if (!isOpen) return;
    setView(initialView);
    setPremiumPromoStep(null);
    setEmojiPickerOpen(false);
    setUsernameDialogOpen(false);
    setChannelPickerOpen(false);
    setBirthdayEditorOpen(false);
    setSelectedCollectibleGift(null);
    const full = (profile?.full_name || '').trim();
    const parts = full.split(/\s+/);
    setFirstName(parts[0] || '');
    setLastName(parts.slice(1).join(' '));
    setAboutText(bio || '');
    setCurrentUsername(profile?.username || '');
    setSelectedProfileColorId(profileBackdrop?.color_id ?? 7);
    setSelectedProfileEmojiId(profileBackdrop?.background_emoji_id_str ?? null);
    setSelectedNameColorId(nameColor?.color_id ?? 9);
    setSelectedNameEmojiId(nameColor?.background_emoji_id_str ?? null);
  }, [isOpen, initialView, profile?.full_name, profile?.username, bio, profileBackdrop, nameColor]);

  useEffect(() => {
    if (!isOpen || !apiClient) return;
    apiClient
      .getProfileExtended()
      .then((ext) => {
        setAdminChannels(ext.admined_channels || []);
        setPersonalChannelId(ext.personal_channel_id ?? null);
        setPersonalChannelTitle(ext.personal_channel_title ?? null);
        if (ext.birthday) {
          setBDay(String(ext.birthday.day));
          setBMonth(String(ext.birthday.month));
          setBYear(ext.birthday.year ? String(ext.birthday.year) : '');
        } else {
          setBDay('');
          setBMonth('');
          setBYear('');
        }
      })
      .catch(() => {});
  }, [isOpen, apiClient]);

  // Load official adaptive background emojis (account.getDefaultBackgroundEmojis + text_color packs)
  useEffect(() => {
    if (!isOpen || !apiClient || bgEmojis) return;
    const ac = new AbortController();
    apiClient
      .getBackgroundEmojis(ac.signal)
      .then(setBgEmojis)
      .catch(() => {});
    return () => ac.abort();
  }, [isOpen, apiClient, bgEmojis]);

  // Debounced live username check while dialog is open
  useEffect(() => {
    if (!usernameDialogOpen || !apiClient) return;
    const clean = usernameDraft.trim().replace(/^@+/, '');
    if (clean === '') {
      setUsernameStatus({ checking: false, available: true, error: null });
      return;
    }
    if (clean === (currentUsername || '').trim()) {
      setUsernameStatus({ checking: false, available: true, error: null });
      return;
    }
    if (clean.length < 5) {
      setUsernameStatus({
        checking: false,
        available: false,
        error: lang === 'en' ? 'Minimum length is 5 characters.' : 'Минимальная длина — 5 символов.',
      });
      return;
    }
    if (!/^[a-zA-Z0-9_]{5,32}$/.test(clean) || /^\d/.test(clean) || clean.startsWith('_') || clean.endsWith('_')) {
      setUsernameStatus({
        checking: false,
        available: false,
        error:
          lang === 'en'
            ? 'Use a-z, 0-9 and underscores (5-32 chars).'
            : 'Допустимы символы a-z, 0-9 и _ (от 5 символов).',
      });
      return;
    }
    setUsernameStatus({ checking: true });
    const ac = new AbortController();
    const timer = window.setTimeout(() => {
      apiClient
        .checkUsername(clean, ac.signal)
        .then((res) => {
          if (ac.signal.aborted) return;
          setUsernameStatus({
            checking: false,
            available: res.available,
            error: res.error || (res.available ? null : lang === 'en' ? 'Username is taken.' : 'Имя пользователя занято.'),
          });
        })
        .catch(() => {
          if (!ac.signal.aborted) {
            setUsernameStatus({ checking: false, available: false, error: null });
          }
        });
    }, 320);
    return () => {
      window.clearTimeout(timer);
      ac.abort();
    };
  }, [usernameDialogOpen, usernameDraft, currentUsername, apiClient, lang]);

  // Light-dismiss the background emoji popover or the whole modal on Escape
  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (emojiPickerOpen) {
          setEmojiPickerOpen(false);
        } else if (view === 'color' && initialView === 'info') {
          setView('info');
        } else {
          onClose();
        }
      }
    };
    const onDown = (e: MouseEvent) => {
      if (
        emojiPickerOpen &&
        emojiPopoverRef.current &&
        !emojiPopoverRef.current.contains(e.target as Node)
      ) {
        setEmojiPickerOpen(false);
      }
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('mousedown', onDown, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('mousedown', onDown, true);
    };
  }, [isOpen, emojiPickerOpen, view, initialView, onClose]);

  const uniqueGifts = useMemo(
    () => gifts.filter((g) => g.is_unique),
    [gifts]
  );

  const adaptiveBgGroups = useMemo(() => {
    const groups: { id: string; title: string; iconDocId?: string | null; items: StickerItem[] }[] = [];
    const defs = bgEmojis?.default_emojis ?? [];
    if (defs.length > 0) {
      groups.push({ id: '__default', title: lang === 'en' ? 'Standard' : 'Стандартные', items: defs });
    }
    const packs = bgEmojis?.adaptive_packs ?? [];
    packs.forEach((p, idx) => {
      if (p.emojis && p.emojis.length > 0) {
        groups.push({
          id: p.id || p.short_name || `pack_${idx}`,
          title: p.title || p.short_name || `Pack #${idx + 1}`,
          iconDocId: p.icon_doc_id_str,
          items: p.emojis,
        });
      }
    });
    return groups;
  }, [bgEmojis, lang]);

  if (!isOpen) return null;

  const activeProfileSwatch =
    PROFILE_COLOR_SWATCHES.find((s) => s.id === selectedProfileColorId) || PROFILE_COLOR_SWATCHES[7];
  const activeNameSwatch =
    NAME_COLOR_SWATCHES.find((s) => s.id === selectedNameColorId) || NAME_COLOR_SWATCHES[5];
  const activeTintColor = colorTab === 'profile' ? activeProfileSwatch.accent : activeNameSwatch.colors[0];

  const previewProfileBg = selectedCollectibleGift
    ? `radial-gradient(circle at 50% 35%, ${selectedCollectibleGift.backdrop_center_color || '#3c8fe0'} 0%, ${selectedCollectibleGift.backdrop_edge_color || '#1f5ea6'} 92%)`
    : selectedProfileColorId !== null
      ? `linear-gradient(180deg, ${activeProfileSwatch.colors[0]} 0%, ${activeProfileSwatch.colors[1]} 100%)`
      : 'linear-gradient(180deg, var(--bg-elevated-2) 0%, var(--bg-elevated) 100%)';

  const previewPatternUrl = (() => {
    if (!apiClient) return null;
    if (selectedCollectibleGift) {
      const gm = resolveGiftMediaUrls(selectedCollectibleGift, apiClient);
      return gm.patternSrc || gm.patternThumbSrc;
    }
    if (selectedProfileEmojiId) {
      return apiClient.getDocumentUrl(selectedProfileEmojiId);
    }
    return null;
  })();

  const previewPatternThumb = (() => {
    if (!apiClient) return null;
    if (selectedCollectibleGift) {
      return resolveGiftMediaUrls(selectedCollectibleGift, apiClient).patternThumbSrc;
    }
    if (selectedProfileEmojiId) {
      return apiClient.getDocumentThumbUrl(selectedProfileEmojiId);
    }
    return null;
  })();

  const handleSaveInfo = async () => {
    if (!apiClient || savingInfo) return;
    setSavingInfo(true);
    try {
      await apiClient.updateProfileInfo({
        first_name: firstName.trim() || profile?.full_name || 'User',
        last_name: lastName.trim(),
        about: aboutText.trim(),
      });
      const fullName = [firstName.trim(), lastName.trim()].filter(Boolean).join(' ');
      onProfileStyleApplied({ bio: aboutText.trim() || null, fullName: fullName || undefined });
      showToast('Информация профиля сохранена', 'success');
    } catch {
      showToast('Не удалось обновить профиль', 'danger');
    } finally {
      setSavingInfo(false);
    }
  };

  const handleApplyColorStyle = async () => {
    if (!hasRealPremium) {
      setPremiumPromoStep('feature');
      return;
    }
    if (!apiClient || applying) return;
    setApplying(true);
    try {
      if (colorTab === 'profile') {
        if (selectedCollectibleGift) {
          // Wear collectible gift style + status
          await apiClient.updateProfileColor({
            for_profile: true,
            collectible_id: selectedCollectibleGift.id,
          });
          onProfileStyleApplied({
            profileBackdrop: {
              color_id: null,
              bg_colors: [
                selectedCollectibleGift.backdrop_center_color || '#3b8ce0',
                selectedCollectibleGift.backdrop_edge_color || '#1c5699',
              ],
              accent_color: selectedCollectibleGift.backdrop_pattern_color || '#70b8ff',
              background_emoji_id_str: selectedCollectibleGift.pattern_doc_id_str || null,
              gift_emoji_id_str: selectedCollectibleGift.sticker_doc_id_str || null,
            },
            emojiStatusDoc: selectedCollectibleGift.sticker_doc_id_str || undefined,
          });
          showToast(`Стиль «${selectedCollectibleGift.title}» применён`, 'success');
        } else {
          await apiClient.updateProfileColor({
            for_profile: true,
            color_id: selectedProfileColorId,
            background_emoji_id: selectedProfileEmojiId,
            reset: selectedProfileColorId === null && !selectedProfileEmojiId,
          });
          const sw = PROFILE_COLOR_SWATCHES.find((s) => s.id === selectedProfileColorId);
          onProfileStyleApplied({
            profileBackdrop:
              selectedProfileColorId === null && !selectedProfileEmojiId
                ? null
                : {
                    color_id: selectedProfileColorId,
                    bg_colors: sw ? [sw.colors[0], sw.colors[1]] : [],
                    accent_color: sw?.accent || null,
                    background_emoji_id_str: selectedProfileEmojiId,
                    gift_emoji_id_str: null,
                  },
          });
          showToast('Цвет профиля обновлён', 'success');
        }
      } else {
        await apiClient.updateProfileColor({
          for_profile: false,
          color_id: selectedNameColorId,
          background_emoji_id: selectedNameEmojiId,
        });
        onProfileStyleApplied({
          nameColor: {
            color_id: selectedNameColorId,
            bg_colors: activeNameSwatch.colors,
            accent_color: activeNameSwatch.colors[0],
            background_emoji_id_str: selectedNameEmojiId,
            gift_emoji_id_str: null,
          },
        });
        showToast('Цвет имени и ответов обновлён', 'success');
      }
      onClose();
    } catch (err) {
      const msg = err instanceof Error ? err.message : '';
      if (msg.includes('PREMIUM_ACCOUNT_REQUIRED') || msg.includes(' 403:')) {
        setPremiumPromoStep('feature');
      } else {
        showToast('Не удалось применить стиль (требуется Telegram Premium)', 'danger');
      }
    } finally {
      setApplying(false);
    }
  };

  const handleResetProfileColor = async () => {
    if (!hasRealPremium) {
      setPremiumPromoStep('feature');
      return;
    }
    setSelectedCollectibleGift(null);
    setSelectedProfileColorId(null);
    setSelectedProfileEmojiId(null);
    if (!apiClient || applying) return;
    setApplying(true);
    try {
      await apiClient.updateProfileColor({ for_profile: true, reset: true });
      onProfileStyleApplied({ profileBackdrop: null });
      showToast('Цвет профиля сброшен', 'info');
    } catch (err) {
      const msg = err instanceof Error ? err.message : '';
      if (msg.includes('PREMIUM_ACCOUNT_REQUIRED') || msg.includes(' 403:')) {
        setPremiumPromoStep('feature');
      } else {
        showToast('Не удалось сбросить цвет профиля', 'danger');
      }
    } finally {
      setApplying(false);
    }
  };

  const activeEmojiIdForTab = colorTab === 'profile' ? selectedProfileEmojiId : selectedNameEmojiId;
  const setActiveEmojiIdForTab = (docId: string | null) => {
    if (colorTab === 'profile') {
      setSelectedCollectibleGift(null);
      setSelectedProfileEmojiId(docId);
    } else {
      setSelectedNameEmojiId(docId);
    }
    setEmojiPickerOpen(false);
  };

  const nowTime = new Date().toLocaleTimeString('ru-RU', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });

  return createPortal(
    <>
      <div
        className="td-profile-backdrop"
        style={{ zIndex: 340 }}
        onClick={(e) => {
          if (e.target === e.currentTarget) onClose();
        }}
      >
        <div
          className="td-profile-modal td-profile-editor-modal"
          role="dialog"
          aria-modal="true"
          aria-label={view === 'info' ? 'Информация' : 'Предпросмотр цвета'}
          onClick={(e) => e.stopPropagation()}
        >
        {/* Top Bar */}
        <div className="td-editor-topbar">
          <button
            type="button"
            className="td-tool-ico-btn"
            onClick={() => {
              if (view === 'color' && initialView === 'info') setView('info');
              else onClose();
            }}
            aria-label="Назад"
          >
            <IconChevronLeft size={17} />
          </button>
          <span className="td-profile-modal-title" style={{ flex: 1 }}>
            {view === 'info' ? 'Информация' : 'Предпросмотр цвета'}
          </span>
          {view === 'info' && onOpenQr && (
            <button
              type="button"
              className="td-tool-ico-btn"
              onClick={onOpenQr}
              title="QR-код"
            >
              <IconQr size={16} />
            </button>
          )}
          <button
            type="button"
            className="td-tool-ico-btn"
            onClick={onClose}
            aria-label="Закрыть"
          >
            <IconClose size={17} />
          </button>
        </div>

        <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0, position: 'relative', display: 'flex' }}>
          <div ref={scrollRef} className="td-editor-scroll ios-scroll">
            {view === 'info' ? (
              <div className="td-editor-info-body">
                {/* Avatar + Camera Button */}
                <div className="td-editor-avatar-section">
                  <div className="td-profile-avatar-stage">
                    <Avatar
                      src={avatarUrl}
                      placeholderThumb={avatarPlaceholder}
                      idSeed={profile?.user_id || 1}
                      title={profile?.full_name || 'Мой профиль'}
                      size={88}
                    />
                    <button
                      type="button"
                      className="td-profile-avatar-edit-btn"
                      onClick={onUploadAvatar}
                      title="Изменить фото профиля"
                    >
                      <IconCamera size={14} />
                    </button>
                  </div>
                  <div className="td-profile-name-row" style={{ marginTop: 4 }}>
                    <span>{renderTextWithAppleEmojis(profile?.full_name || 'Mirage User', 17, 'ed_n')}</span>
                  </div>
                  <div className="td-profile-sub" style={{ color: 'var(--tg-accent)' }}>
                    в сети
                  </div>
                </div>

                {/* Bio (О себе) */}
                <div className="td-editor-bio-block">
                  <div className="td-editor-bio-header">
                    <span>О себе</span>
                    <span className="td-editor-bio-counter">{Math.max(0, 140 - aboutText.length)}</span>
                  </div>
                  <textarea
                    className="td-editor-bio-input"
                    rows={2}
                    maxLength={140}
                    placeholder="Любые подробности, например: возраст, род занятий или город."
                    value={aboutText}
                    onChange={(e) => setAboutText(e.target.value)}
                  />
                  <div className="td-editor-hint">
                    Пример: 23 года, дизайнер из Санкт-Петербурга.
                  </div>
                </div>

                {/* Name fields */}
                <div className="td-editor-fields-row">
                  <div className="td-editor-field-group">
                    <label>Имя</label>
                    <input
                      type="text"
                      className="ios-input"
                      value={firstName}
                      onChange={(e) => setFirstName(e.target.value)}
                    />
                  </div>
                  <div className="td-editor-field-group">
                    <label>Фамилия</label>
                    <input
                      type="text"
                      className="ios-input"
                      value={lastName}
                      placeholder="Необязательно"
                      onChange={(e) => setLastName(e.target.value)}
                    />
                  </div>
                </div>

                {/* Flat Official Telegram Info Rows */}
                <div className="td-editor-rows">
                  <div className="td-editor-row">
                    <IconContacts size={16} />
                    <span className="td-editor-row-label">Номер телефона</span>
                    <span className="td-editor-row-val">{profile?.phone_masked || '—'}</span>
                  </div>
                  <button
                    type="button"
                    className="td-editor-row clickable"
                    onClick={() => {
                      setUsernameDraft(currentUsername || '');
                      setUsernameStatus({ checking: false });
                      setUsernameDialogOpen(true);
                    }}
                  >
                    <span style={{ width: 16, textAlign: 'center', fontWeight: 700 }}>@</span>
                    <span className="td-editor-row-label">{t('prof_username')}</span>
                    <span className="td-editor-row-val" style={{ color: 'var(--tg-accent)' }}>
                      {currentUsername ? `@${currentUsername}` : '—'}
                    </span>
                  </button>

                  {/* Личный канал (Telegram Personal Channel) */}
                  <button
                    type="button"
                    className="td-editor-row clickable"
                    onClick={() => setChannelPickerOpen((v) => !v)}
                  >
                    <IconBroadcast size={16} />
                    <span className="td-editor-row-label">Личный канал</span>
                    <span className="td-editor-row-val" style={{ color: personalChannelTitle ? 'var(--tg-accent)' : undefined }}>
                      {personalChannelTitle || (personalChannelId ? `Канал #${personalChannelId}` : 'Добавить')}
                    </span>
                  </button>

                  {channelPickerOpen && (
                    <div className="td-ext-subdrawer">
                      {adminChannels.length === 0 ? (
                        <div style={{ fontSize: 12, color: 'var(--text-tertiary)', padding: '4px 0' }}>
                          Нет доступных публичных каналов для привязки
                        </div>
                      ) : (
                        adminChannels.map((ch) => (
                          <button
                            key={ch.chat_id}
                            type="button"
                            disabled={savingExt}
                            className={`td-ext-subitem ${personalChannelId === ch.chat_id ? 'active' : ''}`}
                            onClick={() => {
                              if (!apiClient) return;
                              setSavingExt(true);
                              void apiClient
                                .updatePersonalChannel(ch.chat_id)
                                .then(() => {
                                  setPersonalChannelId(ch.chat_id);
                                  setPersonalChannelTitle(ch.title);
                                  setChannelPickerOpen(false);
                                  showToast(`Личный канал «${ch.title}» привязан`, 'success');
                                })
                                .catch(() => showToast('Не удалось привязать канал', 'danger'))
                                .finally(() => setSavingExt(false));
                            }}
                          >
                            <span>{ch.title}</span>
                            {ch.username && <span style={{ color: 'var(--text-tertiary)' }}>@{ch.username}</span>}
                          </button>
                        ))
                      )}
                      {personalChannelId && (
                        <button
                          type="button"
                          disabled={savingExt}
                          className="td-ext-subitem danger"
                          onClick={() => {
                            if (!apiClient) return;
                            setSavingExt(true);
                            void apiClient
                              .updatePersonalChannel(null)
                              .then(() => {
                                setPersonalChannelId(null);
                                setPersonalChannelTitle(null);
                                setChannelPickerOpen(false);
                                showToast('Личный канал убран', 'info');
                              })
                              .catch(() => showToast('Не удалось убрать канал', 'danger'))
                              .finally(() => setSavingExt(false));
                          }}
                        >
                          Убрать личный канал
                        </button>
                      )}
                    </div>
                  )}

                  {/* Цвет имени -> opens Color Preview (Screenshots 4-7!) */}
                  <button
                    type="button"
                    className="td-editor-row clickable"
                    onClick={() => setView('color')}
                  >
                    <IconPalette size={16} />
                    <span className="td-editor-row-label">Цвет имени</span>
                    <span className="td-editor-dual-swatch-preview">
                      <span
                        className="td-dual-circle"
                        style={{
                          background: `linear-gradient(135deg, ${activeProfileSwatch.colors[0]} 50%, ${activeProfileSwatch.colors[1]} 50%)`,
                        }}
                      />
                      <span
                        className="td-dual-circle overlap"
                        style={{
                          background: `linear-gradient(135deg, ${activeNameSwatch.colors[0]} 50%, ${activeNameSwatch.colors[1] || activeNameSwatch.colors[0]} 50%)`,
                        }}
                      />
                    </span>
                  </button>

                  {/* День рождения (Telegram Birthday) */}
                  <button
                    type="button"
                    className="td-editor-row clickable"
                    onClick={() => setBirthdayEditorOpen((v) => !v)}
                  >
                    <IconGift size={16} />
                    <span className="td-editor-row-label">День рождения</span>
                    <span className="td-editor-row-val" style={{ color: bDay && bMonth ? 'var(--tg-accent)' : undefined }}>
                      {bDay && bMonth
                        ? `${bDay.padStart(2, '0')}.${bMonth.padStart(2, '0')}${bYear ? `.${bYear}` : ''}`
                        : 'Добавить'}
                    </span>
                  </button>

                  {birthdayEditorOpen && (
                    <div className="td-ext-subdrawer">
                      <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                        <input
                          type="number"
                          min={1}
                          max={31}
                          placeholder="День"
                          className="ios-input"
                          style={{ width: 68, padding: '6px 8px' }}
                          value={bDay}
                          onChange={(e) => setBDay(e.target.value)}
                        />
                        <input
                          type="number"
                          min={1}
                          max={12}
                          placeholder="Мес"
                          className="ios-input"
                          style={{ width: 68, padding: '6px 8px' }}
                          value={bMonth}
                          onChange={(e) => setBMonth(e.target.value)}
                        />
                        <input
                          type="number"
                          min={1900}
                          max={2025}
                          placeholder="Год"
                          className="ios-input"
                          style={{ flex: 1, minWidth: 74, padding: '6px 8px' }}
                          value={bYear}
                          onChange={(e) => setBYear(e.target.value)}
                        />
                      </div>
                      <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
                        <button
                          type="button"
                          className="td-ext-mini-btn primary"
                          disabled={savingExt}
                          onClick={() => {
                            const d = Number(bDay);
                            const m = Number(bMonth);
                            if (!apiClient || !d || !m || d < 1 || d > 31 || m < 1 || m > 12) {
                              showToast('Укажите корректные день и месяц', 'danger');
                              return;
                            }
                            const y = bYear.trim() ? Number(bYear) : null;
                            setSavingExt(true);
                            void apiClient
                              .updateBirthday({ day: d, month: m, year: y, clear: false })
                              .then(() => {
                                setBirthdayEditorOpen(false);
                                showToast('Дата рождения обновлена', 'success');
                              })
                              .catch(() => showToast('Не удалось обновить день рождения', 'danger'))
                              .finally(() => setSavingExt(false));
                          }}
                        >
                          Сохранить
                        </button>
                        {bDay && bMonth && (
                          <button
                            type="button"
                            className="td-ext-mini-btn danger"
                            disabled={savingExt}
                            onClick={() => {
                              if (!apiClient) return;
                              setSavingExt(true);
                              void apiClient
                                .updateBirthday({ clear: true })
                                .then(() => {
                                  setBDay('');
                                  setBMonth('');
                                  setBYear('');
                                  setBirthdayEditorOpen(false);
                                  showToast('День рождения удалён', 'info');
                                })
                                .catch(() => showToast('Не удалось удалить дату', 'danger'))
                                .finally(() => setSavingExt(false));
                            }}
                          >
                            Убрать
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                </div>

                <div style={{ padding: '10px 14px 14px' }}>
                  <button
                    type="button"
                    className="td-color-apply-btn"
                    disabled={savingInfo}
                    onClick={() => void handleSaveInfo()}
                  >
                    {savingInfo ? 'СОХРАНЕНИЕ...' : 'СОХРАНИТЬ ИЗМЕНЕНИЯ'}
                  </button>
                </div>
              </div>
            ) : (
              /* VIEW === 'color': Official "Предпросмотр цвета" (Screenshots 4, 5, 6, 7!) */
              <div className="td-color-editor-body">
                {/* Segmented Toggle: Профиль | Имя */}
                <div className="td-color-segmented">
                  <button
                    type="button"
                    className={`td-color-seg-btn ${colorTab === 'profile' ? 'active' : ''}`}
                    onClick={() => {
                      setColorTab('profile');
                      setEmojiPickerOpen(false);
                    }}
                  >
                    Профиль
                  </button>
                  <button
                    type="button"
                    className={`td-color-seg-btn ${colorTab === 'name' ? 'active' : ''}`}
                    onClick={() => {
                      setColorTab('name');
                      setEmojiPickerOpen(false);
                    }}
                  >
                    Имя
                  </button>
                </div>

                {/* Live Preview Card */}
                {colorTab === 'profile' ? (
                  <div className="td-color-preview-profile" style={{ background: previewProfileBg }}>
                    {previewPatternUrl && (
                      <GiftBackdropPattern
                        patternUrl={previewPatternUrl}
                        patternThumbUrl={previewPatternThumb}
                        patternColor="rgba(255,255,255,0.45)"
                        variant="hero"
                      />
                    )}
                    <div className="td-color-preview-inner">
                      <div
                        className="td-color-preview-avatar-ring"
                        style={{
                          boxShadow: `0 0 0 3px ${
                            selectedCollectibleGift?.backdrop_pattern_color || activeProfileSwatch.accent
                          }, 0 0 28px ${
                            selectedCollectibleGift?.backdrop_center_color || activeProfileSwatch.accent
                          }`,
                        }}
                      >
                        <Avatar
                          src={avatarUrl}
                          placeholderThumb={avatarPlaceholder}
                          idSeed={profile?.user_id || 1}
                          title={profile?.full_name || 'Mirage User'}
                          size={76}
                        />
                      </div>
                      <div
                        className="td-profile-name-row"
                        style={{
                          color:
                            selectedCollectibleGift || selectedProfileColorId !== null
                              ? '#fff'
                              : 'var(--text-primary)',
                          marginTop: 6,
                        }}
                      >
                        <span>{renderTextWithAppleEmojis(profile?.full_name || 'Mirage User', 16, 'cp_n')}</span>
                        {selectedCollectibleGift && apiClient ? (
                          <StickerPlayer
                            src={resolveGiftMediaUrls(selectedCollectibleGift, apiClient).stickerSrc}
                            fallbackSrc={resolveGiftMediaUrls(selectedCollectibleGift, apiClient).stickerThumbSrc}
                            format="auto"
                            emoji={selectedCollectibleGift.emoji || '🎁'}
                            size={18}
                            playMode="once"
                          />
                        ) : emojiStatusDoc && apiClient ? (
                          <StickerPlayer
                            src={apiClient.getDocumentUrl(emojiStatusDoc)}
                            fallbackSrc={apiClient.getDocumentThumbUrl(emojiStatusDoc)}
                            format="auto"
                            emoji="✨"
                            size={18}
                            playMode="once"
                          />
                        ) : (
                          <IconSparkles size={15} />
                        )}
                      </div>
                      <div
                        style={{
                          fontSize: 12.5,
                          color:
                            selectedCollectibleGift || selectedProfileColorId !== null
                              ? 'rgba(255,255,255,0.86)'
                              : 'var(--text-secondary)',
                        }}
                      >
                        в сети
                      </div>
                    </div>
                  </div>
                ) : (
                  /* Name / Reply Quote Live Preview (Screenshot 7!) */
                  <div className="td-color-preview-name-wrap">
                    <Avatar
                      src={avatarUrl}
                      placeholderThumb={avatarPlaceholder}
                      idSeed={profile?.user_id || 1}
                      title={profile?.full_name || 'Mirage User'}
                      size={36}
                    />
                    <div className="td-color-preview-bubble">
                      <div
                        className="td-color-preview-sender"
                        style={{ color: activeNameSwatch.colors[0] }}
                      >
                        {profile?.full_name || 'Mirage User'}
                      </div>
                      <div
                        className="td-color-preview-quote"
                        style={{
                          '--quote-stripe-bg': buildReplyStripeBackground(activeNameSwatch.colors),
                          background: `color-mix(in oklab, ${activeNameSwatch.colors[0]} 18%, transparent)`,
                        } as React.CSSProperties}
                      >
                        {selectedNameEmojiId && apiClient && (
                          <div className="td-color-quote-watermark" aria-hidden="true">
                            {[0, 1, 2, 3].map((n) => (
                              <AdaptiveEmojiGlyph
                                key={n}
                                url={apiClient.getDocumentUrl(selectedNameEmojiId)}
                                thumbUrl={apiClient.getDocumentThumbUrl(selectedNameEmojiId)}
                                color={activeNameSwatch.colors[0]}
                                size={n === 3 ? 13 : 16}
                                fallbackEmoji="✨"
                              />
                            ))}
                          </div>
                        )}
                        <div style={{ fontWeight: 700, fontSize: 12, color: activeNameSwatch.colors[0] }}>
                          {profile?.full_name || 'Mirage User'}
                        </div>
                        <div style={{ fontSize: 12.5, color: 'var(--text-primary)' }}>
                          Ваше исходное сообщение
                        </div>
                      </div>
                      <div style={{ fontSize: 13.5, lineHeight: 1.35, color: 'var(--text-primary)' }}>
                        Выбранным цветом выделяются Ваше имя и ответы на Ваши сообщения.
                      </div>
                      <div style={{ textAlign: 'right', fontSize: 11, color: 'var(--text-tertiary)', marginTop: 2 }}>
                        {nowTime}
                      </div>
                    </div>
                  </div>
                )}

                {/* Swatch Grid */}
                {colorTab === 'profile' ? (
                  <div className="td-color-swatch-grid cols-8">
                    {PROFILE_COLOR_SWATCHES.map((sw) => {
                      const isDual = sw.id >= 8;
                      const isSelected = !selectedCollectibleGift && selectedProfileColorId === sw.id;
                      return (
                        <button
                          key={sw.id}
                          type="button"
                          className={`td-color-swatch ${isSelected ? 'selected' : ''}`}
                          style={{
                            '--swatch-ring': sw.accent,
                            background: isDual
                              ? `linear-gradient(135deg, ${sw.colors[0]} 50%, ${sw.colors[1]} 50%)`
                              : sw.colors[0],
                          } as React.CSSProperties}
                          onClick={() => {
                            setSelectedCollectibleGift(null);
                            setSelectedProfileColorId(sw.id);
                          }}
                          aria-label={`Цвет профиля #${sw.id + 1}`}
                        />
                      );
                    })}
                  </div>
                ) : (
                  <div className="td-color-swatch-grid cols-7">
                    {NAME_COLOR_SWATCHES.map((sw) => {
                      const isSelected = selectedNameColorId === sw.id;
                      const bg =
                        sw.colors.length === 1
                          ? sw.colors[0]
                          : `linear-gradient(135deg, ${sw.colors[0]} 50%, ${sw.colors[1]} 50%)`;
                      return (
                        <button
                          key={sw.id}
                          type="button"
                          className={`td-color-swatch ${isSelected ? 'selected' : ''}`}
                          style={{
                            '--swatch-ring': sw.colors[0],
                            background: bg,
                          } as React.CSSProperties}
                          onClick={() => setSelectedNameColorId(sw.id)}
                          aria-label={`Цвет имени #${sw.id + 1}`}
                        >
                          {sw.colors.length === 3 && (
                            <span
                              className="td-swatch-diamond"
                              style={{ background: sw.colors[2] }}
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                )}

                {/* "Фоновый эмодзи" Selector Row + Popover (Screenshot 6!) */}
                <div style={{ position: 'relative' }}>
                  <button
                    type="button"
                    className="td-editor-row clickable td-bg-emoji-row"
                    onClick={() => setEmojiPickerOpen((v) => !v)}
                  >
                    <IconSparkles size={17} />
                    <span className="td-editor-row-label">Фоновый эмодзи</span>
                    <span className="td-editor-row-val" style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      {activeEmojiIdForTab && apiClient ? (
                        <AdaptiveEmojiGlyph
                          url={apiClient.getDocumentUrl(activeEmojiIdForTab)}
                          thumbUrl={apiClient.getDocumentThumbUrl(activeEmojiIdForTab)}
                          color={activeTintColor}
                          size={22}
                          fallbackEmoji="✨"
                        />
                      ) : (
                        <span style={{ color: 'var(--text-secondary)' }}>Нет</span>
                      )}
                    </span>
                  </button>

                  {emojiPickerOpen && (
                    <div ref={emojiPopoverRef} className="td-bg-emoji-popover">
                      <div ref={emojiPopoverScrollRef} className="td-bg-emoji-scroll ios-scroll">
                        {adaptiveBgGroups.map((group, gIdx) => (
                          <div
                            key={group.id}
                            ref={(el) => {
                              packSectionRefs.current[group.id] = el;
                            }}
                          >
                            {gIdx > 0 && (
                              <div className="td-bg-emoji-pack-title">{group.title}</div>
                            )}
                            <div className="td-bg-emoji-grid">
                              {gIdx === 0 && (
                                <button
                                  type="button"
                                  className={`td-bg-emoji-cell ${!activeEmojiIdForTab ? 'active' : ''}`}
                                  title="Убрать фоновый эмодзи"
                                  onClick={() => setActiveEmojiIdForTab(null)}
                                >
                                  <span style={{ fontSize: 16, fontWeight: 700, color: activeTintColor }}>⊘</span>
                                </button>
                              )}
                              {group.items.slice(0, 64).map((ce) => {
                                const docId = ce.document_id_str || String(ce.document_id);
                                const src = apiClient ? apiClient.getDocumentUrl(docId) : null;
                                const thumb = apiClient ? apiClient.getDocumentThumbUrl(docId) : null;
                                return (
                                  <button
                                    key={`${group.id}_${docId}`}
                                    type="button"
                                    className={`td-bg-emoji-cell ${activeEmojiIdForTab === docId ? 'active' : ''}`}
                                    title={`${ce.emoji} · ${ce.pack_title}`}
                                    onClick={() => setActiveEmojiIdForTab(docId)}
                                  >
                                    <AdaptiveEmojiGlyph
                                      url={src}
                                      thumbUrl={thumb}
                                      color={activeTintColor}
                                      size={24}
                                      fallbackEmoji={ce.emoji}
                                    />
                                  </button>
                                );
                              })}
                            </div>
                          </div>
                        ))}
                        {adaptiveBgGroups.length === 0 && (
                          <div style={{ padding: 14, textAlign: 'center', fontSize: 12, color: 'var(--text-secondary)' }}>
                            {t('stg_loading')}
                          </div>
                        )}
                      </div>
                      {adaptiveBgGroups.length > 0 && (
                        <div className="td-bg-emoji-footer">
                          <div className="td-bg-emoji-footer-packs ios-scroll">
                            {adaptiveBgGroups.map((group) => {
                              const first = group.items[0];
                              const firstId =
                                group.iconDocId ||
                                (first ? first.document_id_str || String(first.document_id) : null);
                              return (
                                <button
                                  key={`ft_${group.id}`}
                                  type="button"
                                  className="td-bg-emoji-footer-btn"
                                  title={group.title}
                                  onClick={() => {
                                    const target = packSectionRefs.current[group.id];
                                    if (target) {
                                      target.scrollIntoView({ behavior: 'smooth', block: 'start' });
                                    }
                                  }}
                                >
                                  {firstId && apiClient ? (
                                    <AdaptiveEmojiGlyph
                                      url={apiClient.getDocumentUrl(firstId)}
                                      thumbUrl={apiClient.getDocumentThumbUrl(firstId)}
                                      color={activeTintColor}
                                      size={18}
                                      fallbackEmoji={first?.emoji || '✨'}
                                    />
                                  ) : (
                                    <span>✨</span>
                                  )}
                                </button>
                              );
                            })}
                          </div>
                        </div>
                      )}
                    </div>
                  )}
                </div>

                {/* Reset Profile Color */}
                {colorTab === 'profile' && (
                  <button
                    type="button"
                    className="td-editor-row clickable"
                    style={{ color: 'var(--tg-accent)', fontWeight: 500 }}
                    onClick={() => void handleResetProfileColor()}
                  >
                    <span>Сбросить цвет профиля</span>
                  </button>
                )}

                <div className="td-color-desc-hint">
                  {colorTab === 'profile' ? (
                    <>
                      Вы можете изменить цвет своего имени и оформление ответов на Ваши сообщения.{' '}
                      <button
                        type="button"
                        className="td-inline-link-btn"
                        onClick={() => setColorTab('name')}
                      >
                        Изменить ›
                      </button>
                    </>
                  ) : (
                    'В этот цвет будет окрашено Ваше имя, а также отправленные Вами ссылки и цитаты Ваших сообщений в ответах.'
                  )}
                </div>

                {/* Collectible Star Gifts ("Мои") — matches Screenshots 4 & 5! */}
                {colorTab === 'profile' && (
                  uniqueGifts.length > 0 ? (
                    <div className="td-color-gifts-section">
                      <div className="td-color-gifts-pill-row">
                        <span className="td-color-gifts-chip active">Мои</span>
                      </div>
                      <div className="td-color-gifts-grid">
                        {uniqueGifts.map((g) => {
                          const gm = resolveGiftMediaUrls(g, apiClient);
                          const isPicked = selectedCollectibleGift?.id === g.id;
                          return (
                            <button
                              key={g.id}
                              type="button"
                              className={`td-color-gift-tile ${isPicked ? 'selected' : ''}`}
                              style={{
                                background: `radial-gradient(circle at 50% 45%, ${gm.center} 0%, ${gm.edge} 90%)`,
                              }}
                              onClick={() =>
                                setSelectedCollectibleGift((cur) => (cur?.id === g.id ? null : g))
                              }
                              title={`${g.title}${g.unique_number ? ` #${g.unique_number}` : ''}`}
                            >
                              <GiftBackdropPattern
                                patternUrl={gm.patternSrc}
                                patternThumbUrl={gm.patternThumbSrc}
                                patternColor={gm.patternColor}
                                variant="card"
                              />
                              <StickerPlayer
                                src={gm.stickerSrc}
                                fallbackSrc={gm.stickerThumbSrc}
                                format="auto"
                                emoji={g.emoji || '🎁'}
                                size={62}
                                playMode="once"
                              />
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : (
                    <div className="td-color-empty-gifts">
                      <IconGift size={28} />
                      <div>У Вас нет подарков, которые подходят для оформления обложки профиля.</div>
                    </div>
                  )
                )}
              </div>
            )}
          </div>
          <CustomScrollbar
            scrollRef={scrollRef}
            variant="list"
            contentVersion={`pe_${view}_${colorTab}_${uniqueGifts.length}_${emojiPickerOpen}`}
          />
        </div>

        {/* Sticky Bottom CTA Button: "ПРИМЕНИТЬ СТИЛЬ" or "НОСИТЬ" */}
        {view === 'color' && (
          <div className="td-color-footer">
            <button
              type="button"
              className={`td-color-apply-btn ${!hasRealPremium ? 'is-locked' : ''}`}
              disabled={applying}
              onClick={() => void handleApplyColorStyle()}
            >
              {!hasRealPremium && <IconLock size={14} />}
              <span>
                {applying
                  ? 'ПРИМЕНЕНИЕ...'
                  : colorTab === 'profile' && selectedCollectibleGift
                    ? 'НОСИТЬ'
                    : 'ПРИМЕНИТЬ СТИЛЬ'}
              </span>
            </button>
          </div>
        )}
      </div>
    </div>

    <PremiumPromoModal
      isOpen={premiumPromoStep !== null}
      initialStep={premiumPromoStep || 'feature'}
      apiClient={apiClient}
      onClose={() => setPremiumPromoStep(null)}
      onOpenChat={(chatId) => {
        setPremiumPromoStep(null);
        onClose();
        onOpenChat?.(chatId);
      }}
    />

    {usernameDialogOpen && (
      <div
        className="ios-modal-backdrop"
        style={{ zIndex: 340 }}
        onClick={(e) => {
          if (e.target === e.currentTarget && !savingUsername) setUsernameDialogOpen(false);
        }}
      >
        <div
          className="td-username-dialog"
          role="dialog"
          aria-modal="true"
          aria-label={t('prof_username')}
          onClick={(e) => e.stopPropagation()}
        >
          <div className="td-username-dialog-title">{t('prof_username')}</div>
          <label className="td-username-label">@username</label>
          <input
            type="text"
            className="td-username-input"
            value={usernameDraft}
            autoFocus
            placeholder="username"
            onChange={(e) => setUsernameDraft(e.target.value.replace(/^@+/, ''))}
          />
          {usernameStatus.checking ? (
            <div className="td-username-hint">
              {lang === 'en' ? 'Checking availability...' : 'Проверка доступности...'}
            </div>
          ) : usernameStatus.error ? (
            <div className="td-username-hint is-error">{usernameStatus.error}</div>
          ) : usernameDraft.trim() && usernameStatus.available && usernameDraft.trim() !== currentUsername ? (
            <div className="td-username-hint is-ok">
              @{usernameDraft.trim()} {lang === 'en' ? 'is available.' : 'свободно.'}
            </div>
          ) : null}
          <div className="td-username-rules">
            {lang === 'en'
              ? 'You can choose a username on Telegram. Other people will be able to find you by this username without needing your phone number. Minimum length is 5 characters (a-z, 0-9, _).'
              : 'Вы можете выбрать публичное имя пользователя. Другие пользователи смогут найти Вас по этому имени без номера телефона. Можно использовать a-z, 0-9 и _. Минимальная длина — 5 символов.'}
          </div>
          <div className="td-username-actions">
            <button
              type="button"
              className="td-username-btn"
              disabled={savingUsername}
              onClick={() => setUsernameDialogOpen(false)}
            >
              {t('cancel')}
            </button>
            <button
              type="button"
              className="td-username-btn is-primary"
              disabled={
                savingUsername ||
                usernameStatus.checking ||
                Boolean(usernameStatus.error) ||
                (usernameDraft.trim() !== '' && usernameDraft.trim() !== currentUsername && usernameStatus.available === false)
              }
              onClick={async () => {
                if (!apiClient || savingUsername) return;
                const clean = usernameDraft.trim().replace(/^@+/, '');
                setSavingUsername(true);
                try {
                  const res = await apiClient.updateUsername(clean);
                  const saved = res.username || '';
                  setCurrentUsername(saved);
                  onProfileStyleApplied({ username: saved || null });
                  setUsernameDialogOpen(false);
                  showToast(
                    saved
                      ? lang === 'en'
                        ? `Username updated: @${saved}`
                        : `Имя пользователя обновлено: @${saved}`
                      : lang === 'en'
                        ? 'Username removed'
                        : 'Имя пользователя удалено',
                    'success'
                  );
                } catch (err) {
                  const msg = err instanceof Error ? err.message : 'Ошибка обновления @username';
                  setUsernameStatus({ checking: false, available: false, error: msg });
                } finally {
                  setSavingUsername(false);
                }
              }}
            >
              {t('save')}
            </button>
          </div>
        </div>
      </div>
    )}
  </>,
  document.body
  );
};
