import React, { useCallback, useEffect, useId, useRef, useState } from 'react';
import QRCode from 'qrcode';
import {
  AccountProfile,
  ActiveSessionRecord,
  BlockedPeerRecord,
  ChatFolderRecord,
  ChatRecord,
  DaemonStatus,
  LiquidGlassConfig,
  MirageSettings,
  MusicTrack,
  NoiseSuppressionLevel,
  PrivacySecurityOverviewResponse,
  ProfileShowcaseResponse,
  StorageStatsResponse,
  WallpaperItem,
  WebAuthorizationRecord,
} from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { trimMediaRamCaches } from '../api/mediaCache';
import { CallMediaDeviceOption, listCallMediaDevices } from '../calls/webrtcCallEngine';
import { GlassSlider, GlassSwitch } from './LiquidPrimitives';
import { ConfirmDialog } from './ConfirmDialog';
import { ProfileShowcaseModal } from './ProfileShowcaseModal';
import { Avatar } from './Avatar';
import { useToast } from './LiquidToast';
import { useI18n } from '../utils/i18n';
import { ActiveRecording, startMicRecording } from '../audio/wavRecorder';
import { soundPreviewManager } from '../utils/soundPreviewManager';
import {
  BUILTIN_THEMES,
  CustomThemeDefinition,
  loadImportedThemes,
  parseTelegramThemeFile,
  saveImportedThemes,
} from '../utils/themeEngine';
import {
  IconCheck,
  IconClock,
  IconClose,
  IconEdit,
  IconEye,
  IconEyeOff,
  IconFolder,
  IconGhost,
  IconGift,
  IconGlobe,
  IconLock,
  IconMic,
  IconMonitor,
  IconPalette,
  IconPause,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconSearch,
  IconSettings,
  IconShield,
  IconTrash,
  IconVolumeOn,
} from './Icons';

export type SettingsSectionId =
  | 'profile'
  | 'appearance'
  | 'folders'
  | 'privacy'
  | 'audio'
  | 'language'
  | 'advanced'
  | 'about';

interface SettingsViewProps {
  settings: MirageSettings;
  onSave: (newSettings: MirageSettings) => Promise<void>;
  onThemeChangeRealtime: (theme: LiquidGlassConfig) => void;
  onApplyCustomIcons: (dir: string) => Promise<number>;
  customIcons?: Record<string, string>;
  status: DaemonStatus | null;
  onTrimRam: () => Promise<void> | void;
  onClose: () => void;
  apiClient: MirageApiClient | null;
  onOpenSavedMessages?: () => void;
  onMarkAllRead?: () => void;
  folders?: ChatFolderRecord[];
  onFoldersChange?: (folders: ChatFolderRecord[]) => void;
  chats?: ChatRecord[];
  selfChatId?: number | null;
  onBulkMuteChats?: (muted: boolean) => Promise<void>;
  onPlayTrack?: (track: MusicTrack) => void;
  activeSection?: string;
  onSelectSection?: (sec: SettingsSectionId) => void;
  currentAccent?: string;
  onAccentChange?: (accent: string) => void;
  wallpaperPreset?: string;
  customWallpaperUrl?: string | null;
  onWallpaperChange?: (preset: string, customUrl?: string | null) => void;
  onPasscodeChanged?: () => void;
}

const ACCENTS = [
  { id: 'blue', label: 'Night Blue', color: '#2b5278' },
  { id: 'mono', label: 'Pure Black OLED', color: '#26262a' },
  { id: 'sage', label: 'Шалфей', color: '#587863' },
  { id: 'taupe', label: 'Камень', color: '#786258' },
  { id: 'indigo', label: 'Индиго', color: '#5854b8' },
  { id: 'rose', label: 'Роза', color: '#a83c56' },
];

const WALLPAPERS = [
  { id: 'obsidian', label: 'Pure Black', preview: '#000000' },
  { id: 'doodle', label: 'Узор TG', preview: 'radial-gradient(circle at 30% 30%, #16181f, #050507)' },
  { id: 'mesh', label: 'Night Dark', preview: '#0e1621' },
  { id: 'grid', label: 'Сетка', preview: 'linear-gradient(135deg, #121216 0%, #000000 100%)' },
];

const FONT_OPTIONS = [
  'Segoe UI',
  'Open Sans',
  'Inter',
  'Roboto',
  'SF Pro Display',
  'JetBrains Mono',
];

const SECTION_META: Record<
  SettingsSectionId,
  { title: string; subtitle: string; tint: string; icon: React.ReactNode }
> = {
  profile: {
    title: 'Профиль и аккаунт',
    subtitle: 'Личные данные, QR-код и витрина Telegram Stars',
    tint: '#3390ec',
    icon: <IconMonitor size={18} />,
  },
  appearance: {
    title: 'Оформление и темы',
    subtitle: 'Темы, палитра, обои и параметры интерфейса применяются мгновенно',
    tint: '#ff4f79',
    icon: <IconPalette size={18} />,
  },
  folders: {
    title: 'Папки чатов',
    subtitle: 'Организация диалогов по категориям, типам чатов и фильтрам',
    tint: '#3390ec',
    icon: <IconFolder size={18} />,
  },
  privacy: {
    title: 'Приватность и Призрак',
    subtitle: 'Невидимость, история удалений в чате, фильтры, код-пароль и активные сессии',
    tint: '#6e6ce8',
    icon: <IconGhost size={18} />,
  },
  audio: {
    title: 'Уведомления, Звук и Сеть',
    subtitle: 'Всплывающие уведомления, свой звук, устройства звонков, RNNoise и прокси',
    tint: '#ff9f0a',
    icon: <IconMic size={18} />,
  },
  language: {
    title: 'Язык',
    subtitle: 'Язык интерфейса и встроенный перевод сообщений Telegram',
    tint: '#10b981',
    icon: <IconGlobe size={18} />,
  },
  advanced: {
    title: 'Память и производительность',
    subtitle: 'Управление оперативной памятью, автозагрузкой и окном приложения',
    tint: '#38bdf8',
    icon: <IconSettings size={18} />,
  },
  about: {
    title: 'О клиенте Mirage',
    subtitle: 'Архитектура клиента, версии модулей и состояние локального демона',
    tint: '#8e8e93',
    icon: <IconLock size={18} />,
  },
};

function toDb(rms: number): string {
  if (!Number.isFinite(rms) || rms <= 1e-6) return '-96 dB';
  return `${(20 * Math.log10(rms)).toFixed(1)} dB`;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  onSave,
  onThemeChangeRealtime,
  onApplyCustomIcons,
  status,
  onTrimRam,
  onClose,
  apiClient,
  onOpenSavedMessages,
  folders: initialFolders = [],
  onFoldersChange,
  chats = [],
  selfChatId = null,
  onBulkMuteChats,
  onPlayTrack,
  activeSection: externalSection,
  currentAccent = 'mono',
  onAccentChange,
  wallpaperPreset = 'obsidian',
  customWallpaperUrl = null,
  onWallpaperChange,
  onPasscodeChanged,
}) => {
  const { showToast } = useToast();
  const baseId = useId();
  const [draft, setDraft] = useState<MirageSettings>(settings);
  const [saveState, setSaveState] = useState<'saved' | 'saving' | 'dirty'>('saved');
  const saveTimerRef = useRef<number | null>(null);
  const saveChainRef = useRef<Promise<void>>(Promise.resolve());

  const normalizedSection: SettingsSectionId = (
    externalSection &&
    ['profile', 'appearance', 'folders', 'privacy', 'audio', 'language', 'advanced', 'about'].includes(
      externalSection
    )
      ? externalSection
      : 'profile'
  ) as SettingsSectionId;

  const [profile, setProfile] = useState<AccountProfile | null>(null);
  const [showcase, setShowcase] = useState<ProfileShowcaseResponse | null>(null);
  const [showcaseOpen, setShowcaseOpen] = useState(false);
  const [qrUrl, setQrUrl] = useState<string>('');
  const [sessions, setSessions] = useState<ActiveSessionRecord[]>([]);
  const [sessionsLoading, setSessionsLoading] = useState(false);

  // Passcode management
  const [passcodeEnabled, setPasscodeEnabled] = useState(settings.privacy.passcode_enabled);
  const [currentPasscode, setCurrentPasscode] = useState('');
  const [newPasscode, setNewPasscode] = useState('');
  const [confirmPasscode, setConfirmPasscode] = useState('');

  // Folder editor (create + edit)
  const [folders, setFolders] = useState<ChatFolderRecord[]>(initialFolders);
  const [editingFolderId, setEditingFolderId] = useState<number | null>(null);
  const [newFolderTitle, setNewFolderTitle] = useState('');
  const [includePriv, setIncludePriv] = useState(true);
  const [includeGrp, setIncludeGrp] = useState(true);
  const [includeChan, setIncludeChan] = useState(false);
  const [includeBots, setIncludeBots] = useState(false);
  const [excludeArchived, setExcludeArchived] = useState(false);
  const [excludeMuted, setExcludeMuted] = useState(false);

  // Audio devices & RNNoise A/B test
  const [mediaDevices, setMediaDevices] = useState<CallMediaDeviceOption[]>([]);
  const [micTesting, setMicTesting] = useState(false);
  const [micStats, setMicStats] = useState<string | null>(null);
  const [micTestResult, setMicTestResult] = useState<{
    rawUrl: string;
    denoisedUrl: string;
    frames: number;
    vadPct: number;
    inputDb: string;
    outputDb: string;
  } | null>(null);
  const notifSoundInputRef = useRef<HTMLInputElement | null>(null);
  const [uploadingNotifSound, setUploadingNotifSound] = useState(false);
  const callRingtoneInputRef = useRef<HTMLInputElement | null>(null);
  const [uploadingRingtone, setUploadingRingtone] = useState(false);
  const [activePreviewKey, setActivePreviewKey] = useState<string | null>(() =>
    soundPreviewManager.getActiveKey()
  );
  const ringtonePreviewPlaying = activePreviewKey === 'ringtone';
  const notifPreviewPlaying = activePreviewKey === 'notif';
  const [pendingScalePct, setPendingScalePct] = useState<number>(
    settings.theme.ui_scale_percent || 100
  );
  useEffect(() => {
    setPendingScalePct(settings.theme.ui_scale_percent || 100);
  }, [settings.theme.ui_scale_percent]);
  const [privacyOverview, setPrivacyOverview] = useState<PrivacySecurityOverviewResponse | null>(
    null
  );
  const [privacyLoading, setPrivacyLoading] = useState(false);
  const [privacySavingKey, setPrivacySavingKey] = useState<string | null>(null);
  const [blockedOpen, setBlockedOpen] = useState(false);
  const [blockedPeers, setBlockedPeers] = useState<BlockedPeerRecord[]>([]);
  const [blockedLoading, setBlockedLoading] = useState(false);
  const [webSessionsOpen, setWebSessionsOpen] = useState(false);
  const [webSessions, setWebSessions] = useState<WebAuthorizationRecord[]>([]);
  const [webSessionsLoading, setWebSessionsLoading] = useState(false);
  const [securityDrawer, setSecurityDrawer] = useState<'2fa' | 'email' | null>(null);
  const [twoFaCurrent, setTwoFaCurrent] = useState('');
  const [twoFaNew, setTwoFaNew] = useState('');
  const [twoFaHint, setTwoFaHint] = useState('');
  const [twoFaEmail, setTwoFaEmail] = useState('');
  const [twoFaShowCur, setTwoFaShowCur] = useState(false);
  const [twoFaShowNew, setTwoFaShowNew] = useState(false);
  const [twoFaSaving, setTwoFaSaving] = useState(false);
  const [loginEmailInput, setLoginEmailInput] = useState('');
  const [loginEmailCode, setLoginEmailCode] = useState('');
  const [loginEmailStep, setLoginEmailStep] = useState<'input' | 'code'>('input');
  const [loginEmailSaving, setLoginEmailSaving] = useState(false);
  const [blockPickerQuery, setBlockPickerQuery] = useState('');
  const [blockBusyId, setBlockBusyId] = useState<number | null>(null);
  const [editingPrivacyKey, setEditingPrivacyKey] = useState<string | null>(null);
  const [privacyExcQuery, setPrivacyExcQuery] = useState('');
  const [confirmTerminateOthersOpen, setConfirmTerminateOthersOpen] = useState(false);
  const [storageStats, setStorageStats] = useState<StorageStatsResponse | null>(null);
  const [storageLoading, setStorageLoading] = useState(false);
  const [selectedCacheBuckets, setSelectedCacheBuckets] = useState<string[]>([
    'media',
    'docs',
    'thumbs',
    'lottie',
    'stories',
    'album_art',
    'uploads',
  ]);
  const [byokApiId, setByokApiId] = useState('');
  const [byokApiHash, setByokApiHash] = useState('');
  const [byokSaving, setByokSaving] = useState(false);
  const [clearingStorage, setClearingStorage] = useState(false);
  const [logoutOpen, setLogoutOpen] = useState(false);
  const [logoutClearCache, setLogoutClearCache] = useState(false);
  const [logoutArchiveVault, setLogoutArchiveVault] = useState(true);
  const [loggingOut, setLoggingOut] = useState(false);
  const passcodeCardRef = useRef<HTMLElement | null>(null);
  const passcodeInputRef = useRef<HTMLInputElement | null>(null);
  const sessionsCardRef = useRef<HTMLElement | null>(null);
  const { t, lang } = useI18n();
  const [langQuery, setLangQuery] = useState('');
  const [notifChatQuery, setNotifChatQuery] = useState('');
  const [notifChatFilter, setNotifChatFilter] = useState<'all' | 'private' | 'groups' | 'channels' | 'selected'>('all');
  const [bulkMuting, setBulkMuting] = useState(false);
  const micTestTimerRef = useRef<number | null>(null);
  const micTestRecRef = useRef<ActiveRecording | null>(null);
  const mountedRef = useRef(true);

  const [iconsDir, setIconsDir] = useState(settings.theme.custom_icons_dir || '');

  // Imported themes & PC wallpaper gallery
  const [importedThemes, setImportedThemes] = useState<CustomThemeDefinition[]>(loadImportedThemes);
  const [wallpaperGallery, setWallpaperGallery] = useState<WallpaperItem[]>([]);
  const [uploadingWallpaper, setUploadingWallpaper] = useState(false);

  const persistNow = useCallback(
    (next: MirageSettings, silent = true) => {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      setSaveState('saving');
      saveChainRef.current = saveChainRef.current
        .then(() => onSave(next))
        .then(() => {
          setSaveState('saved');
          if (!silent) {
            showToast('Настройки сохранены в Vault', 'success');
          }
        })
        .catch(() => {
          setSaveState('dirty');
          showToast('Ошибка сохранения настроек', 'danger');
        });
    },
    [onSave, showToast]
  );

  const schedulePersist = useCallback(
    (next: MirageSettings) => {
      setSaveState('dirty');
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
      }
      saveTimerRef.current = window.setTimeout(() => {
        saveTimerRef.current = null;
        persistNow(next, true);
      }, 360);
    },
    [persistNow]
  );

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
      }
      if (micTestTimerRef.current !== null) {
        window.clearTimeout(micTestTimerRef.current);
        micTestTimerRef.current = null;
      }
      micTestRecRef.current?.cancel();
      micTestRecRef.current = null;
      soundPreviewManager.stop();
    };
  }, []);

  useEffect(() => soundPreviewManager.subscribe(setActivePreviewKey), []);

  useEffect(() => {
    return () => {
      if (micTestResult?.rawUrl) URL.revokeObjectURL(micTestResult.rawUrl);
    };
  }, [micTestResult?.rawUrl]);

  const refreshAudioDevices = useCallback(async () => {
    const devs = await listCallMediaDevices();
    setMediaDevices(devs);
  }, []);

  useEffect(() => {
    if (normalizedSection === 'appearance' && apiClient) {
      apiClient
        .listWallpapers()
        .then(setWallpaperGallery)
        .catch(() => {});
    }
    if (normalizedSection === 'audio') {
      void refreshAudioDevices();
    }
  }, [normalizedSection, apiClient, refreshAudioDevices]);

  useEffect(() => {
    setDraft(settings);
    setPasscodeEnabled(settings.privacy.passcode_enabled);
    setIconsDir(settings.theme.custom_icons_dir || '');
    setPendingScalePct(settings.theme.ui_scale_percent || 100);
  }, [settings]);

  useEffect(() => {
    setFolders(initialFolders);
  }, [initialFolders]);

  useEffect(() => {
    if (!apiClient) return;
    apiClient
      .getProfile()
      .then((p) => {
        setProfile(p);
        const link = p.username ? `https://t.me/${p.username}` : `tg://user?id=${p.user_id}`;
        QRCode.toDataURL(link, { width: 160, margin: 1 }).then(setQrUrl).catch(() => {});
      })
      .catch(() => {});
    apiClient.getProfileShowcase().then(setShowcase).catch(() => {});
  }, [apiClient]);

  const loadPrivacyOverview = useCallback(() => {
    if (!apiClient) return;
    setPrivacyLoading(true);
    apiClient
      .getPrivacyOverview()
      .then(setPrivacyOverview)
      .catch(() => {})
      .finally(() => setPrivacyLoading(false));
  }, [apiClient]);

  const loadStorageStats = useCallback(() => {
    if (!apiClient) return;
    setStorageLoading(true);
    apiClient
      .getStorageStats()
      .then(setStorageStats)
      .catch(() => {})
      .finally(() => setStorageLoading(false));
  }, [apiClient]);

  useEffect(() => {
    if (normalizedSection === 'privacy' && apiClient) {
      setSessionsLoading(true);
      apiClient
        .listSessions()
        .then(setSessions)
        .catch(() => {})
        .finally(() => setSessionsLoading(false));
      loadPrivacyOverview();
    }
    if (normalizedSection === 'advanced' && apiClient) {
      loadStorageStats();
    }
  }, [normalizedSection, apiClient, loadPrivacyOverview, loadStorageStats]);

  const applyPatch = (
    updater: (prev: MirageSettings) => MirageSettings,
    mode: 'instant' | 'debounced' | 'manual' = 'instant'
  ) => {
    setDraft((prev) => {
      const next = updater(prev);
      if (mode === 'instant') {
        persistNow(next, true);
      } else if (mode === 'debounced') {
        schedulePersist(next);
      } else {
        setSaveState('dirty');
      }
      return next;
    });
  };

  const updateTheme = (patch: Partial<LiquidGlassConfig>, mode: 'instant' | 'debounced' = 'instant') => {
    applyPatch((prev) => {
      const nextTheme = { ...prev.theme, ...patch };
      onThemeChangeRealtime(nextTheme);
      return { ...prev, theme: nextTheme };
    }, mode);
  };

  const handleSaveAll = async () => {
    persistNow(draft, false);
  };

  const handlePasscodeSubmit = async (remove = false) => {
    if (!apiClient) return;
    try {
      await apiClient.setPasscode({
        current_passcode: passcodeEnabled ? currentPasscode : undefined,
        new_passcode: remove ? undefined : newPasscode,
      });
      setPasscodeEnabled(!remove);
      setCurrentPasscode('');
      setNewPasscode('');
      onPasscodeChanged?.();
      showToast(remove ? 'Код-пароль снят' : 'Код-пароль установлен', 'success');
    } catch {
      showToast('Не удалось изменить код-пароль (проверьте текущий)', 'danger');
    }
  };

  const handleTerminateSession = async (hashStr: string) => {
    if (!apiClient || !hashStr || hashStr === '0') return;
    try {
      await apiClient.terminateSession(hashStr);
      setSessions((prev) =>
        prev.filter((s) => (s.hash_str || String(s.hash)) !== hashStr)
      );
      showToast('Сессия завершена', 'success');
    } catch {
      showToast('Не удалось завершить сессию', 'danger');
    }
  };

  const handleTerminateAllOtherSessions = async () => {
    if (!apiClient) return;
    setConfirmTerminateOthersOpen(false);
    try {
      await apiClient.terminateAllOtherSessions();
      setSessions((prev) => prev.filter((s) => s.current));
      loadPrivacyOverview();
      showToast('Все остальные сеансы завершены', 'success');
    } catch {
      showToast('Не удалось завершить другие сеансы', 'danger');
    }
  };

  const handleSubmit2Fa = async (disable: boolean) => {
    if (!apiClient || twoFaSaving) return;
    const hasExisting = Boolean(privacyOverview?.security.has_password);
    if (hasExisting && !twoFaCurrent) {
      showToast('Введите текущий облачный пароль 2FA', 'danger');
      return;
    }
    if (!disable && twoFaNew.length < 1) {
      showToast('Введите новый пароль 2FA', 'danger');
      return;
    }
    setTwoFaSaving(true);
    try {
      await apiClient.update2FaPassword({
        current_password: hasExisting ? twoFaCurrent : null,
        new_password: disable ? null : twoFaNew,
        hint: disable ? null : twoFaHint.trim(),
        email: disable ? null : twoFaEmail.trim() || null,
      });
      setTwoFaCurrent('');
      setTwoFaNew('');
      setTwoFaHint('');
      setTwoFaEmail('');
      setSecurityDrawer(null);
      loadPrivacyOverview();
      showToast(disable ? 'Облачный пароль 2FA отключён' : 'Облачный пароль 2FA обновлён', 'success');
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Ошибка обновления 2FA', 'danger');
    } finally {
      setTwoFaSaving(false);
    }
  };

  const handleSendLoginEmailCode = async () => {
    if (!apiClient || !loginEmailInput.trim() || loginEmailSaving) return;
    setLoginEmailSaving(true);
    try {
      await apiClient.sendLoginEmailCode(loginEmailInput.trim());
      setLoginEmailStep('code');
      showToast('Код подтверждения отправлен на почту', 'success');
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Не удалось отправить код на почту', 'danger');
    } finally {
      setLoginEmailSaving(false);
    }
  };

  const handleVerifyLoginEmail = async () => {
    if (!apiClient || !loginEmailCode.trim() || loginEmailSaving) return;
    setLoginEmailSaving(true);
    try {
      await apiClient.verifyLoginEmail(loginEmailCode.trim());
      setLoginEmailStep('input');
      setLoginEmailInput('');
      setLoginEmailCode('');
      setSecurityDrawer(null);
      loadPrivacyOverview();
      showToast('Почта для входа подтверждена', 'success');
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Неверный код подтверждения почты', 'danger');
    } finally {
      setLoginEmailSaving(false);
    }
  };

  const handleClearStorageCache = async () => {
    if (!apiClient || selectedCacheBuckets.length === 0 || clearingStorage) return;
    setClearingStorage(true);
    try {
      const res = await apiClient.clearStorageCache(selectedCacheBuckets);
      trimMediaRamCaches(true);
      loadStorageStats();
      const mb = (res.freed_bytes / (1024 * 1024)).toFixed(2);
      showToast(`Кэш очищен: освобождено ${mb} MB (Сейф не затронут)`, 'success');
    } catch {
      showToast('Не удалось очистить кэш', 'danger');
    } finally {
      setClearingStorage(false);
    }
  };

  const handleLogoutAccount = async () => {
    if (!apiClient || loggingOut) return;
    setLoggingOut(true);
    try {
      await apiClient.logout({
        clear_cache: logoutClearCache,
        archive_vault: logoutArchiveVault,
      });
      trimMediaRamCaches(true);
      setLogoutOpen(false);
      showToast('Вы вышли из аккаунта', 'info');
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Ошибка выхода из аккаунта', 'danger');
    } finally {
      setLoggingOut(false);
    }
  };

  const resetFolderForm = () => {
    setEditingFolderId(null);
    setNewFolderTitle('');
    setIncludePriv(true);
    setIncludeGrp(true);
    setIncludeChan(false);
    setIncludeBots(false);
    setExcludeArchived(false);
    setExcludeMuted(false);
  };

  const beginEditFolder = (f: ChatFolderRecord) => {
    setEditingFolderId(f.id);
    setNewFolderTitle(f.title);
    setIncludePriv(Boolean(f.include_private));
    setIncludeGrp(Boolean(f.include_groups));
    setIncludeChan(Boolean(f.include_channels));
    setIncludeBots(Boolean(f.include_bots));
    setExcludeArchived(Boolean(f.exclude_archived));
    setExcludeMuted(Boolean(f.exclude_muted));
  };

  const handleSaveFolder = async () => {
    if (!apiClient || !newFolderTitle.trim()) return;
    const existing = editingFolderId !== null ? folders.find((f) => f.id === editingFolderId) : undefined;
    const folder: ChatFolderRecord = {
      id: existing ? existing.id : Math.floor((Date.now() % 100000) + 10),
      title: newFolderTitle.trim(),
      icon: existing?.icon || 'folder',
      include_private: includePriv,
      include_groups: includeGrp,
      include_channels: includeChan,
      include_bots: includeBots,
      exclude_archived: excludeArchived,
      exclude_muted: excludeMuted,
      included_chat_ids: existing?.included_chat_ids ?? [],
      excluded_chat_ids: existing?.excluded_chat_ids ?? [],
      sort_order: existing?.sort_order ?? folders.length + 1,
    };
    try {
      const saved = await apiClient.upsertFolder(folder);
      const next = existing
        ? folders.map((f) => (f.id === saved.id ? saved : f))
        : [...folders, saved];
      setFolders(next);
      onFoldersChange?.(next);
      resetFolderForm();
      showToast(
        existing ? `Папка «${saved.title}» обновлена` : `Папка «${saved.title}» создана`,
        'success'
      );
    } catch {
      showToast('Не удалось сохранить папку', 'danger');
    }
  };

  const handleDeleteFolder = async (id: number) => {
    if (!apiClient) return;
    try {
      await apiClient.deleteFolder(id);
      const next = folders.filter((f) => f.id !== id);
      setFolders(next);
      onFoldersChange?.(next);
      if (editingFolderId === id) {
        resetFolderForm();
      }
      showToast('Папка удалена', 'info');
    } catch {
      showToast('Ошибка удаления папки', 'danger');
    }
  };

  const playAudioUrlOnSpeaker = (url: string, key: 'mic-raw' | 'mic-rnnoise' = 'mic-rnnoise') => {
    void soundPreviewManager
      .play(key, {
        audioUrl: url,
        volumePct: 100,
        maxDurationMs: 10000,
      })
      .then((started) => {
        if (!started && soundPreviewManager.getActiveKey() === null && mountedRef.current) {
          // toggle off is normal; real playback failure is rare for local blob/data URL
        }
      });
  };

  const playSpeakerChime = async () => {
    await soundPreviewManager.play('speaker-chime', {
      volumePct: 80,
      maxDurationMs: 650,
      playWebAudio: (ctx) => {
        const now = ctx.currentTime;
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(523.25, now);
        osc.frequency.setValueAtTime(659.25, now + 0.14);
        gain.gain.setValueAtTime(0.001, now);
        gain.gain.exponentialRampToValueAtTime(0.14, now + 0.04);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.42);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now);
        osc.stop(now + 0.44);
        return {
          durationMs: 550,
          stop: () => {
            try {
              osc.stop();
              osc.disconnect();
            } catch {
              // ignore
            }
          },
        };
      },
    });
  };

  const previewNotifSound = async () => {
    const volPct = Math.min(100, Math.max(0, Number(draft.advanced.notification_sound_volume ?? 80)));
    const customFile = draft.advanced.custom_notification_sound;
    await soundPreviewManager.play('notif', {
      tauriFileName: customFile || null,
      audioUrl: customFile && apiClient ? apiClient.getNotificationSoundUrl(customFile) : null,
      volumePct: volPct,
      maxDurationMs: 4500,
      playWebAudio: (ctx, volume) => {
        const now = ctx.currentTime;
        const peak = Math.max(0.02, 0.16 * volume);
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(587.33, now);
        osc.frequency.setValueAtTime(783.99, now + 0.12);
        gain.gain.setValueAtTime(0.001, now);
        gain.gain.exponentialRampToValueAtTime(peak, now + 0.03);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.4);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now);
        osc.stop(now + 0.42);
        return {
          durationMs: 550,
          stop: () => {
            try {
              osc.stop();
              osc.disconnect();
            } catch {
              // ignore
            }
          },
        };
      },
    });
  };

  const handleUploadNotifSound = async (file: File) => {
    if (!apiClient) return;
    soundPreviewManager.stop();
    setUploadingNotifSound(true);
    try {
      const res = await apiClient.uploadNotificationSound(file);
      setDraft((prev) => ({
        ...prev,
        advanced: {
          ...prev.advanced,
          custom_notification_sound: res.file_name,
          custom_notification_sound_name: res.display_name,
        },
      }));
      showToast(`Звук «${res.display_name}» загружен`, 'success');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Не удалось загрузить звук', 'danger');
    } finally {
      setUploadingNotifSound(false);
    }
  };

  const handleResetNotifSound = async () => {
    if (!apiClient) return;
    soundPreviewManager.stop();
    try {
      await apiClient.deleteNotificationSound();
      setDraft((prev) => ({
        ...prev,
        advanced: {
          ...prev.advanced,
          custom_notification_sound: null,
          custom_notification_sound_name: null,
        },
      }));
      showToast('Возвращён стандартный звук уведомлений', 'info');
    } catch {
      showToast('Не удалось сбросить звук', 'danger');
    }
  };

  const stopAllSettingsPreviews = useCallback(() => {
    soundPreviewManager.stop();
  }, []);

  useEffect(() => {
    stopAllSettingsPreviews();
  }, [normalizedSection, stopAllSettingsPreviews]);

  useEffect(() => {
    const onVisChange = () => {
      if (document.hidden) {
        soundPreviewManager.stop();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        soundPreviewManager.stop();
        if (!blockedOpen && !webSessionsOpen && securityDrawer === null && !showcaseOpen) {
          onClose();
        }
      }
    };
    document.addEventListener('visibilitychange', onVisChange);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('visibilitychange', onVisChange);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [blockedOpen, webSessionsOpen, securityDrawer, showcaseOpen, onClose]);

  const previewCallRingtone = async () => {
    const volPct = Math.min(100, Math.max(0, Number(draft.advanced.call_ringtone_volume ?? 80)));
    const customFile = draft.advanced.custom_call_ringtone;
    await soundPreviewManager.play('ringtone', {
      tauriFileName: customFile || null,
      audioUrl: customFile && apiClient ? apiClient.getCallRingtoneUrl(customFile) : null,
      volumePct: volPct,
      maxDurationMs: 6000,
      playWebAudio: (ctx, volume) => {
        const now = ctx.currentTime;
        const peak = Math.max(0.02, 0.16 * volume);
        const oscs: OscillatorNode[] = [];
        [
          { offset: 0, f1: 587.33, f2: 880, dur: 0.28 },
          { offset: 0.34, f1: 659.25, f2: 987.77, dur: 0.34 },
        ].forEach((b) => {
          const osc1 = ctx.createOscillator();
          const osc2 = ctx.createOscillator();
          const gain = ctx.createGain();
          osc1.type = 'sine';
          osc2.type = 'triangle';
          osc1.frequency.setValueAtTime(b.f1, now + b.offset);
          osc2.frequency.setValueAtTime(b.f2, now + b.offset);
          gain.gain.setValueAtTime(0.0001, now + b.offset);
          gain.gain.exponentialRampToValueAtTime(peak, now + b.offset + 0.03);
          gain.gain.exponentialRampToValueAtTime(0.0001, now + b.offset + b.dur);
          osc1.connect(gain);
          osc2.connect(gain);
          gain.connect(ctx.destination);
          osc1.start(now + b.offset);
          osc2.start(now + b.offset);
          osc1.stop(now + b.offset + b.dur + 0.04);
          osc2.stop(now + b.offset + b.dur + 0.04);
          oscs.push(osc1, osc2);
        });
        return {
          durationMs: 850,
          stop: () => {
            for (const o of oscs) {
              try {
                o.stop();
                o.disconnect();
              } catch {
                // ignore
              }
            }
          },
        };
      },
    });
  };

  const handleUploadCallRingtone = async (file: File) => {
    if (!apiClient) return;
    stopAllSettingsPreviews();
    setUploadingRingtone(true);
    try {
      const res = await apiClient.uploadCallRingtone(file);
      setDraft((prev) => ({
        ...prev,
        advanced: {
          ...prev.advanced,
          custom_call_ringtone: res.file_name,
          custom_call_ringtone_name: res.display_name,
        },
      }));
      showToast(`Рингтон «${res.display_name}» загружен`, 'success');
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Не удалось загрузить мелодию', 'danger');
    } finally {
      setUploadingRingtone(false);
    }
  };

  const handleResetCallRingtone = async () => {
    if (!apiClient) return;
    stopAllSettingsPreviews();
    try {
      await apiClient.deleteCallRingtone();
      setDraft((prev) => ({
        ...prev,
        advanced: {
          ...prev.advanced,
          custom_call_ringtone: null,
          custom_call_ringtone_name: null,
        },
      }));
      showToast('Возвращён стандартный рингтон Mirage', 'info');
    } catch {
      showToast('Не удалось сбросить рингтон', 'danger');
    }
  };

  const testDesktopNotification = async () => {
    void previewNotifSound();
    if (
      typeof window !== 'undefined' &&
      ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
    ) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('show_desktop_notification', {
          item: {
            id: `test_${Date.now()}`,
            chat_id: profile?.saved_messages_chat_id || 0,
            title: 'Mirage → Тест уведомления',
            body: 'Так будут выглядеть новые сообщения ✨',
            avatar_url: null,
            initials: 'M',
            avatar_seed: 7,
            corner: draft.advanced.notification_corner || 'bottom-right',
            created_at_ms: Date.now(),
          },
        });
        return;
      } catch {
        // fallback toast
      }
    }
    showToast('Тестовое уведомление Mirage', 'info');
  };

  const runMicLoopbackTest = async () => {
    if (!apiClient || micTesting) return;
    setMicTesting(true);
    setMicStats('Запись 3 сек... говорите на фоне шума');
    try {
      const rec = await startMicRecording({
        deviceId: draft.advanced.preferred_mic_id,
        disableBrowserNs: true,
      });
      if (!mountedRef.current) {
        rec.cancel();
        return;
      }
      micTestRecRef.current = rec;
      micTestTimerRef.current = window.setTimeout(async () => {
        micTestTimerRef.current = null;
        const activeRec = micTestRecRef.current;
        micTestRecRef.current = null;
        if (!activeRec || !mountedRef.current) return;
        let rawBlobUrlToClean: string | null = null;
        try {
          const stopped = await activeRec.stop();
          rawBlobUrlToClean = stopped.blobUrl;
          const res = await apiClient.denoiseAudio({
            wav_base64: stopped.wavBase64,
            level: draft.audio.rnnoise_level,
          });
          if (!mountedRef.current) {
            if (rawBlobUrlToClean) URL.revokeObjectURL(rawBlobUrlToClean);
            return;
          }
          rawBlobUrlToClean = null;
          setMicTestResult((prev) => {
            if (prev?.rawUrl) URL.revokeObjectURL(prev.rawUrl);
            return {
              rawUrl: stopped.blobUrl,
              denoisedUrl: `data:audio/wav;base64,${res.wav_base64}`,
              frames: res.frames_processed,
              vadPct: Math.round(res.avg_vad_prob * 100),
              inputDb: toDb(res.input_rms),
              outputDb: toDb(res.output_rms),
            };
          });
          setMicStats(
            `RNNoise (${draft.audio.rnnoise_level}): ${res.frames_processed} фреймов · речь ${Math.round(res.avg_vad_prob * 100)}%`
          );
          playAudioUrlOnSpeaker(`data:audio/wav;base64,${res.wav_base64}`, 'mic-rnnoise');
        } catch {
          if (rawBlobUrlToClean) {
            URL.revokeObjectURL(rawBlobUrlToClean);
          }
          if (mountedRef.current) {
            setMicStats('Ошибка обработки RNNoise');
          }
        } finally {
          if (mountedRef.current) {
            setMicTesting(false);
          }
        }
      }, 3000);
    } catch {
      setMicTesting(false);
      setMicStats('Нет доступа к выбранному микрофону');
    }
  };

  const meta = SECTION_META[normalizedSection];
  const localizedSectionTitle: Record<SettingsSectionId, string> = {
    profile: t('my_profile'),
    appearance: t('stg_appearance'),
    folders: t('stg_folders'),
    privacy: t('stg_privacy'),
    audio: t('stg_audio'),
    language: t('stg_language'),
    advanced: t('stg_advanced'),
    about: t('stg_about'),
  };
  const micList = mediaDevices.filter((d) => d.kind === 'audioinput');
  const speakerList = mediaDevices.filter((d) => d.kind === 'audiooutput');

  return (
    <div className="stg-root">
      {/* Cohesive Section Header */}
      <header className="stg-header">
        <div className="stg-header-left">
          <span
            className="stg-header-badge"
            style={{
              background: `color-mix(in oklab, ${meta.tint} 18%, transparent)`,
              color: meta.tint,
            }}
            aria-hidden="true"
          >
            {meta.icon}
          </span>
          <div className="stg-header-titles">
            <h2 className="stg-title">{localizedSectionTitle[normalizedSection] || meta.title}</h2>
            <p className="stg-subtitle">{meta.subtitle}</p>
          </div>
        </div>

        <div className="stg-header-actions">
          <span
            className={`stg-save-pill is-${saveState}`}
            role="status"
            aria-live="polite"
          >
            {saveState === 'saving'
              ? t('stg_saving')
              : saveState === 'dirty'
                ? t('save')
                : t('stg_saved')}
          </span>
          {saveState === 'dirty' && (
            <button type="button" className="ios-btn-primary stg-compact-btn" onClick={handleSaveAll}>
              <IconCheck size={14} />
              <span>{t('save')}</span>
            </button>
          )}
          <button
            type="button"
            className="ios-btn-ghost stg-compact-btn"
            onClick={() => {
              soundPreviewManager.stop();
              onClose();
            }}
          >
            {t('stg_back_to_chats')}
          </button>
        </div>
      </header>

      {/* SECTION: PROFILE */}
      {normalizedSection === 'profile' && (
        <div className="stg-stack">
          <section className="stg-card stg-profile-hero" aria-label="Карточка профиля">
            <Avatar
              src={
                profile?.user_id && apiClient
                  ? apiClient.getChatAvatarUrl(profile.user_id, profile.photo_id_str, 'big')
                  : apiClient?.getProfileAvatarUrl()
              }
              placeholderThumb={profile?.avatar_stripped_thumb}
              idSeed={profile?.user_id || 1}
              title={profile?.full_name || 'Mirage'}
              size={68}
            />
            <div className="stg-profile-meta">
              <div className="stg-profile-name">{profile?.full_name || 'Профиль Telegram'}</div>
              <div className="stg-profile-sub">
                {profile?.username ? `@${profile.username}` : 'Без username'} · ID{' '}
                {profile?.user_id || '—'} · DC{profile?.dc_id || 2}
              </div>
              {profile?.phone_masked && (
                <div className="stg-profile-detail">Телефон: {profile.phone_masked}</div>
              )}
              <div className="stg-profile-detail">
                Регистрация аккаунта: {profile?.estimated_created || '—'}
              </div>
            </div>
            {qrUrl && <img src={qrUrl} alt="QR-код профиля" className="stg-profile-qr" decoding="async" />}
          </section>

          <section className="stg-card" aria-label="Быстрые действия профиля">
            {onOpenSavedMessages && (
              <button type="button" className="stg-row stg-row-btn" onClick={onOpenSavedMessages}>
                <span className="stg-row-title">Открыть «Избранное»</span>
                <span className="stg-row-link">Перейти</span>
              </button>
            )}
            <button type="button" className="stg-row stg-row-btn" onClick={() => setShowcaseOpen(true)}>
              <span className="stg-row-left">
                <IconGift size={16} />
                <span className="stg-row-title">
                  Подарки Telegram Stars и аудиозаписи ({showcase?.gifts.length || 0})
                </span>
              </span>
              <span className="stg-row-link">Открыть</span>
            </button>
          </section>

          <section className="stg-card" aria-label="Выход из аккаунта">
            <div className="stg-row">
              <div>
                <div className="stg-row-title">Выйти из аккаунта Telegram</div>
                <div className="stg-row-sub">
                  Завершит текущую MTProto-сессию и откроет экран входа
                </div>
              </div>
              <button
                type="button"
                className="ios-btn-danger stg-compact-btn"
                onClick={() => setLogoutOpen((v) => !v)}
              >
                Выйти
              </button>
            </div>
            {logoutOpen && (
              <div className="stg-subdrawer stg-stack-sm">
                <label className="stg-row" style={{ cursor: 'pointer' }}>
                  <span className="stg-row-title">Архивировать Сейф удалёнок перед выходом</span>
                  <input
                    type="checkbox"
                    checked={logoutArchiveVault}
                    onChange={(e) => setLogoutArchiveVault(e.target.checked)}
                  />
                </label>
                <label className="stg-row" style={{ cursor: 'pointer' }}>
                  <span className="stg-row-title">Очистить локальный медиа-кэш</span>
                  <input
                    type="checkbox"
                    checked={logoutClearCache}
                    onChange={(e) => setLogoutClearCache(e.target.checked)}
                  />
                </label>
                <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
                  <button
                    type="button"
                    className="ios-btn-ghost stg-compact-btn"
                    onClick={() => setLogoutOpen(false)}
                  >
                    Отмена
                  </button>
                  <button
                    type="button"
                    className="ios-btn-danger stg-compact-btn"
                    disabled={loggingOut}
                    onClick={() => void handleLogoutAccount()}
                  >
                    {loggingOut ? 'Выход...' : 'Подтвердить выход'}
                  </button>
                </div>
              </div>
            )}
          </section>
        </div>
      )}

      {/* SECTION: APPEARANCE */}
      {normalizedSection === 'appearance' && (
        <div className="stg-stack">
          <section className="stg-card" aria-labelledby={`${baseId}-themes`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-themes`} className="stg-card-title">
                  Темы оформления ({BUILTIN_THEMES.length + importedThemes.length})
                </h3>
                <p className="stg-card-desc">
                  Поддерживаются официальные темы Telegram Desktop (.tdesktop-theme, .attheme) и JSON
                </p>
              </div>
              <label className="ios-btn-primary stg-compact-btn" style={{ cursor: 'pointer' }}>
                <IconPlus size={14} />
                <span>Импорт темы</span>
                <input
                  type="file"
                  accept=".tdesktop-theme,.tdesktop-palette,.attheme,.json,.txt"
                  style={{ display: 'none' }}
                  onChange={async (e) => {
                    const file = e.target.files?.[0];
                    e.target.value = '';
                    if (!file) return;
                    try {
                      const { theme, bundledWallpaperBlob } = await parseTelegramThemeFile(file);
                      const nextList = [theme, ...importedThemes.filter((t) => t.id !== theme.id)];
                      setImportedThemes(nextList);
                      saveImportedThemes(nextList);
                      updateTheme({ theme_mode: theme.id });
                      if (bundledWallpaperBlob && apiClient) {
                        try {
                          const uploaded = await apiClient.uploadWallpaper(bundledWallpaperBlob);
                          setWallpaperGallery((prev) => [uploaded, ...prev]);
                          onWallpaperChange?.('custom', uploaded.url);
                        } catch {
                          // keep theme colors even if bundled wallpaper upload failed
                        }
                      }
                      showToast(`Тема «${theme.name}» применена`, 'success');
                    } catch {
                      showToast('Не удалось прочитать файл темы', 'danger');
                    }
                  }}
                />
              </label>
            </div>
            <div className="stg-card-body">
              <div className="stg-grid-cards">
                {[...BUILTIN_THEMES, ...importedThemes].map((themeItem) => {
                  const isActive = (draft.theme.theme_mode || 'oled') === themeItem.id;
                  return (
                    <div key={themeItem.id} className="stg-theme-tile-wrap">
                      <button
                        type="button"
                        className={`stg-theme-tile ${isActive ? 'active' : ''}`}
                        onClick={() => updateTheme({ theme_mode: themeItem.id })}
                        style={{
                          background: themeItem.previewBg,
                          color: themeItem.colorScheme === 'light' ? '#111111' : '#f2f2f4',
                        }}
                      >
                        <div className="stg-theme-bubbles">
                          <span
                            className="stg-theme-pill"
                            style={{ background: themeItem.previewInBubble }}
                          />
                          <span
                            className="stg-theme-pill out"
                            style={{ background: themeItem.previewOutBubble }}
                          />
                        </div>
                        <span className="stg-theme-name">{themeItem.name}</span>
                      </button>
                      {themeItem.source === 'imported' && (
                        <button
                          type="button"
                          className="stg-tile-remove"
                          title="Удалить тему"
                          aria-label={`Удалить тему ${themeItem.name}`}
                          onClick={(ev) => {
                            ev.stopPropagation();
                            const filtered = importedThemes.filter((t) => t.id !== themeItem.id);
                            setImportedThemes(filtered);
                            saveImportedThemes(filtered);
                            if (isActive) updateTheme({ theme_mode: 'oled' });
                            showToast(`Тема «${themeItem.name}» удалена`, 'info');
                          }}
                        >
                          ×
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-accent`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-accent`} className="stg-card-title">Акцентный цвет и обои</h3>
                <p className="stg-card-desc">Оформление выделений, переключателей и фона диалогов</p>
              </div>
              <label className="ios-btn-ghost stg-compact-btn" style={{ cursor: uploadingWallpaper ? 'wait' : 'pointer' }}>
                <IconPlus size={14} />
                <span>{uploadingWallpaper ? 'Загрузка...' : 'Обои с ПК'}</span>
                <input
                  type="file"
                  accept="image/jpeg,image/png,image/webp,image/gif"
                  style={{ display: 'none' }}
                  onChange={async (e) => {
                    const file = e.target.files?.[0];
                    e.target.value = '';
                    if (!file) return;
                    if (apiClient) {
                      setUploadingWallpaper(true);
                      try {
                        const saved = await apiClient.uploadWallpaper(file);
                        setWallpaperGallery((prev) => [saved, ...prev.filter((w) => w.id !== saved.id)]);
                        onWallpaperChange?.('custom', saved.url);
                        showToast(`Обои «${file.name}» применены`, 'success');
                      } catch {
                        showToast('Не удалось сохранить обои (JPG, PNG, WebP, GIF)', 'danger');
                      } finally {
                        setUploadingWallpaper(false);
                      }
                    } else {
                      const reader = new FileReader();
                      reader.onload = () => {
                        if (typeof reader.result === 'string') {
                          onWallpaperChange?.('custom', reader.result);
                        }
                      };
                      reader.readAsDataURL(file);
                    }
                  }}
                />
              </label>
            </div>
            <div className="stg-card-body stg-stack-sm">
              <div className="stg-accent-grid">
                {ACCENTS.map((a) => {
                  const selected = currentAccent === a.id;
                  return (
                    <button
                      key={a.id}
                      type="button"
                      className={`stg-accent-btn ${selected ? 'active' : ''}`}
                      style={{ background: a.color }}
                      onClick={() => {
                        onAccentChange?.(a.id);
                        updateTheme({ accent_color: a.color });
                      }}
                    >
                      <span>{a.label}</span>
                      {selected && <IconCheck size={13} />}
                    </button>
                  );
                })}
              </div>

              <div className="stg-wallpaper-grid">
                {WALLPAPERS.map((wp) => (
                  <button
                    key={wp.id}
                    type="button"
                    className={`stg-wp-tile ${wallpaperPreset === wp.id ? 'active' : ''}`}
                    style={{ background: wp.preview }}
                    onClick={() => onWallpaperChange?.(wp.id)}
                  >
                    <span>{wp.label}</span>
                  </button>
                ))}
              </div>

              {wallpaperGallery.length > 0 && (
                <div className="stg-stack-xs">
                  <div className="stg-mini-label">Сохранённые с ПК ({wallpaperGallery.length})</div>
                  <div className="stg-wallpaper-grid">
                    {wallpaperGallery.map((wp) => {
                      const resolvedUrl = apiClient ? apiClient.resolveStreamUrl(wp.url) : wp.url;
                      const isSelected =
                        wallpaperPreset === 'custom' &&
                        (customWallpaperUrl === wp.url || customWallpaperUrl === resolvedUrl);
                      return (
                        <div key={wp.id} className="stg-theme-tile-wrap">
                          <button
                            type="button"
                            className={`stg-wp-tile img ${isSelected ? 'active' : ''}`}
                            onClick={() => {
                              onWallpaperChange?.('custom', wp.url);
                              showToast('Обои применены', 'success');
                            }}
                          >
                            <img src={resolvedUrl} alt={wp.name} decoding="async" />
                          </button>
                          <button
                            type="button"
                            className="stg-tile-remove"
                            title="Удалить обои"
                            aria-label={`Удалить обои ${wp.name}`}
                            onClick={async (ev) => {
                              ev.stopPropagation();
                              if (!apiClient) return;
                              try {
                                await apiClient.deleteWallpaper(wp.name);
                                setWallpaperGallery((prev) => prev.filter((item) => item.id !== wp.id));
                                if (isSelected) onWallpaperChange?.('obsidian', null);
                                showToast('Обои удалены', 'info');
                              } catch {
                                showToast('Не удалось удалить обои', 'danger');
                              }
                            }}
                          >
                            ×
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              {wallpaperPreset === 'custom' && customWallpaperUrl && (
                <div className="stg-inline-note-row">
                  <span>Используются пользовательские обои с ПК</span>
                  <button
                    type="button"
                    className="ios-btn-ghost stg-xs-btn"
                    onClick={() => onWallpaperChange?.('obsidian', null)}
                  >
                    Сбросить
                  </button>
                </div>
              )}
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-glass`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-glass`} className="stg-card-title">Геометрия и типографика</h3>
                <p className="stg-card-desc">Пропорции Liquid Glass, скругление пузырей и шрифт</p>
              </div>
            </div>

            <div className="stg-row stg-row-col">
              <div className="stg-slider-head">
                <span className="stg-row-title">Размытие обоев и стекла</span>
                <span className="stg-val-pill">{draft.theme.blur_radius} px</span>
              </div>
              <GlassSlider
                min={0}
                max={32}
                step={2}
                value={draft.theme.blur_radius}
                onChange={(v) => updateTheme({ blur_radius: v, wallpaper_blur: v }, 'debounced')}
              />
            </div>

            <div className="stg-row stg-row-col">
              <div className="stg-slider-head">
                <span className="stg-row-title">Плотность панелей</span>
                <span className="stg-val-pill">{Math.round(draft.theme.opacity * 100)}%</span>
              </div>
              <GlassSlider
                min={0.55}
                max={1.0}
                step={0.05}
                value={draft.theme.opacity}
                onChange={(v) => updateTheme({ opacity: v }, 'debounced')}
              />
            </div>

            <div className="stg-row stg-row-col">
              <div className="stg-slider-head">
                <span className="stg-row-title">Затемнение обоев чата</span>
                <span className="stg-val-pill">
                  {Math.round((draft.theme.wallpaper_dim ?? 0.35) * 100)}%
                </span>
              </div>
              <GlassSlider
                min={0}
                max={0.85}
                step={0.05}
                value={draft.theme.wallpaper_dim ?? 0.35}
                onChange={(v) => updateTheme({ wallpaper_dim: v }, 'debounced')}
              />
            </div>

            <div className="stg-row stg-row-col">
              <div className="stg-slider-head">
                <span className="stg-row-title">Скругление пузырей сообщений</span>
                <span className="stg-val-pill">{draft.theme.bubble_radius} px</span>
              </div>
              <GlassSlider
                min={6}
                max={24}
                step={1}
                value={draft.theme.bubble_radius}
                onChange={(v) => updateTheme({ bubble_radius: v }, 'debounced')}
              />
            </div>

            <div className="stg-row stg-row-col">
              <div className="stg-slider-head">
                <span className="stg-row-title">Форма аватарок</span>
                <span className="stg-val-pill">{draft.theme.avatar_radius}%</span>
              </div>
              <GlassSlider
                min={14}
                max={50}
                step={2}
                value={draft.theme.avatar_radius}
                onChange={(v) => updateTheme({ avatar_radius: v }, 'debounced')}
              />
            </div>

            <div className="stg-row stg-row-col">
              <div className="stg-slider-head">
                <span className="stg-row-title">Масштаб интерфейса</span>
                <span className="stg-val-pill">{pendingScalePct}%</span>
              </div>
              <GlassSlider
                min={85}
                max={125}
                step={5}
                value={pendingScalePct}
                onChange={(v) => setPendingScalePct(v)}
                onCommit={(v) => updateTheme({ ui_scale_percent: v })}
              />
              <div className="stg-scale-chips">
                {[90, 100, 110, 120].map((pct) => (
                  <button
                    key={pct}
                    type="button"
                    className={`stg-filter-chip ${pendingScalePct === pct ? 'is-active' : ''}`}
                    onClick={() => {
                      setPendingScalePct(pct);
                      updateTheme({ ui_scale_percent: pct });
                    }}
                  >
                    {pct}%
                  </button>
                ))}
              </div>
            </div>

            <div className="stg-row">
              <label htmlFor={`${baseId}-font`} className="stg-row-title">Шрифт интерфейса</label>
              <select
                id={`${baseId}-font`}
                value={draft.theme.font_family}
                onChange={(e) => updateTheme({ font_family: e.target.value })}
                className="ios-input stg-select"
              >
                {FONT_OPTIONS.map((f) => (
                  <option key={f} value={f} style={{ background: '#1c1c1e', color: '#ededed' }}>
                    {f}
                  </option>
                ))}
              </select>
            </div>
          </section>

          <section className="stg-card" aria-label="Элементы интерфейса">
            {[
              {
                key: 'show_folder_tags' as const,
                title: 'Теги папок в списке чатов (AyuGram)',
                checked: draft.theme.show_folder_tags ?? true,
              },
              {
                key: 'hide_bubble_tails' as const,
                title: 'Скрыть хвостики пузырей',
                checked: draft.theme.hide_bubble_tails,
              },
              {
                key: 'hide_folder_badges' as const,
                title: 'Скрывать счётчики непрочитанного на папках',
                checked: draft.theme.hide_folder_badges,
              },
              {
                key: 'hide_all_chats_folder' as const,
                title: 'Скрывать вкладку «Все чаты»',
                checked: draft.theme.hide_all_chats_folder,
              },
              {
                key: 'show_seconds_in_time' as const,
                title: 'Показывать секунды во времени сообщений (ЧЧ:ММ:СС)',
                checked: draft.theme.show_seconds_in_time,
              },
              {
                key: 'local_telegram_premium' as const,
                title: 'Локальный Telegram Premium (эмодзи-теги)',
                checked: draft.theme.local_telegram_premium,
              },
            ].map((item) => (
              <div key={item.key} className="stg-row">
                <span className="stg-row-title">{item.title}</span>
                <GlassSwitch
                  checked={item.checked}
                  ariaLabel={item.title}
                  onChange={(v) => updateTheme({ [item.key]: v })}
                />
              </div>
            ))}
          </section>

          <section className="stg-card" aria-label="Пользовательские иконки">
            <div className="stg-card-body">
              <label htmlFor={`${baseId}-icons-dir`} className="stg-field-label">
                Папка с пользовательскими иконками (опционально)
              </label>
              <div className="stg-input-row">
                <input
                  id={`${baseId}-icons-dir`}
                  type="text"
                  className="ios-input"
                  placeholder="Например: D:\Mirage\my_icons"
                  value={iconsDir}
                  onChange={(e) => setIconsDir(e.target.value)}
                />
                <button
                  type="button"
                  className="ios-btn-ghost"
                  onClick={async () => {
                    try {
                      const count = await onApplyCustomIcons(iconsDir);
                      updateTheme({ custom_icons_dir: iconsDir || null });
                      showToast(`Загружено иконок: ${count}`, 'success');
                    } catch {
                      showToast('Не удалось загрузить иконки', 'danger');
                    }
                  }}
                >
                  Применить
                </button>
              </div>
            </div>
          </section>
        </div>
      )}

      {/* SECTION: FOLDERS */}
      {normalizedSection === 'folders' && (
        <div className="stg-stack">
          <section className="stg-card" aria-labelledby={`${baseId}-folder-editor`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-folder-editor`} className="stg-card-title">
                  {editingFolderId !== null ? 'Редактирование папки' : 'Новая папка чатов'}
                </h3>
                <p className="stg-card-desc">
                  Папки синхронизируются с боковой панелью и тегами чатов
                </p>
              </div>
              {editingFolderId !== null && (
                <button type="button" className="ios-btn-ghost stg-compact-btn" onClick={resetFolderForm}>
                  Отмена
                </button>
              )}
            </div>
            <div className="stg-card-body stg-stack-sm">
              <div>
                <label htmlFor={`${baseId}-folder-name`} className="stg-field-label">
                  Название папки
                </label>
                <div className="stg-input-row">
                  <input
                    id={`${baseId}-folder-name`}
                    type="text"
                    className="ios-input"
                    placeholder="Например: Работа, Друзья, Новости"
                    value={newFolderTitle}
                    onChange={(e) => setNewFolderTitle(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && newFolderTitle.trim()) {
                        void handleSaveFolder();
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="ios-btn-primary"
                    disabled={!newFolderTitle.trim()}
                    onClick={handleSaveFolder}
                  >
                    {editingFolderId !== null ? <IconCheck size={15} /> : <IconPlus size={15} />}
                    <span>{editingFolderId !== null ? 'Сохранить' : 'Создать'}</span>
                  </button>
                </div>
              </div>

              <div className="stg-chips-wrap">
                {[
                  { label: 'Личные', checked: includePriv, onChange: setIncludePriv },
                  { label: 'Группы', checked: includeGrp, onChange: setIncludeGrp },
                  { label: 'Каналы', checked: includeChan, onChange: setIncludeChan },
                  { label: 'Боты', checked: includeBots, onChange: setIncludeBots },
                  { label: 'Скрыть архив', checked: excludeArchived, onChange: setExcludeArchived },
                  { label: 'Скрыть без звука', checked: excludeMuted, onChange: setExcludeMuted },
                ].map((opt) => (
                  <button
                    key={opt.label}
                    type="button"
                    aria-pressed={opt.checked}
                    className={`stg-filter-chip ${opt.checked ? 'active' : ''}`}
                    onClick={() => opt.onChange(!opt.checked)}
                  >
                    {opt.checked && <IconCheck size={12} />}
                    <span>{opt.label}</span>
                  </button>
                ))}
              </div>
            </div>
          </section>

          <section className="stg-card" aria-label="Существующие папки">
            <div className="stg-card-head">
              <h3 className="stg-card-title">Ваши папки ({folders.length})</h3>
            </div>
            {folders.length === 0 ? (
              <div className="stg-empty">Папки не настроены</div>
            ) : (
              folders.map((f) => {
                const tags = [
                  f.include_private && 'Личные',
                  f.include_groups && 'Группы',
                  f.include_channels && 'Каналы',
                  f.include_bots && 'Боты',
                ].filter(Boolean) as string[];
                const isEditing = editingFolderId === f.id;
                return (
                  <div key={f.id} className={`stg-row ${isEditing ? 'is-editing' : ''}`}>
                    <div className="stg-row-left stg-min0">
                      <span className="stg-folder-badge" aria-hidden="true">
                        <IconFolder size={16} />
                      </span>
                      <div className="stg-min0">
                        <div className="stg-row-title stg-ellipsis">{f.title}</div>
                        <div className="stg-row-sub">
                          {tags.length > 0
                            ? tags.join(' · ')
                            : `${f.included_chat_ids.length} выбранных чатов`}
                          {f.exclude_archived ? ' · без архива' : ''}
                          {f.exclude_muted ? ' · без тихих' : ''}
                        </div>
                      </div>
                    </div>
                    <div className="stg-row-actions">
                      <button
                        type="button"
                        className="stg-icon-btn"
                        title="Редактировать папку"
                        aria-label={`Редактировать папку ${f.title}`}
                        onClick={() => beginEditFolder(f)}
                      >
                        <IconEdit size={14} />
                      </button>
                      <button
                        type="button"
                        className="stg-icon-btn danger"
                        title="Удалить папку"
                        aria-label={`Удалить папку ${f.title}`}
                        onClick={() => handleDeleteFolder(f.id)}
                      >
                        <IconTrash size={14} />
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </section>
        </div>
      )}

      {/* SECTION: PRIVACY & GHOST */}
      {normalizedSection === 'privacy' && (
        <div className="stg-stack">
          <section className="stg-card" aria-labelledby={`${baseId}-security`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-security`} className="stg-card-title">{t('sec_title')}</h3>
                <p className="stg-card-desc">{t('sec_desc')}</p>
              </div>
              <button
                type="button"
                className="ios-btn-ghost stg-compact-btn"
                onClick={() => loadPrivacyOverview()}
              >
                <IconRefresh size={13} />
                <span>{privacyLoading ? t('stg_loading') : t('stg_refresh')}</span>
              </button>
            </div>

            <div
              className="stg-row is-clickable"
              role="button"
              tabIndex={0}
              onClick={() => setSecurityDrawer((cur) => (cur === '2fa' ? null : '2fa'))}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  setSecurityDrawer((cur) => (cur === '2fa' ? null : '2fa'));
                }
              }}
            >
              <div className="stg-row-left">
                <span className="ios-cell-icon" style={{ background: 'rgba(110,108,232,0.18)', color: '#8b89ff' }}>
                  <IconShield size={15} />
                </span>
                <div>
                  <div className="stg-row-title">{t('sec_2fa')}</div>
                  {privacyOverview?.security.password_hint && (
                    <div className="stg-row-sub">{privacyOverview.security.password_hint}</div>
                  )}
                </div>
              </div>
              <span className="stg-privacy-val">
                {privacyOverview ? (privacyOverview.security.has_password ? t('sec_on') : t('sec_off')) : '…'}
              </span>
            </div>
            {securityDrawer === '2fa' && (
              <div className="stg-subdrawer stg-stack-sm">
                <div className="stg-row-title">
                  {privacyOverview?.security.has_password
                    ? 'Изменить или отключить облачный пароль 2FA'
                    : 'Установить облачный пароль 2FA'}
                </div>
                {privacyOverview?.security.has_password && (
                  <div className="td-auth-pass-wrap">
                    <input
                      type={twoFaShowCur ? 'text' : 'password'}
                      className="ios-input"
                      placeholder="Текущий пароль 2FA"
                      value={twoFaCurrent}
                      onChange={(e) => setTwoFaCurrent(e.target.value)}
                    />
                    <button
                      type="button"
                      className="td-auth-pass-toggle"
                      onClick={() => setTwoFaShowCur((v) => !v)}
                      aria-label="Показать текущий пароль"
                    >
                      {twoFaShowCur ? <IconEyeOff size={14} /> : <IconEye size={14} />}
                    </button>
                  </div>
                )}
                <div className="td-auth-pass-wrap">
                  <input
                    type={twoFaShowNew ? 'text' : 'password'}
                    className="ios-input"
                    placeholder="Новый пароль 2FA"
                    value={twoFaNew}
                    onChange={(e) => setTwoFaNew(e.target.value)}
                  />
                  <button
                    type="button"
                    className="td-auth-pass-toggle"
                    onClick={() => setTwoFaShowNew((v) => !v)}
                    aria-label="Показать новый пароль"
                  >
                    {twoFaShowNew ? <IconEyeOff size={14} /> : <IconEye size={14} />}
                  </button>
                </div>
                <input
                  type="text"
                  className="ios-input"
                  placeholder="Подсказка для пароля (необязательно)"
                  value={twoFaHint}
                  onChange={(e) => setTwoFaHint(e.target.value)}
                />
                <input
                  type="email"
                  className="ios-input"
                  placeholder="Email для восстановления (необязательно)"
                  value={twoFaEmail}
                  onChange={(e) => setTwoFaEmail(e.target.value)}
                />
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <button
                    type="button"
                    className="ios-btn-primary stg-compact-btn"
                    disabled={twoFaSaving || !twoFaNew}
                    onClick={() => void handleSubmit2Fa(false)}
                  >
                    {twoFaSaving ? 'Сохранение...' : 'Сохранить пароль 2FA'}
                  </button>
                  {privacyOverview?.security.has_password && (
                    <button
                      type="button"
                      className="ios-btn-danger stg-compact-btn"
                      disabled={twoFaSaving || !twoFaCurrent}
                      onClick={() => void handleSubmit2Fa(true)}
                    >
                      Отключить 2FA
                    </button>
                  )}
                </div>
              </div>
            )}

            <div className="stg-row">
              <div className="stg-row-left">
                <span className="ios-cell-icon" style={{ background: 'rgba(51,144,236,0.16)', color: '#5ab2ff' }}>
                  <IconClock size={15} />
                </span>
                <span className="stg-row-title">{t('sec_autodelete')}</span>
              </div>
              <select
                className="ios-input stg-select"
                value={privacyOverview?.security.default_ttl_seconds ?? 0}
                disabled={privacySavingKey === 'default_ttl'}
                onChange={(e) => {
                  if (!apiClient) return;
                  const period = Number(e.target.value);
                  setPrivacySavingKey('default_ttl');
                  void apiClient
                    .setDefaultHistoryTtl(period)
                    .then(() => {
                      setPrivacyOverview((prev) =>
                        prev
                          ? { ...prev, security: { ...prev.security, default_ttl_seconds: period } }
                          : prev
                      );
                      showToast('Таймер автоудаления обновлён', 'success');
                    })
                    .catch(() => showToast('Не удалось обновить автоудаление', 'danger'))
                    .finally(() => setPrivacySavingKey(null));
                }}
              >
                <option value={0}>{t('sec_off')}</option>
                <option value={86400}>{lang === 'en' ? '1 day' : '1 день'}</option>
                <option value={604800}>{lang === 'en' ? '1 week' : '1 неделю'}</option>
                <option value={2592000}>{lang === 'en' ? '1 month' : '1 месяц'}</option>
              </select>
            </div>

            <div className="stg-row">
              <div className="stg-row-left">
                <span className="ios-cell-icon" style={{ background: 'rgba(255,159,10,0.16)', color: '#ff9f0a' }}>
                  <IconClock size={15} />
                </span>
                <span className="stg-row-title">Удалить аккаунт, если не захожу</span>
              </div>
              <select
                className="ios-input stg-select"
                value={privacyOverview?.security.account_ttl_days ?? 180}
                disabled={privacySavingKey === 'account_ttl'}
                onChange={(e) => {
                  if (!apiClient) return;
                  const days = Number(e.target.value);
                  setPrivacySavingKey('account_ttl');
                  void apiClient
                    .setAccountTtl(days)
                    .then(() => {
                      setPrivacyOverview((prev) =>
                        prev
                          ? { ...prev, security: { ...prev.security, account_ttl_days: days } }
                          : prev
                      );
                      showToast('Срок автоудаления аккаунта обновлён', 'success');
                    })
                    .catch(() => showToast('Не удалось обновить TTL аккаунта', 'danger'))
                    .finally(() => setPrivacySavingKey(null));
                }}
              >
                <option value={30}>1 месяц</option>
                <option value={90}>3 месяца</option>
                <option value={180}>6 месяцев</option>
                <option value={365}>12 месяцев</option>
                <option value={548}>18 месяцев</option>
                <option value={730}>24 месяца</option>
              </select>
            </div>

            <div
              className="stg-row is-clickable"
              role="button"
              tabIndex={0}
              onClick={() => {
                passcodeCardRef.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
                window.setTimeout(() => passcodeInputRef.current?.focus(), 220);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  passcodeCardRef.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
                  window.setTimeout(() => passcodeInputRef.current?.focus(), 220);
                }
              }}
            >
              <div className="stg-row-left">
                <span className="ios-cell-icon" style={{ background: 'rgba(56,189,248,0.16)', color: '#38bdf8' }}>
                  <IconLock size={15} />
                </span>
                <span className="stg-row-title">{t('sec_passcode')}</span>
              </div>
              <span className="stg-privacy-val">{passcodeEnabled ? t('sec_on') : t('sec_off')}</span>
            </div>

            <div
              className="stg-row is-clickable"
              role="button"
              tabIndex={0}
              onClick={() => setSecurityDrawer((cur) => (cur === 'email' ? null : 'email'))}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  setSecurityDrawer((cur) => (cur === 'email' ? null : 'email'));
                }
              }}
            >
              <span className="stg-row-title">{t('sec_login_email')}</span>
              <span className="stg-privacy-val">
                {privacyOverview?.security.login_email_pattern || t('sec_not_set')}
              </span>
            </div>
            {securityDrawer === 'email' && (
              <div className="stg-subdrawer stg-stack-sm">
                <div className="stg-row-title">
                  {t('sec_login_email')}: {privacyOverview?.security.login_email_pattern || t('sec_not_set')}
                </div>
                {loginEmailStep === 'input' ? (
                  <div style={{ display: 'flex', gap: 8 }}>
                    <input
                      type="email"
                      className="ios-input"
                      placeholder="Введите новый email"
                      value={loginEmailInput}
                      onChange={(e) => setLoginEmailInput(e.target.value)}
                    />
                    <button
                      type="button"
                      className="ios-btn-primary stg-compact-btn"
                      disabled={loginEmailSaving || !loginEmailInput.includes('@')}
                      onClick={() => void handleSendLoginEmailCode()}
                    >
                      {loginEmailSaving ? 'Отправка...' : 'Отправить код'}
                    </button>
                  </div>
                ) : (
                  <div style={{ display: 'flex', gap: 8 }}>
                    <input
                      type="text"
                      inputMode="numeric"
                      className="ios-input"
                      placeholder="Код из письма"
                      value={loginEmailCode}
                      onChange={(e) => setLoginEmailCode(e.target.value)}
                    />
                    <button
                      type="button"
                      className="ios-btn-primary stg-compact-btn"
                      disabled={loginEmailSaving || !loginEmailCode.trim()}
                      onClick={() => void handleVerifyLoginEmail()}
                    >
                      Подтвердить
                    </button>
                    <button
                      type="button"
                      className="ios-btn-ghost stg-compact-btn"
                      onClick={() => setLoginEmailStep('input')}
                    >
                      Назад
                    </button>
                  </div>
                )}
              </div>
            )}

            <div
              className="stg-row is-clickable"
              role="button"
              tabIndex={0}
              onClick={() => {
                const next = !blockedOpen;
                setBlockedOpen(next);
                if (next && apiClient) {
                  setBlockedLoading(true);
                  apiClient
                    .getBlockedPeers()
                    .then(setBlockedPeers)
                    .catch(() => {})
                    .finally(() => setBlockedLoading(false));
                }
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  const next = !blockedOpen;
                  setBlockedOpen(next);
                  if (next && apiClient) {
                    setBlockedLoading(true);
                    apiClient
                      .getBlockedPeers()
                      .then(setBlockedPeers)
                      .catch(() => {})
                      .finally(() => setBlockedLoading(false));
                  }
                }
              }}
            >
              <span className="stg-row-title">{t('sec_blocked')}</span>
              <span className="ios-btn-ghost stg-compact-btn">
                {privacyOverview?.security.blocked_count ?? 0}
              </span>
            </div>
            {blockedOpen && (
              <div className="stg-subdrawer stg-stack-sm">
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <input
                    type="text"
                    className="ios-input"
                    placeholder="Найти пользователя для блокировки..."
                    value={blockPickerQuery}
                    onChange={(e) => setBlockPickerQuery(e.target.value)}
                  />
                  {blockPickerQuery.trim().length > 0 && (
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                      {chats
                        .filter(
                          (c) =>
                            c.chat_type === 'private' &&
                            c.chat_id > 0 &&
                            c.chat_id !== selfChatId &&
                            !blockedPeers.some((b) => b.user_id === c.chat_id) &&
                            (c.title.toLowerCase().includes(blockPickerQuery.trim().toLowerCase()) ||
                              (c.username || '').toLowerCase().includes(blockPickerQuery.trim().toLowerCase()))
                        )
                        .slice(0, 6)
                        .map((c) => (
                          <button
                            key={c.chat_id}
                            type="button"
                            className="ios-btn-danger stg-compact-btn"
                            disabled={blockBusyId === c.chat_id}
                            onClick={() => {
                              if (!apiClient) return;
                              setBlockBusyId(c.chat_id);
                              void apiClient
                                .blockPeer(c.chat_id, true)
                                .then(() => {
                                  setBlockedPeers((prev) => [
                                    { user_id: c.chat_id, full_name: c.title, username: c.username ?? null },
                                    ...prev,
                                  ]);
                                  setBlockPickerQuery('');
                                  loadPrivacyOverview();
                                  showToast(`Пользователь «${c.title}» заблокирован`, 'info');
                                })
                                .catch(() => showToast('Не удалось заблокировать', 'danger'))
                                .finally(() => setBlockBusyId(null));
                            }}
                          >
                            + Заблокировать {c.title}
                          </button>
                        ))}
                    </div>
                  )}
                </div>
                {blockedLoading ? (
                  <div className="stg-empty">Загрузка чёрного списка...</div>
                ) : blockedPeers.length === 0 ? (
                  <div className="stg-empty">Список пуст</div>
                ) : (
                  blockedPeers.map((u) => (
                    <div key={u.user_id} className="stg-subdrawer-row">
                      <span className="stg-min0 stg-ellipsis">
                        {u.full_name} {u.username ? `(@${u.username})` : ''}
                      </span>
                      <button
                        type="button"
                        className="ios-btn-ghost stg-compact-btn"
                        onClick={() => {
                          if (!apiClient) return;
                          void apiClient
                            .unblockUser(u.user_id)
                            .then(() => {
                              setBlockedPeers((prev) => prev.filter((x) => x.user_id !== u.user_id));
                              loadPrivacyOverview();
                              showToast('Пользователь разблокирован', 'success');
                            })
                            .catch(() => showToast('Не удалось разблокировать', 'danger'));
                        }}
                      >
                        Разблокировать
                      </button>
                    </div>
                  ))
                )}
              </div>
            )}

            <div
              className="stg-row is-clickable"
              role="button"
              tabIndex={0}
              onClick={() => {
                const next = !webSessionsOpen;
                setWebSessionsOpen(next);
                if (next && apiClient) {
                  setWebSessionsLoading(true);
                  apiClient
                    .getWebSessions()
                    .then(setWebSessions)
                    .catch(() => {})
                    .finally(() => setWebSessionsLoading(false));
                }
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  const next = !webSessionsOpen;
                  setWebSessionsOpen(next);
                  if (next && apiClient) {
                    setWebSessionsLoading(true);
                    apiClient
                      .getWebSessions()
                      .then(setWebSessions)
                      .catch(() => {})
                      .finally(() => setWebSessionsLoading(false));
                  }
                }
              }}
            >
              <span className="stg-row-title">{t('sec_web_auth')}</span>
              <span className="ios-btn-ghost stg-compact-btn">
                {privacyOverview?.security.web_auth_count ?? 0}
              </span>
            </div>
            {webSessionsOpen && (
              <div className="stg-subdrawer">
                {webSessions.length > 0 && (
                  <div style={{ display: 'flex', justifyContent: 'flex-end', marginBottom: 6 }}>
                    <button
                      type="button"
                      className="ios-btn-danger stg-compact-btn"
                      onClick={() => {
                        if (!apiClient) return;
                        void apiClient
                          .resetAllWebSessions()
                          .then(() => {
                            setWebSessions([]);
                            loadPrivacyOverview();
                            showToast('Все веб-сессии отключены', 'info');
                          })
                          .catch(() => showToast('Ошибка отключения веб-сессий', 'danger'));
                      }}
                    >
                      Отключить все сайты
                    </button>
                  </div>
                )}
                {webSessionsLoading ? (
                  <div className="stg-empty">Загрузка сайтов...</div>
                ) : webSessions.length === 0 ? (
                  <div className="stg-empty">Нет авторизованных сайтов</div>
                ) : (
                  webSessions.map((w) => (
                    <div key={w.hash_str} className="stg-subdrawer-row">
                      <div className="stg-min0">
                        <div className="stg-row-title stg-ellipsis">{w.domain}</div>
                        <div className="stg-row-sub">
                          {w.browser} · {w.platform} · {w.ip}
                        </div>
                      </div>
                      <button
                        type="button"
                        className="ios-btn-danger stg-compact-btn"
                        onClick={() => {
                          if (!apiClient) return;
                          void apiClient
                            .resetWebSession(w.hash_str)
                            .then(() => {
                              setWebSessions((prev) => prev.filter((x) => x.hash_str !== w.hash_str));
                              loadPrivacyOverview();
                              showToast('Сессия сайта завершена', 'info');
                            })
                            .catch(() => showToast('Ошибка завершения', 'danger'));
                        }}
                      >
                        Отключить
                      </button>
                    </div>
                  ))
                )}
              </div>
            )}

            <div
              className="stg-row is-clickable"
              role="button"
              tabIndex={0}
              onClick={() => {
                sessionsCardRef.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
                apiClient?.listSessions().then(setSessions).catch(() => {});
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  sessionsCardRef.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
                  apiClient?.listSessions().then(setSessions).catch(() => {});
                }
              }}
            >
              <span className="stg-row-title">{t('sec_sessions')}</span>
              <span className="stg-privacy-val">
                {privacyOverview?.security.active_sessions_count ?? sessions.length}
              </span>
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-tg-privacy`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-tg-privacy`} className="stg-card-title">{t('priv_title')}</h3>
                <p className="stg-card-desc">{t('priv_desc')}</p>
              </div>
            </div>
            {(
              [
                { key: 'phone_number', label: 'Номер телефона' },
                { key: 'status_timestamp', label: 'Время захода' },
                { key: 'profile_photo', label: 'Фотографии профиля' },
                { key: 'forwards', label: 'Пересылка сообщений' },
                { key: 'phone_call', label: 'Звонки' },
                { key: 'voice_messages', label: 'Голосовые сообщения', premium: true },
                { key: 'messages', label: 'Сообщения' },
                { key: 'birthday', label: 'День рождения' },
                { key: 'star_gifts', label: 'Подарки' },
                { key: 'about', label: 'О себе' },
                { key: 'saved_music', label: 'Сохранённая музыка' },
                { key: 'chat_invite', label: 'Приглашения' },
              ] as const
            ).map((item) => {
              if (item.key === 'messages') {
                const reqPrem = Boolean(privacyOverview?.security.noncontact_require_premium);
                return (
                  <div key={item.key} className="stg-row">
                    <span className="stg-row-title">{item.label}</span>
                    <select
                      className="ios-input stg-select"
                      value={reqPrem ? 'contacts_premium' : 'everybody'}
                      disabled={privacySavingKey === 'messages'}
                      onChange={(e) => {
                        if (!apiClient) return;
                        const nextPrem = e.target.value === 'contacts_premium';
                        setPrivacySavingKey('messages');
                        void apiClient
                          .setGlobalPrivacyNoncontactPremium(nextPrem)
                          .then(() => {
                            setPrivacyOverview((prev) =>
                              prev
                                ? {
                                    ...prev,
                                    security: {
                                      ...prev.security,
                                      noncontact_require_premium: nextPrem,
                                    },
                                  }
                                : prev
                            );
                            showToast('Правило сообщений обновлено', 'success');
                          })
                          .catch(() => showToast('Требуется Telegram Premium', 'danger'))
                          .finally(() => setPrivacySavingKey(null));
                      }}
                    >
                      <option value="everybody">Все</option>
                      <option value="contacts_premium">Контакты и Premium</option>
                    </select>
                  </div>
                );
              }
              const rule = privacyOverview?.rules[item.key];
              const level = rule?.level || 'everybody';
              const allowPeers = rule?.allow_peers ?? [];
              const disallowPeers = rule?.disallow_peers ?? [];
              const excCount =
                allowPeers.length + disallowPeers.length ||
                (rule?.allow_count ?? 0) + (rule?.disallow_count ?? 0);
              const isExcOpen = editingPrivacyKey === item.key;

              const saveRuleWithExceptions = (
                nextLevel: string,
                nextAllow: typeof allowPeers,
                nextDisallow: typeof disallowPeers
              ) => {
                if (!apiClient) return;
                setPrivacySavingKey(item.key);
                const allowUsers = nextAllow.filter((p) => p.kind === 'user').map((p) => p.id_str);
                const allowChats = nextAllow.filter((p) => p.kind === 'chat').map((p) => p.id_str);
                const disallowUsers = nextDisallow.filter((p) => p.kind === 'user').map((p) => p.id_str);
                const disallowChats = nextDisallow.filter((p) => p.kind === 'chat').map((p) => p.id_str);
                void apiClient
                  .setPrivacyRule(item.key, nextLevel, {
                    allow_user_ids_str: allowUsers,
                    disallow_user_ids_str: disallowUsers,
                    allow_chat_ids_str: allowChats,
                    disallow_chat_ids_str: disallowChats,
                  })
                  .then(() => {
                    setPrivacyOverview((prev) =>
                      prev
                        ? {
                            ...prev,
                            rules: {
                              ...prev.rules,
                              [item.key]: {
                                level: nextLevel,
                                allow_count: nextAllow.length,
                                disallow_count: nextDisallow.length,
                                allow_peers: nextAllow,
                                disallow_peers: nextDisallow,
                              },
                            },
                          }
                        : prev
                    );
                    showToast(`Настройка «${item.label}» сохранена`, 'success');
                  })
                  .catch((err) =>
                    showToast(
                      err instanceof Error ? err.message : 'Не удалось обновить правило',
                      'danger'
                    )
                  )
                  .finally(() => setPrivacySavingKey(null));
              };

              return (
                <React.Fragment key={item.key}>
                  <div className="stg-row">
                    <span className="stg-row-title">
                      {item.label}
                      {'premium' in item && item.premium && (
                        <span className="stg-prem-star" title="Telegram Premium"> ★</span>
                      )}
                    </span>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <button
                        type="button"
                        className="ios-btn-ghost stg-compact-btn"
                        onClick={() => {
                          setPrivacyExcQuery('');
                          setEditingPrivacyKey((cur) => (cur === item.key ? null : item.key));
                        }}
                      >
                        {excCount > 0 ? `Искл. (${excCount})` : 'Исключения'}
                      </button>
                      <select
                        className="ios-input stg-select"
                        value={level}
                        disabled={privacySavingKey === item.key}
                        onChange={(e) =>
                          saveRuleWithExceptions(e.target.value, allowPeers, disallowPeers)
                        }
                      >
                        <option value="everybody">Все</option>
                        <option value="contacts">Мои контакты</option>
                        <option value="nobody">Никто</option>
                      </select>
                    </div>
                  </div>
                  {isExcOpen && (
                    <div className="stg-subdrawer stg-stack-sm">
                      <div style={{ fontSize: 12, fontWeight: 600 }}>
                        Всегда разрешать ({allowPeers.length})
                      </div>
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                        {allowPeers.map((p) => (
                          <button
                            key={`al_${p.kind}_${p.id_str}`}
                            type="button"
                            className="ios-btn-ghost stg-compact-btn"
                            onClick={() =>
                              saveRuleWithExceptions(
                                level,
                                allowPeers.filter((x) => !(x.id_str === p.id_str && x.kind === p.kind)),
                                disallowPeers
                              )
                            }
                          >
                            <span>{p.name}</span>
                            <IconClose size={12} />
                          </button>
                        ))}
                      </div>
                      <div style={{ fontSize: 12, fontWeight: 600 }}>
                        Никогда не разрешать ({disallowPeers.length})
                      </div>
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                        {disallowPeers.map((p) => (
                          <button
                            key={`dis_${p.kind}_${p.id_str}`}
                            type="button"
                            className="ios-btn-danger stg-compact-btn"
                            onClick={() =>
                              saveRuleWithExceptions(
                                level,
                                allowPeers,
                                disallowPeers.filter((x) => !(x.id_str === p.id_str && x.kind === p.kind))
                              )
                            }
                          >
                            <span>{p.name}</span>
                            <IconClose size={12} />
                          </button>
                        ))}
                      </div>
                      <input
                        type="text"
                        className="ios-input"
                        placeholder="Добавить контакт в исключения..."
                        value={privacyExcQuery}
                        onChange={(e) => setPrivacyExcQuery(e.target.value)}
                      />
                      {privacyExcQuery.trim().length > 0 && (
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                          {chats
                            .filter(
                              (c) =>
                                c.chat_type === 'private' &&
                                c.chat_id > 0 &&
                                c.chat_id !== selfChatId &&
                                c.title.toLowerCase().includes(privacyExcQuery.trim().toLowerCase())
                            )
                            .slice(0, 5)
                            .map((c) => {
                              const idStr = String(c.chat_id);
                              return (
                                <div key={c.chat_id} className="stg-subdrawer-row">
                                  <span className="stg-min0 stg-ellipsis">{c.title}</span>
                                  <div style={{ display: 'flex', gap: 4 }}>
                                    <button
                                      type="button"
                                      className="ios-btn-ghost stg-compact-btn"
                                      onClick={() => {
                                        const nextAllow = allowPeers.some((x) => x.id_str === idStr)
                                          ? allowPeers
                                          : [...allowPeers, { id_str: idStr, name: c.title, kind: 'user' }];
                                        const nextDis = disallowPeers.filter((x) => x.id_str !== idStr);
                                        setPrivacyExcQuery('');
                                        saveRuleWithExceptions(level, nextAllow, nextDis);
                                      }}
                                    >
                                      + Разрешить
                                    </button>
                                    <button
                                      type="button"
                                      className="ios-btn-danger stg-compact-btn"
                                      onClick={() => {
                                        const nextDis = disallowPeers.some((x) => x.id_str === idStr)
                                          ? disallowPeers
                                          : [...disallowPeers, { id_str: idStr, name: c.title, kind: 'user' }];
                                        const nextAllow = allowPeers.filter((x) => x.id_str !== idStr);
                                        setPrivacyExcQuery('');
                                        saveRuleWithExceptions(level, nextAllow, nextDis);
                                      }}
                                    >
                                      + Запретить
                                    </button>
                                  </div>
                                </div>
                              );
                            })}
                        </div>
                      )}
                    </div>
                  )}
                </React.Fragment>
              );
            })}
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-ghost`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-ghost`} className="stg-card-title">Режим призрака</h3>
                <p className="stg-card-desc">
                  Чтение сообщений, прослушивание ГС/кружочков и просмотр историй без отправки уведомлений
                </p>
              </div>
              <GlassSwitch
                checked={draft.ghost.ghost_mode_enabled}
                ariaLabel="Включить Режим Призрака"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    ghost: {
                      ...p.ghost,
                      ghost_mode_enabled: v,
                      hide_read_receipts: v,
                      hide_online_status: v,
                      hide_typing: v,
                      hide_story_views: v,
                      dont_listen_voice: v,
                    },
                  }))
                }
              />
            </div>
            {[
              { key: 'hide_read_receipts' as const, label: 'Не отправлять статус прочтения (✓✓)' },
              { key: 'dont_listen_voice' as const, label: 'Не отмечать ГС и кружочки прослушанными' },
              { key: 'hide_online_status' as const, label: 'Скрывать статус «В сети»' },
              { key: 'hide_typing' as const, label: 'Скрывать индикатор набора текста' },
              { key: 'hide_story_views' as const, label: 'Анонимный просмотр историй' },
              { key: 'send_read_after_reply' as const, label: 'Отмечать прочитанным после отправки ответа' },
            ].map((item) => (
              <div key={item.key} className="stg-row">
                <span className="stg-row-title">{item.label}</span>
                <GlassSwitch
                  checked={Boolean(draft.ghost[item.key])}
                  ariaLabel={item.label}
                  onChange={(v) =>
                    applyPatch((p) => {
                      const nextGhost = { ...p.ghost, [item.key]: v };
                      if (item.key !== 'send_read_after_reply') {
                        const anyPrivacyOn =
                          nextGhost.hide_read_receipts ||
                          nextGhost.dont_listen_voice ||
                          nextGhost.hide_online_status ||
                          nextGhost.hide_typing ||
                          nextGhost.hide_story_views;
                        if (!v) {
                          nextGhost.ghost_mode_enabled = false;
                        } else if (!anyPrivacyOn) {
                          nextGhost.ghost_mode_enabled = false;
                        }
                      }
                      return { ...p, ghost: nextGhost };
                    })
                  }
                />
              </div>
            ))}
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-vault-cap`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-vault-cap`} className="stg-card-title">Режим шпиона</h3>
                <p className="stg-card-desc">Локальное сохранение удалённых сообщений, истории правок и медиа с таймером</p>
              </div>
            </div>
            {[
              {
                key: 'save_deleted_messages' as const,
                label: 'Сохранять удалённые сообщения',
              },
              {
                key: 'save_edit_history' as const,
                label: 'Сохранять историю правок',
              },
              {
                key: 'save_bot_chats' as const,
                label: 'Сохранять в чатах с ботами',
              },
              {
                key: 'auto_save_ttl_media' as const,
                label: 'Автосохранение самоуничтожающихся медиа (TTL)',
              },
            ].map((item) => (
              <div key={item.key} className="stg-row">
                <span className="stg-row-title">{item.label}</span>
                <GlassSwitch
                  checked={Boolean(draft.ghost[item.key])}
                  ariaLabel={item.label}
                  onChange={(v) =>
                    applyPatch((p) => ({ ...p, ghost: { ...p.ghost, [item.key]: v } }))
                  }
                />
              </div>
            ))}
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-other-mods`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-other-mods`} className="stg-card-title">Другое</h3>
                <p className="stg-card-desc">Дополнительные локальные возможности клиента и фильтрация</p>
              </div>
            </div>
            <div className="stg-row">
              <span className="stg-row-title">Локальный Telegram Premium</span>
              <GlassSwitch
                checked={draft.theme.local_telegram_premium}
                ariaLabel="Локальный Telegram Premium"
                onChange={(v) => updateTheme({ local_telegram_premium: v })}
              />
            </div>
            <div className="stg-row">
              <span className="stg-row-title">Фильтровать Zalgo-символы в сообщениях</span>
              <GlassSwitch
                checked={draft.privacy.filter_zalgo_text}
                ariaLabel="Фильтровать Zalgo-символы в сообщениях"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    privacy: { ...p.privacy, filter_zalgo_text: v },
                  }))
                }
              />
            </div>
            <div className="stg-row">
              <span className="stg-row-title">{t('priv_shadow_ban')}</span>
              <GlassSwitch
                checked={Boolean(draft.privacy.shadow_ban_blocked_users)}
                ariaLabel={t('priv_shadow_ban')}
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    privacy: { ...p.privacy, shadow_ban_blocked_users: v },
                  }))
                }
              />
            </div>
          </section>

          <section ref={passcodeCardRef} className="stg-card" aria-labelledby={`${baseId}-lock`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-lock`} className="stg-card-title">Локальный код-пароль (Lock 423)</h3>
                <p className="stg-card-desc">Защищает локальный доступ к чатам и SQLite Vault</p>
              </div>
            </div>
            <div className="stg-card-body stg-stack-sm">
              {passcodeEnabled && (
                <div>
                  <label htmlFor={`${baseId}-cur-pin`} className="stg-field-label">
                    Текущий код-пароль
                  </label>
                  <input
                    id={`${baseId}-cur-pin`}
                    type="password"
                    className="ios-input"
                    placeholder="Введите текущий код"
                    value={currentPasscode}
                    onChange={(e) => setCurrentPasscode(e.target.value)}
                  />
                </div>
              )}
              <div>
                <label htmlFor={`${baseId}-new-pin`} className="stg-field-label">
                  {passcodeEnabled ? 'Новый код-пароль' : 'Код-пароль (минимум 4 символа)'}
                </label>
                <input
                  ref={passcodeInputRef}
                  id={`${baseId}-new-pin`}
                  type="password"
                  className="ios-input"
                  placeholder="От 4 символов"
                  value={newPasscode}
                  onChange={(e) => setNewPasscode(e.target.value)}
                />
              </div>
              <div>
                <label htmlFor={`${baseId}-confirm-pin`} className="stg-field-label">
                  Повторите код-пароль
                </label>
                <input
                  id={`${baseId}-confirm-pin`}
                  type="password"
                  className="ios-input"
                  placeholder="Подтвердите новый код"
                  value={confirmPasscode}
                  onChange={(e) => setConfirmPasscode(e.target.value)}
                />
                {confirmPasscode.length > 0 && confirmPasscode !== newPasscode && (
                  <div style={{ fontSize: 11.5, color: 'var(--danger-color, #ff453a)', marginTop: 4 }}>
                    Код-пароли не совпадают
                  </div>
                )}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <button
                  type="button"
                  className="ios-btn-primary"
                  disabled={newPasscode.length < 4 || newPasscode !== confirmPasscode}
                  onClick={async () => {
                    await handlePasscodeSubmit(false);
                    setConfirmPasscode('');
                  }}
                >
                  {passcodeEnabled ? 'Сменить пароль' : 'Включить пароль'}
                </button>
                {passcodeEnabled && (
                  <button
                    type="button"
                    className="ios-btn-danger"
                    disabled={!currentPasscode.trim()}
                    onClick={() => handlePasscodeSubmit(true)}
                  >
                    Отключить пароль
                  </button>
                )}
              </div>
              <div className="stg-row" style={{ marginTop: 8, paddingTop: 10, borderTop: '1px solid var(--glass-border)' }}>
                <span className="stg-row-title">{t('lock_auto_label')}</span>
                <select
                  className="ios-input stg-select"
                  disabled={!passcodeEnabled}
                  value={draft.privacy.auto_lock_minutes ?? 0}
                  onChange={(e) =>
                    applyPatch((p) => ({
                      ...p,
                      privacy: { ...p.privacy, auto_lock_minutes: Number(e.target.value) },
                    }))
                  }
                >
                  <option value={0}>{t('lock_auto_off')}</option>
                  <option value={1}>{t('lock_auto_1m')}</option>
                  <option value={5}>{t('lock_auto_5m')}</option>
                  <option value={15}>{t('lock_auto_15m')}</option>
                  <option value={60}>{t('lock_auto_1h')}</option>
                </select>
              </div>
            </div>
          </section>

          <section ref={sessionsCardRef} className="stg-card" aria-labelledby={`${baseId}-sessions`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-sessions`} className="stg-card-title">Активные сессии Telegram</h3>
                <p className="stg-card-desc">Устройства, авторизованные в вашем аккаунте</p>
              </div>
              <div style={{ display: 'flex', gap: 6 }}>
                {sessions.some((s) => !s.current) && (
                  <button
                    type="button"
                    className="ios-btn-danger stg-compact-btn"
                    onClick={() => setConfirmTerminateOthersOpen(true)}
                  >
                    Завершить другие
                  </button>
                )}
                <button
                  type="button"
                  className="ios-btn-ghost stg-compact-btn"
                  onClick={() => apiClient?.listSessions().then(setSessions).catch(() => {})}
                >
                  <IconRefresh size={13} />
                  <span>Обновить</span>
                </button>
              </div>
            </div>
            {sessionsLoading ? (
              <div className="stg-empty">Загрузка сессий...</div>
            ) : sessions.length === 0 ? (
              <div className="stg-empty">Нет данных о сессиях</div>
            ) : (
              sessions.map((s) => {
                const sessionHashStr = s.hash_str || String(s.hash);
                return (
                  <div key={sessionHashStr} className="stg-row">
                    <div className="stg-row-left stg-min0">
                      <span
                        className="ios-cell-icon"
                        style={{ background: s.current ? 'var(--tg-accent)' : 'var(--bg-elevated-2)' }}
                      >
                        <IconMonitor size={15} />
                      </span>
                      <div className="stg-min0">
                        <div className="stg-row-title stg-ellipsis">
                          {s.app_name} · {s.device_model}
                        </div>
                        <div className="stg-row-sub">
                          {s.platform} {s.system_version} · {s.ip} ({s.country})
                        </div>
                      </div>
                    </div>
                    {s.current ? (
                      <span className="stg-badge-current">Текущая</span>
                    ) : (
                      <button
                        type="button"
                        className="ios-btn-danger stg-compact-btn"
                        onClick={() => handleTerminateSession(sessionHashStr)}
                      >
                        Завершить
                      </button>
                    )}
                  </div>
                );
              })
            )}
          </section>
        </div>
      )}

      {/* SECTION: AUDIO, CALLS & NETWORK */}
      {normalizedSection === 'audio' && (
        <div className="stg-stack">
          <section className="stg-card" aria-labelledby={`${baseId}-notif`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-notif`} className="stg-card-title">Уведомления и свой звук</h3>
                <p className="stg-card-desc">
                  Всплывающие карточки Mirage, угол экрана, громкость и загрузка собственной мелодии
                </p>
              </div>
              <button
                type="button"
                className="ios-btn-ghost stg-compact-btn"
                onClick={() => void testDesktopNotification()}
              >
                <span>Тест уведомления</span>
              </button>
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Всплывающие уведомления от Mirage</span>
              <GlassSwitch
                checked={draft.advanced.notifications_enabled !== false}
                ariaLabel="Всплывающие уведомления от Mirage"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, notifications_enabled: v },
                  }))
                }
              />
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Звук входящих уведомлений</span>
              <GlassSwitch
                checked={draft.advanced.notification_sound_enabled !== false}
                ariaLabel="Звук входящих уведомлений"
                onChange={(v) => {
                  if (!v && activePreviewKey === 'notif') {
                    soundPreviewManager.stop();
                  }
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, notification_sound_enabled: v },
                  }));
                }}
              />
            </div>

            <div className="stg-row">
              <label htmlFor={`${baseId}-notif-corner`} className="stg-row-title">
                Угол экрана для уведомлений
              </label>
              <select
                id={`${baseId}-notif-corner`}
                className="ios-input stg-select"
                value={draft.advanced.notification_corner || 'bottom-right'}
                onChange={(e) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, notification_corner: e.target.value },
                  }))
                }
              >
                <option value="bottom-right" style={{ background: '#1c1c1e', color: '#ededed' }}>
                  Снизу справа
                </option>
                <option value="bottom-left" style={{ background: '#1c1c1e', color: '#ededed' }}>
                  Снизу слева
                </option>
                <option value="top-right" style={{ background: '#1c1c1e', color: '#ededed' }}>
                  Сверху справа
                </option>
                <option value="top-left" style={{ background: '#1c1c1e', color: '#ededed' }}>
                  Сверху слева
                </option>
              </select>
            </div>

            <div className="stg-row">
              <label htmlFor={`${baseId}-notif-vol`} className="stg-row-title">
                Громкость уведомлений ({draft.advanced.notification_sound_volume ?? 80}%)
              </label>
              <div style={{ width: 190 }}>
                <input
                  id={`${baseId}-notif-vol`}
                  type="range"
                  className="td-range-slider"
                  min={0}
                  max={100}
                  step={1}
                  value={draft.advanced.notification_sound_volume ?? 80}
                  aria-valuetext={`${draft.advanced.notification_sound_volume ?? 80}%`}
                  style={
                    {
                      '--control-value': draft.advanced.notification_sound_volume ?? 80,
                      '--attr-min': 0,
                      '--attr-max': 100,
                    } as React.CSSProperties
                  }
                  onChange={(e) =>
                    applyPatch((p) => ({
                      ...p,
                      advanced: {
                        ...p.advanced,
                        notification_sound_volume: Number(e.target.value),
                      },
                    }))
                  }
                />
              </div>
            </div>

            <div className="stg-row">
              <div>
                <div className="stg-row-title">Мелодия уведомления</div>
                <div className="stg-row-sub">
                  {draft.advanced.custom_notification_sound_name || 'Стандартный звук Mirage'}
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <input
                  ref={notifSoundInputRef}
                  type="file"
                  accept="audio/*,.mp3,.wav,.ogg,.m4a,.flac,.aac"
                  style={{ display: 'none' }}
                  onChange={(e) => {
                    const file = e.target.files?.[0];
                    e.target.value = '';
                    if (file) void handleUploadNotifSound(file);
                  }}
                />
                <button
                  type="button"
                  className="ios-btn-primary stg-compact-btn"
                  disabled={uploadingNotifSound || !apiClient}
                  onClick={() => notifSoundInputRef.current?.click()}
                >
                  <span>{uploadingNotifSound ? 'Загрузка...' : 'Загрузить звук'}</span>
                </button>
                <button
                  type="button"
                  className="ios-btn-ghost stg-compact-btn"
                  onClick={() => void previewNotifSound()}
                >
                  {notifPreviewPlaying ? <IconPause size={13} /> : <IconPlay size={13} />}
                  <span>{notifPreviewPlaying ? 'Стоп' : 'Прослушать'}</span>
                </button>
                {draft.advanced.custom_notification_sound && (
                  <button
                    type="button"
                    className="ios-btn-ghost stg-compact-btn"
                    onClick={() => void handleResetNotifSound()}
                  >
                    <span>Сбросить</span>
                  </button>
                )}
              </div>
            </div>

            <div className="stg-row">
              <div>
                <div className="stg-row-title">Звук входящего звонка</div>
                <div className="stg-row-sub">
                  Рингтон при входящем вызове (работает в фоне и при игре)
                </div>
              </div>
              <GlassSwitch
                checked={draft.advanced.call_ringtone_enabled ?? true}
                ariaLabel="Звук входящего звонка"
                onChange={(v) => {
                  if (!v && activePreviewKey === 'ringtone') {
                    soundPreviewManager.stop();
                  }
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, call_ringtone_enabled: v },
                  }));
                }}
              />
            </div>

            <div className="stg-row">
              <div>
                <div className="stg-row-title">Громкость рингтона</div>
                <div className="stg-row-sub">
                  {draft.advanced.call_ringtone_volume ?? 80}%
                </div>
              </div>
              <div style={{ width: 170 }}>
                <GlassSlider
                  min={0}
                  max={100}
                  step={5}
                  value={draft.advanced.call_ringtone_volume ?? 80}
                  onChange={(val) =>
                    applyPatch((p) => ({
                      ...p,
                      advanced: {
                        ...p.advanced,
                        call_ringtone_volume: Number(val),
                      },
                    }))
                  }
                />
              </div>
            </div>

            <div className="stg-row">
              <div>
                <div className="stg-row-title">Мелодия звонка (рингтон)</div>
                <div className="stg-row-sub">
                  {draft.advanced.custom_call_ringtone_name || 'Стандартный рингтон Mirage'}
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <input
                  ref={callRingtoneInputRef}
                  type="file"
                  accept="audio/*,.mp3,.wav,.ogg,.m4a,.flac,.aac"
                  style={{ display: 'none' }}
                  onChange={(e) => {
                    const file = e.target.files?.[0];
                    e.target.value = '';
                    if (file) void handleUploadCallRingtone(file);
                  }}
                />
                <button
                  type="button"
                  className="ios-btn-primary stg-compact-btn"
                  disabled={uploadingRingtone || !apiClient}
                  onClick={() => callRingtoneInputRef.current?.click()}
                >
                  <span>{uploadingRingtone ? 'Загрузка...' : 'Загрузить мелодию'}</span>
                </button>
                <button
                  type="button"
                  className="ios-btn-ghost stg-compact-btn"
                  onClick={() => void previewCallRingtone()}
                >
                  {ringtonePreviewPlaying ? <IconPause size={13} /> : <IconPlay size={13} />}
                  <span>{ringtonePreviewPlaying ? 'Стоп' : 'Прослушать'}</span>
                </button>
                {draft.advanced.custom_call_ringtone && (
                  <button
                    type="button"
                    className="ios-btn-ghost stg-compact-btn"
                    onClick={() => void handleResetCallRingtone()}
                  >
                    <span>Сбросить</span>
                  </button>
                )}
              </div>
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-notif-rules`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-notif-rules`} className="stg-card-title">
                  Фильтры уведомлений, белый список и новые чаты
                </h3>
                <p className="stg-card-desc">
                  Управляйте, от кого приходят звуки и карточки: все, только белый список или полная тишина
                </p>
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                <button
                  type="button"
                  className="ios-btn-ghost stg-compact-btn"
                  disabled={bulkMuting}
                  onClick={() => {
                    applyPatch((p) => ({
                      ...p,
                      advanced: { ...p.advanced, notification_mode: 'mute_all' },
                    }));
                    showToast('Звук и уведомления выключены для всех чатов', 'info');
                  }}
                >
                  <span>Выключить звук всем</span>
                </button>
                <button
                  type="button"
                  className="ios-btn-primary stg-compact-btn"
                  disabled={bulkMuting}
                  onClick={async () => {
                    setBulkMuting(true);
                    try {
                      applyPatch((p) => ({
                        ...p,
                        advanced: {
                          ...p.advanced,
                          notification_mode: 'default',
                          notification_muted_ids: [],
                        },
                      }));
                      await onBulkMuteChats?.(false);
                      showToast('Уведомления и звук включены для всех чатов', 'success');
                    } catch {
                      showToast('Не удалось обновить статус чатов', 'danger');
                    } finally {
                      setBulkMuting(false);
                    }
                  }}
                >
                  <span>{bulkMuting ? 'Обновление...' : 'Включить звук всем'}</span>
                </button>
              </div>
            </div>

            {(() => {
              const rawMode = (draft.advanced.notification_mode || 'default').toLowerCase();
              const activeMode: 'default' | 'whitelist' | 'mute_all' =
                rawMode === 'whitelist' ? 'whitelist' : rawMode === 'mute_all' ? 'mute_all' : 'default';
              const whitelistSet = new Set(draft.advanced.notification_whitelist_ids ?? []);
              const mutedSet = new Set(draft.advanced.notification_muted_ids ?? []);

              const toggleWhitelist = (chatId: number) => {
                applyPatch((p) => {
                  const cur = p.advanced.notification_whitelist_ids ?? [];
                  const exists = cur.includes(chatId);
                  const next = exists ? cur.filter((id) => id !== chatId) : [...cur, chatId];
                  return {
                    ...p,
                    advanced: { ...p.advanced, notification_whitelist_ids: next },
                  };
                });
              };

              const toggleDefaultNotify = (chat: ChatRecord) => {
                const currentlyEnabled =
                  !mutedSet.has(chat.chat_id) &&
                  (whitelistSet.has(chat.chat_id) || !chat.is_muted);
                const nextEnabled = !currentlyEnabled;
                applyPatch((p) => {
                  let wl = p.advanced.notification_whitelist_ids ?? [];
                  let ml = p.advanced.notification_muted_ids ?? [];
                  if (nextEnabled) {
                    ml = ml.filter((id) => id !== chat.chat_id);
                    if (chat.is_muted && !wl.includes(chat.chat_id)) {
                      wl = [...wl, chat.chat_id];
                    }
                  } else {
                    wl = wl.filter((id) => id !== chat.chat_id);
                    if (!ml.includes(chat.chat_id)) {
                      ml = [...ml, chat.chat_id];
                    }
                  }
                  return {
                    ...p,
                    advanced: {
                      ...p.advanced,
                      notification_whitelist_ids: wl,
                      notification_muted_ids: ml,
                    },
                  };
                });
              };

              const q = notifChatQuery.trim().toLowerCase();
              const visibleChats = chats.filter((c) => {
                if (selfChatId && c.chat_id === selfChatId) return false;
                if (notifChatFilter === 'private' && c.chat_type !== 'private') return false;
                if (
                  notifChatFilter === 'groups' &&
                  c.chat_type !== 'group' &&
                  c.chat_type !== 'supergroup'
                ) {
                  return false;
                }
                if (notifChatFilter === 'channels' && c.chat_type !== 'channel') return false;
                if (notifChatFilter === 'selected') {
                  if (activeMode === 'whitelist') {
                    if (!whitelistSet.has(c.chat_id)) return false;
                  } else {
                    const enabled =
                      !mutedSet.has(c.chat_id) &&
                      (whitelistSet.has(c.chat_id) || !c.is_muted);
                    if (!enabled) return false;
                  }
                }
                if (q) {
                  const titleHit = (c.title || '').toLowerCase().includes(q);
                  const userHit = (c.username || '').toLowerCase().includes(q);
                  if (!titleHit && !userHit) return false;
                }
                return true;
              });

              const typeLabel = (ct: ChatRecord['chat_type']) => {
                if (ct === 'private') return 'Личный';
                if (ct === 'channel') return 'Канал';
                return 'Группа';
              };

              return (
                <>
                  <div className="stg-notif-modes" role="tablist" aria-label="Режим уведомлений">
                    {(
                      [
                        { id: 'default', label: 'Обычный (выборочный мут)' },
                        { id: 'whitelist', label: `Белый список (${whitelistSet.size})` },
                        { id: 'mute_all', label: 'Без звука всем' },
                      ] as const
                    ).map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        role="tab"
                        aria-selected={activeMode === m.id}
                        className={`stg-notif-mode-btn ${activeMode === m.id ? 'is-active' : ''}`}
                        onClick={() =>
                          applyPatch((p) => ({
                            ...p,
                            advanced: { ...p.advanced, notification_mode: m.id },
                          }))
                        }
                      >
                        {m.label}
                      </button>
                    ))}
                  </div>

                  <div className="stg-row">
                    <div>
                      <div className="stg-row-title">Сразу заглушать новые личные чаты</div>
                      <div className="stg-row-sub">
                        Если напишет новый человек — звук и всплывающие карточки будут отключены
                      </div>
                    </div>
                    <GlassSwitch
                      checked={Boolean(draft.advanced.mute_new_private_chats)}
                      ariaLabel="Сразу заглушать новые личные чаты"
                      onChange={(v) =>
                        applyPatch((p) => ({
                          ...p,
                          advanced: { ...p.advanced, mute_new_private_chats: v },
                        }))
                      }
                    />
                  </div>

                  <div className="stg-row">
                    <div>
                      <div className="stg-row-title">Сразу заглушать новые группы</div>
                      <div className="stg-row-sub">
                        Новые беседы и супергруппы добавляются без звука
                      </div>
                    </div>
                    <GlassSwitch
                      checked={Boolean(draft.advanced.mute_new_groups)}
                      ariaLabel="Сразу заглушать новые группы"
                      onChange={(v) =>
                        applyPatch((p) => ({
                          ...p,
                          advanced: { ...p.advanced, mute_new_groups: v },
                        }))
                      }
                    />
                  </div>

                  <div className="stg-row">
                    <div>
                      <div className="stg-row-title">Сразу заглушать новые каналы</div>
                      <div className="stg-row-sub">
                        Новые каналы будут без звука и уведомлений по умолчанию
                      </div>
                    </div>
                    <GlassSwitch
                      checked={Boolean(draft.advanced.mute_new_channels)}
                      ariaLabel="Сразу заглушать новые каналы"
                      onChange={(v) =>
                        applyPatch((p) => ({
                          ...p,
                          advanced: { ...p.advanced, mute_new_channels: v },
                        }))
                      }
                    />
                  </div>

                  {activeMode === 'mute_all' ? (
                    <div className="stg-notif-banner">
                      <span>
                        Все чаты, контакты и группы сейчас заглушены (Избранное всегда без уведомлений).
                      </span>
                      <button
                        type="button"
                        className="ios-btn-ghost stg-compact-btn"
                        onClick={() =>
                          applyPatch((p) => ({
                            ...p,
                            advanced: { ...p.advanced, notification_mode: 'whitelist' },
                          }))
                        }
                      >
                        <span>Перейти в белый список</span>
                      </button>
                    </div>
                  ) : (
                    <div className="stg-notif-picker">
                      <div className="stg-notif-picker-top">
                        <input
                          type="search"
                          className="ios-input stg-notif-search"
                          placeholder="Поиск контактов, групп и каналов..."
                          value={notifChatQuery}
                          onChange={(e) => setNotifChatQuery(e.target.value)}
                        />
                        {activeMode === 'whitelist' && whitelistSet.size > 0 && (
                          <button
                            type="button"
                            className="ios-btn-ghost stg-compact-btn"
                            onClick={() =>
                              applyPatch((p) => ({
                                ...p,
                                advanced: { ...p.advanced, notification_whitelist_ids: [] },
                              }))
                            }
                          >
                            <span>Очистить ({whitelistSet.size})</span>
                          </button>
                        )}
                      </div>

                      <div className="stg-notif-filter-pills">
                        {(
                          [
                            { id: 'all', label: 'Все' },
                            { id: 'private', label: 'Личные' },
                            { id: 'groups', label: 'Группы' },
                            { id: 'channels', label: 'Каналы' },
                            { id: 'selected', label: activeMode === 'whitelist' ? 'В белом списке' : 'Со звуком' },
                          ] as const
                        ).map((f) => (
                          <button
                            key={f.id}
                            type="button"
                            className={`stg-notif-pill ${notifChatFilter === f.id ? 'is-active' : ''}`}
                            onClick={() => setNotifChatFilter(f.id)}
                          >
                            {f.label}
                          </button>
                        ))}
                      </div>

                      <div className="stg-notif-chat-list">
                        {visibleChats.length === 0 ? (
                          <div className="stg-notif-empty">
                            Нет подходящих чатов
                          </div>
                        ) : (
                          visibleChats.slice(0, 120).map((c) => {
                            const isEnabled =
                              activeMode === 'whitelist'
                                ? whitelistSet.has(c.chat_id)
                                : !mutedSet.has(c.chat_id) &&
                                  (whitelistSet.has(c.chat_id) || !c.is_muted);
                            return (
                              <div key={c.chat_id} className="stg-notif-chat-row">
                                <Avatar
                                  idSeed={c.chat_id}
                                  title={c.title}
                                  src={
                                    apiClient
                                      ? apiClient.getChatAvatarUrl(
                                          c.chat_id,
                                          c.photo_id_str ?? c.photo_id,
                                          'small'
                                        )
                                      : undefined
                                  }
                                  placeholderThumb={c.avatar_stripped_thumb}
                                  isGroupOrChannel={c.chat_type !== 'private'}
                                  size={30}
                                />
                                <div className="stg-notif-chat-meta">
                                  <span className="stg-notif-chat-title">{c.title}</span>
                                  <span className="stg-notif-chat-kind">
                                    {typeLabel(c.chat_type)}
                                    {c.username ? ` · @${c.username}` : ''}
                                  </span>
                                </div>
                                <GlassSwitch
                                  checked={isEnabled}
                                  ariaLabel={`Уведомления для ${c.title}`}
                                  onChange={() =>
                                    activeMode === 'whitelist'
                                      ? toggleWhitelist(c.chat_id)
                                      : toggleDefaultNotify(c)
                                  }
                                />
                              </div>
                            );
                          })
                        )}
                      </div>
                    </div>
                  )}
                </>
              );
            })()}
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-devices`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-devices`} className="stg-card-title">Устройства для звонков и голосовых</h3>
                <p className="stg-card-desc">
                  Выбранные микрофон и динамики автоматически применяются в WebRTC-звонках
                </p>
              </div>
              <button
                type="button"
                className="ios-btn-ghost stg-compact-btn"
                onClick={() => void refreshAudioDevices()}
              >
                <IconRefresh size={13} />
                <span>Обновить</span>
              </button>
            </div>

            <div className="stg-row">
              <label htmlFor={`${baseId}-mic-select`} className="stg-row-title">Микрофон</label>
              <select
                id={`${baseId}-mic-select`}
                className="ios-input stg-select"
                value={draft.advanced.preferred_mic_id || ''}
                onChange={(e) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, preferred_mic_id: e.target.value || null },
                  }))
                }
              >
                <option value="" style={{ background: '#1c1c1e', color: '#ededed' }}>
                  По умолчанию системы
                </option>
                {micList.map((m) => (
                  <option key={m.deviceId} value={m.deviceId} style={{ background: '#1c1c1e', color: '#ededed' }}>
                    {m.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="stg-row">
              <label htmlFor={`${baseId}-spk-select`} className="stg-row-title">Динамики / Наушники</label>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <select
                  id={`${baseId}-spk-select`}
                  className="ios-input stg-select"
                  value={draft.advanced.preferred_speaker_id || ''}
                  onChange={(e) =>
                    applyPatch((p) => ({
                      ...p,
                      advanced: { ...p.advanced, preferred_speaker_id: e.target.value || null },
                    }))
                  }
                >
                  <option value="" style={{ background: '#1c1c1e', color: '#ededed' }}>
                    По умолчанию системы
                  </option>
                  {speakerList.map((sp) => (
                    <option key={sp.deviceId} value={sp.deviceId} style={{ background: '#1c1c1e', color: '#ededed' }}>
                      {sp.label}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="ios-btn-ghost stg-compact-btn"
                  title="Проверить звук динамиков"
                  onClick={() => void playSpeakerChime()}
                >
                  <IconVolumeOn size={14} />
                  <span>Тест</span>
                </button>
              </div>
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-rnnoise`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-rnnoise`} className="stg-card-title">
                  Нейрошумоподавление RNNoise (Telegram Spec)
                </h3>
                <p className="stg-card-desc">
                  48 кГц Xiph RNNoise работает в реальном времени через AudioWorklet WASM в звонках и в Rust для голосовых
                </p>
              </div>
            </div>

            <div className="stg-row stg-row-col">
              <div className="ios-segmented-control" style={{ gridTemplateColumns: 'repeat(3, 1fr)' }}>
                {(['off', 'soft', 'max'] as NoiseSuppressionLevel[]).map((lvl) => (
                  <button
                    key={lvl}
                    type="button"
                    className={`ios-segmented-btn ${draft.audio.rnnoise_level === lvl ? 'active' : ''}`}
                    onClick={() =>
                      applyPatch((p) => ({ ...p, audio: { ...p.audio, rnnoise_level: lvl } }))
                    }
                  >
                    {lvl === 'off' ? 'Выкл' : lvl === 'soft' ? 'Мягкий (65%)' : 'Максимум (100%)'}
                  </button>
                ))}
              </div>
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Высокий битрейт голосовых сообщений</span>
              <GlassSwitch
                checked={draft.audio.high_bitrate_voice}
                ariaLabel="Высокий битрейт голосовых сообщений"
                onChange={(v) =>
                  applyPatch((p) => ({ ...p, audio: { ...p.audio, high_bitrate_voice: v } }))
                }
              />
            </div>

            <div className="stg-row stg-row-col">
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                <div>
                  <div className="stg-row-title">Проверка микрофона: До и После RNNoise</div>
                  <div className="stg-row-sub">
                    {micStats || 'Запишите 3 секунды речи на фоне шума для A/B-сравнения'}
                  </div>
                </div>
                <button
                  type="button"
                  className="ios-btn-primary stg-compact-btn"
                  disabled={micTesting}
                  onClick={runMicLoopbackTest}
                >
                  <IconMic size={14} />
                  <span>{micTesting ? 'Запись 3 с...' : 'Записать тест'}</span>
                </button>
              </div>

              {micTestResult && (
                <div className="stg-ab-panel">
                  <div className="stg-ab-metrics">
                    <span>Шум до: <strong>{micTestResult.inputDb}</strong></span>
                    <span>После RNNoise: <strong>{micTestResult.outputDb}</strong></span>
                    <span>Речевой VAD: <strong>{micTestResult.vadPct}%</strong></span>
                  </div>
                  <div className="stg-ab-buttons">
                    <button
                      type="button"
                      className="ios-btn-ghost stg-compact-btn"
                      onClick={() => playAudioUrlOnSpeaker(micTestResult.rawUrl, 'mic-raw')}
                    >
                      <IconPlay size={13} />
                      <span>Слушать оригинал</span>
                    </button>
                    <button
                      type="button"
                      className="ios-btn-primary stg-compact-btn"
                      onClick={() => playAudioUrlOnSpeaker(micTestResult.denoisedUrl, 'mic-rnnoise')}
                    >
                      <IconPlay size={13} />
                      <span>Слушать с RNNoise</span>
                    </button>
                  </div>
                </div>
              )}
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-network`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-network`} className="stg-card-title">Сеть и передача медиа</h3>
                <p className="stg-card-desc">Прокси-сервер MTProto и правила подгрузки файлов</p>
              </div>
            </div>

            <div className="stg-card-body">
              <label htmlFor={`${baseId}-proxy`} className="stg-field-label">
                SOCKS5 / HTTP Прокси
              </label>
              <p id={`${baseId}-proxy-hint`} className="stg-field-hint">
                Применяется при следующем переподключении MTProto или перезапуске демона
              </p>
              <div className="stg-input-row">
                <input
                  id={`${baseId}-proxy`}
                  aria-describedby={`${baseId}-proxy-hint`}
                  type="text"
                  className="ios-input"
                  placeholder="socks5://127.0.0.1:1080"
                  value={draft.network.proxy_url || ''}
                  onChange={(e) =>
                    applyPatch(
                      (p) => ({
                        ...p,
                        network: { ...p.network, proxy_url: e.target.value || null },
                      }),
                      'manual'
                    )
                  }
                />
                <button
                  type="button"
                  className="ios-btn-ghost"
                  onClick={() => persistNow(draft, false)}
                >
                  Применить
                </button>
              </div>
            </div>

            {apiClient && (
              <div className="stg-card-body" style={{ borderTop: '1px solid var(--border-subtle)', paddingTop: 12 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                  <span className="stg-field-label">Telegram API (BYOK / DPAPI)</span>
                  <span className="stg-badge-current">
                    {status?.has_api_credentials ? 'Сохранены в Windows DPAPI' : 'Не заданы'}
                  </span>
                </div>
                <p className="stg-field-hint">
                  Личные TG_API_ID и TG_API_HASH с my.telegram.org. Шифруются локально через Windows DPAPI.
                </p>
                <div className="stg-input-row" style={{ flexWrap: 'wrap', gap: 8 }}>
                  <input
                    type="text"
                    inputMode="numeric"
                    className="ios-input"
                    style={{ flex: '1 1 130px' }}
                    placeholder="API ID (число)"
                    value={byokApiId}
                    onChange={(e) => setByokApiId(e.target.value)}
                  />
                  <input
                    type="password"
                    className="ios-input"
                    style={{ flex: '2 1 210px' }}
                    placeholder="API Hash (32 hex-символа)"
                    value={byokApiHash}
                    onChange={(e) => setByokApiHash(e.target.value)}
                  />
                  <button
                    type="button"
                    className="ios-btn-ghost"
                    disabled={byokSaving || (!byokApiId.trim() && !byokApiHash.trim())}
                    onClick={() => {
                      const idRaw = byokApiId.trim();
                      const hashRaw = byokApiHash.trim();
                      let parsedId: number | undefined;
                      if (idRaw) {
                        if (!/^\d+$/.test(idRaw)) {
                          showToast('API ID должен содержать только цифры', 'danger');
                          return;
                        }
                        const num = Number(idRaw);
                        if (!Number.isInteger(num) || num < 1 || num > 2147483647) {
                          showToast('API ID должен быть в диапазоне 1..2147483647', 'danger');
                          return;
                        }
                        parsedId = num;
                      }
                      if (hashRaw && !/^[0-9a-fA-F]{32}$/.test(hashRaw)) {
                        showToast('API Hash должен состоять из 32 hex-символов', 'danger');
                        return;
                      }
                      setByokSaving(true);
                      void apiClient
                        .saveAuthConfig({
                          ...(parsedId ? { api_id: parsedId } : {}),
                          ...(hashRaw ? { api_hash: hashRaw } : {}),
                        })
                        .then(() => {
                          setByokApiId('');
                          setByokApiHash('');
                          showToast('API-ключи обновлены и зашифрованы в DPAPI', 'success');
                        })
                        .catch((err) => {
                          showToast(
                            err instanceof Error ? err.message : 'Ошибка сохранения API-ключей',
                            'danger'
                          );
                        })
                        .finally(() => setByokSaving(false));
                    }}
                  >
                    {byokSaving ? 'Сохранение...' : 'Обновить ключи'}
                  </button>
                </div>
              </div>
            )}

            <div className="stg-row">
              <span className="stg-row-title">Предзагрузка медиа при прокрутке</span>
              <GlassSwitch
                checked={draft.network.preload_media_on_scroll}
                ariaLabel="Предзагрузка медиа при прокрутке"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    network: { ...p.network, preload_media_on_scroll: v },
                  }))
                }
              />
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Отправлять фото без сжатия по умолчанию</span>
              <GlassSwitch
                checked={draft.network.send_photos_uncompressed}
                ariaLabel="Отправлять фото без сжатия"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    network: { ...p.network, send_photos_uncompressed: v },
                  }))
                }
              />
            </div>
          </section>
        </div>
      )}

      {/* SECTION: ADVANCED */}
      {normalizedSection === 'advanced' && (
        <div className="stg-stack">
          <section className="stg-card" aria-labelledby={`${baseId}-ram`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-ram`} className="stg-card-title">Память и производительность</h3>
                <p className="stg-card-desc">Контроль рабочего набора ОЗУ и плавности анимаций</p>
              </div>
            </div>

            <div className="stg-row">
              <div>
                <div className="stg-row-title">Оперативная память демона</div>
                <div className="stg-row-sub">
                  {status
                    ? `${(status.working_set_bytes / (1024 * 1024)).toFixed(1)} MB · PID ${status.pid}`
                    : '—'}
                </div>
              </div>
              <button type="button" className="ios-btn-primary stg-compact-btn" onClick={onTrimRam}>
                Очистить ОЗУ
              </button>
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Энергосбережение (уменьшить анимации)</span>
              <GlassSwitch
                checked={draft.advanced.power_saving_disable_animations}
                ariaLabel="Уменьшить анимации интерфейса"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, power_saving_disable_animations: v },
                  }))
                }
              />
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-storage`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-storage`} className="stg-card-title">Хранилище и кэш (data/)</h3>
                <p className="stg-card-desc">
                  Очистка временного медиа-кэша без удаления Сейфа удалёнок и SQLite-истории
                </p>
              </div>
              <button
                type="button"
                className="ios-btn-ghost stg-compact-btn"
                onClick={loadStorageStats}
                disabled={storageLoading}
              >
                <IconRefresh size={13} />
                <span>{storageLoading ? '...' : 'Обновить'}</span>
              </button>
            </div>
            {storageStats ? (
              <>
                <div className="stg-row">
                  <div>
                    <div className="stg-row-title">
                      Доступно к очистке: {(storageStats.clearable_bytes / (1024 * 1024)).toFixed(2)} MB
                    </div>
                    <div className="stg-row-sub">
                      Защищено (Сейф + БД): {(storageStats.vault_protected_bytes / (1024 * 1024)).toFixed(2)} MB
                    </div>
                  </div>
                  <button
                    type="button"
                    className="ios-btn-primary stg-compact-btn"
                    disabled={clearingStorage || selectedCacheBuckets.length === 0}
                    onClick={() => void handleClearStorageCache()}
                  >
                    {clearingStorage ? 'Очистка...' : 'Очистить выбранный кэш'}
                  </button>
                </div>
                {storageStats.categories.map((cat) => {
                  const checked = cat.clearable && selectedCacheBuckets.includes(cat.id);
                  const sizeMb = (cat.bytes / (1024 * 1024)).toFixed(2);
                  return (
                    <div key={cat.id} className="stg-row">
                      <div className="stg-min0">
                        <div className="stg-row-title">{cat.label}</div>
                        <div className="stg-row-sub">
                          {sizeMb} MB · {cat.files_count} файлов
                        </div>
                      </div>
                      {cat.clearable ? (
                        <input
                          type="checkbox"
                          checked={checked}
                          aria-label={`Очистить ${cat.label}`}
                          onChange={() =>
                            setSelectedCacheBuckets((prev) =>
                              checked ? prev.filter((x) => x !== cat.id) : [...prev, cat.id]
                            )
                          }
                        />
                      ) : (
                        <span className="stg-badge-current">Сейф защищён</span>
                      )}
                    </div>
                  );
                })}
              </>
            ) : (
              <div className="stg-empty">
                {storageLoading ? 'Подсчёт размера data/...' : 'Нет данных о хранилище'}
              </div>
            )}
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-win`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-win`} className="stg-card-title">Окно и системный трей</h3>
              </div>
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Показывать иконку в трее Windows</span>
              <GlassSwitch
                checked={draft.advanced.show_tray_icon}
                ariaLabel="Показывать иконку в трее Windows"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, show_tray_icon: v },
                  }))
                }
              />
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Показывать число непрочитанных в заголовке</span>
              <GlassSwitch
                checked={draft.advanced.show_unread_in_title}
                ariaLabel="Показывать непрочитанные в заголовке"
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, show_unread_in_title: v },
                  }))
                }
              />
            </div>

            <div className="stg-row">
              <span className="stg-row-title">Показывать секунды у сообщений (ЧЧ:ММ:СС)</span>
              <GlassSwitch
                checked={draft.theme.show_seconds_in_time}
                ariaLabel="Показывать секунды у сообщений"
                onChange={(v) => updateTheme({ show_seconds_in_time: v })}
              />
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-autodl`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-autodl`} className="stg-card-title">Автозагрузка медиа</h3>
              </div>
            </div>
            {[
              { key: 'auto_download_private' as const, label: 'В личных чатах' },
              { key: 'auto_download_groups' as const, label: 'В группах' },
              { key: 'auto_download_channels' as const, label: 'В каналах' },
            ].map((item) => (
              <div key={item.key} className="stg-row">
                <span className="stg-row-title">{item.label}</span>
                <GlassSwitch
                  checked={draft.advanced[item.key]}
                  ariaLabel={item.label}
                  onChange={(v) =>
                    applyPatch((p) => ({
                      ...p,
                      advanced: { ...p.advanced, [item.key]: v },
                    }))
                  }
                />
              </div>
            ))}
          </section>
        </div>
      )}

      {/* SECTION: LANGUAGE */}
      {normalizedSection === 'language' && (
        <div className="stg-stack">
          <section className="stg-card" aria-labelledby={`${baseId}-translate`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-translate`} className="stg-card-title">{t('lang_translate_title')}</h3>
                <p className="stg-card-desc">{t('lang_translate_desc')}</p>
              </div>
            </div>
            <div className="stg-row">
              <span className="stg-row-title">{t('lang_show_btn')}</span>
              <GlassSwitch
                checked={draft.advanced.show_translate_button !== false}
                ariaLabel={t('lang_show_btn')}
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, show_translate_button: v },
                  }))
                }
              />
            </div>
            <div className="stg-row">
              <span className="stg-row-title">{t('lang_translate_chats')}</span>
              <GlassSwitch
                checked={Boolean(draft.advanced.translate_entire_chats)}
                ariaLabel={t('lang_translate_chats')}
                onChange={(v) =>
                  applyPatch((p) => ({
                    ...p,
                    advanced: { ...p.advanced, translate_entire_chats: v },
                  }))
                }
              />
            </div>
            <div className="stg-row stg-row-col">
              <div className="stg-row-title">{t('lang_do_not_translate')}</div>
              <div className="stg-scale-chips">
                {[
                  { code: 'ru', name: 'Русский' },
                  { code: 'en', name: 'English' },
                  { code: 'uk', name: 'Українська' },
                  { code: 'de', name: 'Deutsch' },
                  { code: 'zh', name: '中文' },
                ].map((l) => {
                  const list = draft.advanced.do_not_translate_langs || [];
                  const active = list.includes(l.code);
                  return (
                    <button
                      key={l.code}
                      type="button"
                      className={`stg-filter-chip ${active ? 'is-active' : ''}`}
                      onClick={() => {
                        const next = active
                          ? list.filter((x) => x !== l.code)
                          : [...list, l.code];
                        applyPatch((p) => ({
                          ...p,
                          advanced: { ...p.advanced, do_not_translate_langs: next },
                        }));
                      }}
                    >
                      {l.name}
                    </button>
                  );
                })}
              </div>
            </div>
          </section>

          <section className="stg-card" aria-labelledby={`${baseId}-uilang`}>
            <div className="stg-card-head">
              <div>
                <h3 id={`${baseId}-uilang`} className="stg-card-title">{t('lang_title')}</h3>
                <p className="stg-card-desc">{t('lang_desc')}</p>
              </div>
            </div>
            <div className="stg-notif-picker">
              <div className="stg-notif-picker-top">
                <div className="td-search-box" style={{ flex: 1 }}>
                  <IconSearch size={14} />
                  <input
                    type="text"
                    className="ios-input stg-notif-search"
                    placeholder={t('lang_search')}
                    value={langQuery}
                    onChange={(e) => setLangQuery(e.target.value)}
                  />
                </div>
              </div>
              <div className="stg-lang-list">
                {[
                  { code: 'ru', native: 'Русский', local: 'Русский' },
                  { code: 'en', native: 'English', local: 'Английский' },
                  { code: 'uk', native: 'Українська', local: 'Украинский' },
                  { code: 'de', native: 'Deutsch', local: 'Немецкий' },
                ]
                  .filter((l) => {
                    const q = langQuery.trim().toLowerCase();
                    if (!q) return true;
                    return (
                      l.native.toLowerCase().includes(q) ||
                      l.local.toLowerCase().includes(q) ||
                      l.code.includes(q)
                    );
                  })
                  .map((l) => {
                    const selected = (draft.advanced.ui_language || 'ru') === l.code;
                    return (
                      <button
                        key={l.code}
                        type="button"
                        className={`stg-lang-row ${selected ? 'active' : ''}`}
                        onClick={() => {
                          applyPatch((p) => ({
                            ...p,
                            advanced: { ...p.advanced, ui_language: l.code },
                          }));
                          showToast(`${t('lang_selected_toast')}${l.native}`, 'info');
                        }}
                      >
                        <div>
                          <div className="stg-row-title">{l.native}</div>
                          <div className="stg-row-sub">{l.local}</div>
                        </div>
                        <span className={`stg-radio ${selected ? 'checked' : ''}`}>
                          {selected && <span className="stg-radio-dot" />}
                        </span>
                      </button>
                    );
                  })}
              </div>
            </div>
          </section>
        </div>
      )}

      {/* SECTION: ABOUT */}
      {normalizedSection === 'about' && (
        <div className="stg-stack">
          <section className="stg-card stg-about-hero" aria-label="О клиенте Mirage">
            <div className="stg-about-logo">M</div>
            <div className="stg-about-name">Mirage Desktop v{status?.version || '1.0.0'}</div>
            <p className="stg-about-desc">
              Высокопроизводительный Telegram-клиент на чистом Rust (grammers MTProto Layer 233 +
              SQLite FTS5 Vault + Xiph RNNoise) и Tauri v2 Liquid Glass.
            </p>
            <div className="stg-about-pills">
              <span className="stg-pill">MTProto Layer 233</span>
              <span className="stg-pill">tgcalls v2 E2EE</span>
              <span className="stg-pill">Xiph RNNoise 48kHz</span>
              <span className="stg-pill">Ghost Mode</span>
            </div>
            {status && (
              <div className="stg-about-stats">
                <span>Статус: {status.telegram_connected ? 'Подключено' : 'Офлайн'}</span>
                <span>PID: {status.pid}</span>
                <span>ОЗУ демона: {(status.working_set_bytes / (1024 * 1024)).toFixed(1)} MB</span>
              </div>
            )}
          </section>
        </div>
      )}

      <ProfileShowcaseModal
        isOpen={showcaseOpen}
        onClose={() => setShowcaseOpen(false)}
        showcase={showcase}
        apiClient={apiClient}
        onPlayTrack={(track) => {
          onPlayTrack?.(track);
          setShowcaseOpen(false);
        }}
      />

      <ConfirmDialog
        isOpen={confirmTerminateOthersOpen}
        title="Завершить все другие сеансы?"
        message="Все устройства, кроме текущего окна Mirage, будут разлогинены в Telegram."
        confirmLabel="Завершить другие"
        danger
        onConfirm={() => void handleTerminateAllOtherSessions()}
        onCancel={() => setConfirmTerminateOthersOpen(false)}
      />
    </div>
  );
};
