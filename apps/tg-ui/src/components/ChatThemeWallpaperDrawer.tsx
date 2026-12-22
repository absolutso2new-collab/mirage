import React, { useEffect, useRef, useState } from 'react';
import { ChatThemeConfig, WallpaperItem } from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { AppleEmoji } from './AppleEmoji';
import { CachedImg } from './CachedImg';
import { CustomScrollbar } from './CustomScrollbar';
import { IconCheck, IconClose, IconPlus, IconTrash } from './Icons';
import { useToast } from './LiquidToast';
import { useHorizontalDragScroll } from '../utils/useHorizontalDragScroll';

const CHAT_THEMES_STORAGE_KEY = 'mirage_chat_themes_v1';
const CHAT_WALLPAPERS_STORAGE_KEY = 'mirage_chat_wallpapers_v1';

export interface PerChatWallpaperOverride {
  preset: string;
  customUrl: string | null;
}

export const CHAT_THEME_PRESETS: ChatThemeConfig[] = [
  {
    id: 'none',
    emoji: '❌',
    label: 'Без темы',
    accent: '#4082bc',
    outgoingBg: '',
    incomingBg: '',
    cardBg: '#12151a',
  },
  {
    id: 'chick',
    emoji: '🐥',
    label: 'Янтарь',
    accent: '#e0a43b',
    outgoingBg: 'linear-gradient(135deg, #6b4f1d 0%, #493412 100%)',
    incomingBg: '#1c1e24',
    cardBg: 'radial-gradient(circle at 50% 24%, #2f2411 0%, #111318 100%)',
    wallpaperPreset: 'sunset',
  },
  {
    id: 'snowman',
    emoji: '⛄',
    label: 'Арктика',
    accent: '#4ca6eb',
    outgoingBg: 'linear-gradient(135deg, #245b8a 0%, #193e61 100%)',
    incomingBg: '#172029',
    cardBg: 'radial-gradient(circle at 50% 24%, #152b3f 0%, #0e1319 100%)',
    wallpaperPreset: 'midnight',
  },
  {
    id: 'diamond',
    emoji: '💎',
    label: 'Сапфир',
    accent: '#5c8bf2',
    outgoingBg: 'linear-gradient(135deg, #3659ab 0%, #4b439c 100%)',
    incomingBg: '#1b1e2b',
    cardBg: 'radial-gradient(circle at 50% 24%, #1d2648 0%, #0f121d 100%)',
    wallpaperPreset: 'aurora',
  },
  {
    id: 'scholar',
    emoji: '👨‍🏫',
    label: 'Изумруд',
    accent: '#49b583',
    outgoingBg: 'linear-gradient(135deg, #296952 0%, #1d4c3b 100%)',
    incomingBg: '#17231f',
    cardBg: 'radial-gradient(circle at 50% 24%, #153429 0%, #0d1613 100%)',
    wallpaperPreset: 'emerald',
  },
  {
    id: 'tulip',
    emoji: '🌷',
    label: 'Роза',
    accent: '#e2786a',
    outgoingBg: 'linear-gradient(135deg, #88433e 0%, #5f2d38 100%)',
    incomingBg: '#24191c',
    cardBg: 'radial-gradient(circle at 50% 24%, #3a1d21 0%, #130e10 100%)',
    wallpaperPreset: 'sunset',
  },
  {
    id: 'violet',
    emoji: '💜',
    label: 'Аметист',
    accent: '#a66de8',
    outgoingBg: 'linear-gradient(135deg, #683b98 0%, #482970 100%)',
    incomingBg: '#201929',
    cardBg: 'radial-gradient(circle at 50% 24%, #2e1b46 0%, #110d18 100%)',
    wallpaperPreset: 'amethyst',
  },
  {
    id: 'pine',
    emoji: '🎄',
    label: 'Золото',
    accent: '#c9944c',
    outgoingBg: 'linear-gradient(135deg, #7c582b 0%, #51391c 100%)',
    incomingBg: '#1c1e19',
    cardBg: 'radial-gradient(circle at 50% 24%, #2f2716 0%, #0f120e 100%)',
    wallpaperPreset: 'emerald',
  },
];

const BUILTIN_WALLPAPER_TILES: { id: string; label: string; previewCss: string }[] = [
  {
    id: 'obsidian',
    label: 'OLED Тёмный',
    previewCss: 'radial-gradient(circle at 50% 35%, #161b24 0%, #090b0f 65%, #050608 100%)',
  },
  {
    id: 'midnight',
    label: 'Полночь',
    previewCss: 'linear-gradient(160deg, #10253b 0%, #0a1524 55%, #060a10 100%)',
  },
  {
    id: 'aurora',
    label: 'Северное сияние',
    previewCss: 'linear-gradient(155deg, #1b284d 0%, #14363d 52%, #091019 100%)',
  },
  {
    id: 'amethyst',
    label: 'Фиолетовый вечер',
    previewCss: 'linear-gradient(155deg, #321b47 0%, #1c1430 58%, #0b0912 100%)',
  },
  {
    id: 'emerald',
    label: 'Тёмный лес',
    previewCss: 'linear-gradient(155deg, #133329 0%, #0d211b 58%, #070e0c 100%)',
  },
  {
    id: 'sunset',
    label: 'Тёплый закат',
    previewCss: 'linear-gradient(155deg, #3c1f24 0%, #24151c 58%, #0d090c 100%)',
  },
];

export function readPerChatThemes(): Record<string, string> {
  try {
    const raw = localStorage.getItem(CHAT_THEMES_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, string>) : {};
  } catch {
    return {};
  }
}

export function savePerChatTheme(chatId: number, themeId: string | null): Record<string, string> {
  const map = readPerChatThemes();
  const key = String(chatId);
  if (!themeId || themeId === 'none') {
    delete map[key];
  } else {
    map[key] = themeId;
  }
  try {
    localStorage.setItem(CHAT_THEMES_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore
  }
  return map;
}

export function readPerChatWallpapers(): Record<string, PerChatWallpaperOverride> {
  try {
    const raw = localStorage.getItem(CHAT_WALLPAPERS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object'
      ? (parsed as Record<string, PerChatWallpaperOverride>)
      : {};
  } catch {
    return {};
  }
}

export function savePerChatWallpaper(
  chatId: number,
  override: PerChatWallpaperOverride | null
): Record<string, PerChatWallpaperOverride> {
  const map = readPerChatWallpapers();
  const key = String(chatId);
  if (!override) {
    delete map[key];
  } else {
    map[key] = override;
  }
  try {
    localStorage.setItem(CHAT_WALLPAPERS_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore
  }
  return map;
}

interface ChatThemeWallpaperDrawerProps {
  isOpen: boolean;
  chatId: number;
  chatTitle: string;
  apiClient: MirageApiClient | null;
  activeThemeId: string;
  activeWallpaperPreset: string;
  activeCustomWallpaperUrl: string | null;
  hasPerChatWallpaper: boolean;
  onSelectTheme: (themeId: string) => void;
  onSelectWallpaper: (
    preset: string,
    customUrl: string | null,
    scope: 'chat' | 'global'
  ) => void;
  onResetChatWallpaper?: () => void;
  onClose: () => void;
}

export const ChatThemeWallpaperDrawer: React.FC<ChatThemeWallpaperDrawerProps> = ({
  isOpen,
  chatTitle,
  apiClient,
  activeThemeId,
  activeWallpaperPreset,
  activeCustomWallpaperUrl,
  hasPerChatWallpaper,
  onSelectTheme,
  onSelectWallpaper,
  onResetChatWallpaper,
  onClose,
}) => {
  const { showToast } = useToast();
  const [wallpaperModalOpen, setWallpaperModalOpen] = useState(false);
  const [wallpapers, setWallpapers] = useState<WallpaperItem[]>([]);
  const [uploading, setUploading] = useState(false);
  const [scope, setScope] = useState<'chat' | 'global'>('chat');
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const galleryScrollRef = useRef<HTMLDivElement | null>(null);
  const themeStripRef = useRef<HTMLDivElement | null>(null);
  useHorizontalDragScroll(themeStripRef, isOpen);
  const drawerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setWallpaperModalOpen(false);
      return;
    }
    if (!apiClient) return;
    apiClient
      .listWallpapers()
      .then(setWallpapers)
      .catch(() => {});
  }, [isOpen, apiClient]);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (wallpaperModalOpen) {
          setWallpaperModalOpen(false);
        } else {
          onClose();
        }
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [isOpen, wallpaperModalOpen, onClose]);

  if (!isOpen) return null;

  const handleUploadFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file || !apiClient || uploading) return;
    setUploading(true);
    try {
      const uploaded = await apiClient.uploadWallpaper(file);
      setWallpapers((prev) => [uploaded, ...prev.filter((w) => w.id !== uploaded.id)]);
      onSelectWallpaper('custom', uploaded.url, scope);
      showToast(
        scope === 'chat' ? `Обои установлены для «${chatTitle}»` : 'Обои установлены для всех чатов',
        'success'
      );
    } catch {
      showToast('Не удалось загрузить изображение обоев', 'danger');
    } finally {
      setUploading(false);
    }
  };

  const handleDeleteWallpaper = async (e: React.MouseEvent, item: WallpaperItem) => {
    e.stopPropagation();
    if (!apiClient) return;
    try {
      await apiClient.deleteWallpaper(item.id);
      setWallpapers((prev) => prev.filter((w) => w.id !== item.id));
      if (activeCustomWallpaperUrl === item.url) {
        onSelectWallpaper('obsidian', null, scope);
      }
    } catch {
      showToast('Не удалось удалить обои', 'danger');
    }
  };

  return (
    <>
      {/* Bottom Drawer: "Выбрать тему" */}
      <div
        className="td-theme-drawer-scrim"
        onClick={() => {
          if (!wallpaperModalOpen) onClose();
        }}
      >
        <div
          ref={drawerRef}
          className="td-theme-drawer"
          role="dialog"
          aria-label="Выбрать тему"
          onClick={(e) => e.stopPropagation()}
        >
          <div className="td-theme-drawer-header">
            <span className="td-theme-drawer-title">Выбрать тему</span>
            <button
              type="button"
              className="td-theme-drawer-close"
              onClick={onClose}
              aria-label="Закрыть"
            >
              <IconClose size={16} />
            </button>
          </div>

          <div
            ref={themeStripRef}
            className="td-theme-cards-strip td-drag-scroll-strip"
          >
            {CHAT_THEME_PRESETS.map((t) => {
              const isSelected =
                t.id === 'none' ? !activeThemeId || activeThemeId === 'none' : activeThemeId === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  className={`td-theme-mini-card ${isSelected ? 'active' : ''}`}
                  style={{ background: t.cardBg }}
                  onClick={() => onSelectTheme(t.id)}
                  title={t.label}
                >
                  {t.id === 'none' ? (
                    <div className="td-theme-none-mark">
                      <IconClose size={24} />
                    </div>
                  ) : (
                    <>
                      <span
                        className="td-theme-mini-bub out"
                        style={{ background: t.outgoingBg }}
                      />
                      <span
                        className="td-theme-mini-bub inc"
                        style={{ background: t.incomingBg }}
                      />
                      <span className="td-theme-mini-emoji">
                        <AppleEmoji emoji={t.emoji} size={22} />
                      </span>
                    </>
                  )}
                </button>
              );
            })}
          </div>

          <div className="td-theme-drawer-footer">
            <button
              type="button"
              className="td-theme-change-wp-btn"
              onClick={() => setWallpaperModalOpen(true)}
            >
              Изменить обои
            </button>
          </div>
        </div>
      </div>

      {/* Centered Gallery Modal: "Выбрать обои" */}
      {wallpaperModalOpen && (
        <div
          className="ios-modal-backdrop td-wp-modal-backdrop"
          onClick={() => setWallpaperModalOpen(false)}
        >
          <div
            className="td-wp-picker-modal"
            role="dialog"
            aria-modal="true"
            aria-label="Выбрать обои"
            onClick={(e) => e.stopPropagation()}
          >
            <input
              ref={fileInputRef}
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif"
              style={{ display: 'none' }}
              onChange={(e) => void handleUploadFile(e)}
            />

            <div className="td-wp-picker-header">
              <span className="td-wp-picker-title">Выбрать обои</span>
              <button
                type="button"
                className="td-theme-drawer-close"
                onClick={() => setWallpaperModalOpen(false)}
                aria-label="Закрыть выбор обоев"
              >
                <IconClose size={16} />
              </button>
            </div>

            <div className="td-wp-scope-row">
              <button
                type="button"
                className={`td-wp-scope-pill ${scope === 'chat' ? 'active' : ''}`}
                onClick={() => setScope('chat')}
              >
                Только этот чат
              </button>
              <button
                type="button"
                className={`td-wp-scope-pill ${scope === 'global' ? 'active' : ''}`}
                onClick={() => setScope('global')}
              >
                Все чаты
              </button>
              <button
                type="button"
                className="td-wp-upload-inline-btn"
                disabled={uploading}
                onClick={() => fileInputRef.current?.click()}
              >
                <IconPlus size={13} />
                <span>{uploading ? 'Загрузка...' : 'Из файла'}</span>
              </button>
            </div>

            <div className="tg-scroll-shell" style={{ flex: 1, minHeight: 0 }}>
              <div ref={galleryScrollRef} className="ios-scroll td-wp-grid-scroll">
                <div className="td-wp-grid-3">
                  {/* Tile 0: Upload custom image from PC */}
                  <button
                    type="button"
                    className="td-wp-tile td-wp-upload-tile"
                    disabled={uploading}
                    onClick={() => fileInputRef.current?.click()}
                  >
                    <IconPlus size={22} />
                    <span>{uploading ? 'Загрузка...' : 'Загрузить фото'}</span>
                  </button>

                  {/* User-uploaded custom wallpapers */}
                  {wallpapers.map((wp) => {
                    const isCurrent =
                      activeWallpaperPreset === 'custom' && activeCustomWallpaperUrl === wp.url;
                    return (
                      <div
                        key={wp.id}
                        role="button"
                        tabIndex={0}
                        className={`td-wp-tile ${isCurrent ? 'selected' : ''}`}
                        onClick={() => onSelectWallpaper('custom', wp.url, scope)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' || e.key === ' ') {
                            e.preventDefault();
                            onSelectWallpaper('custom', wp.url, scope);
                          }
                        }}
                      >
                        <CachedImg src={wp.url} alt={wp.name} className="td-wp-tile-img" />
                        <button
                          type="button"
                          className="td-wp-tile-del"
                          title="Удалить обои"
                          onClick={(e) => void handleDeleteWallpaper(e, wp)}
                        >
                          <IconTrash size={12} />
                        </button>
                        {isCurrent && (
                          <span className="td-wp-check-badge">
                            <IconCheck size={13} />
                          </span>
                        )}
                      </div>
                    );
                  })}

                  {/* Built-in dark atmospheric wallpapers */}
                  {BUILTIN_WALLPAPER_TILES.map((preset) => {
                    const isCurrent =
                      activeWallpaperPreset === preset.id && !activeCustomWallpaperUrl;
                    return (
                      <button
                        key={preset.id}
                        type="button"
                        className={`td-wp-tile ${isCurrent ? 'selected' : ''}`}
                        style={{ background: preset.previewCss }}
                        onClick={() => onSelectWallpaper(preset.id, null, scope)}
                        title={preset.label}
                      >
                        <span className="td-wp-preset-caption">{preset.label}</span>
                        {isCurrent && (
                          <span className="td-wp-check-badge">
                            <IconCheck size={13} />
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              </div>
              <CustomScrollbar
                scrollRef={galleryScrollRef}
                variant="list"
                contentVersion={wallpapers.length}
              />
            </div>

            <div className="td-wp-picker-footer">
              {hasPerChatWallpaper && onResetChatWallpaper && (
                <button
                  type="button"
                  className="td-wp-footer-btn subtle"
                  onClick={() => {
                    onResetChatWallpaper();
                    showToast('Возвращены общие обои приложения', 'info');
                  }}
                >
                  Сбросить для чата
                </button>
              )}
              <button
                type="button"
                className="td-wp-footer-btn primary"
                onClick={() => setWallpaperModalOpen(false)}
              >
                Закрыть
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
};
