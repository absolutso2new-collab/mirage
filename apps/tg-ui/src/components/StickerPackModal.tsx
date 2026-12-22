import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { MirageApiClient } from '../api/mirageClient';
import { StickerItem, StickerSetDetailsResponse } from '../types/mirage';
import { CustomScrollbar } from './CustomScrollbar';
import { StickerPlayer } from './StickerPlayer';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { IconClose, IconCopy } from './Icons';
import { useToast } from './LiquidToast';

export interface StickerPackModalProps {
  target: {
    documentId: string;
    chatId?: number | null;
    messageId?: number | null;
    emoji?: string;
  } | null;
  apiClient: MirageApiClient | null;
  onClose: () => void;
  onSendSticker?: (sticker: StickerItem) => void;
  onPackMembershipChanged?: () => void;
}

export const StickerPackModal: React.FC<StickerPackModalProps> = ({
  target,
  apiClient,
  onClose,
  onSendSticker,
  onPackMembershipChanged,
}) => {
  const { showToast } = useToast();
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [details, setDetails] = useState<StickerSetDetailsResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  // Native <dialog closedby="any"> with showModal() + backdrop fallback for light-dismiss
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (target) {
      if (!dialog.open) {
        try {
          dialog.showModal();
        } catch {
          // fallback if already open
        }
      }
    } else if (dialog.open) {
      dialog.close();
    }
  }, [target]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog || !target) return;

    const handleClose = () => onClose();
    dialog.addEventListener('close', handleClose);

    // Fallback for engines without native closedby="any"
    const supportsClosedBy = 'closedBy' in HTMLDialogElement.prototype;
    const handleBackdropClick = (event: MouseEvent) => {
      if (supportsClosedBy || event.target !== dialog) return;
      const rect = dialog.getBoundingClientRect();
      const inside =
        rect.top <= event.clientY &&
        event.clientY <= rect.top + rect.height &&
        rect.left <= event.clientX &&
        event.clientX <= rect.left + rect.width;
      if (!inside) {
        dialog.close();
      }
    };
    dialog.addEventListener('click', handleBackdropClick);

    return () => {
      dialog.removeEventListener('close', handleClose);
      dialog.removeEventListener('click', handleBackdropClick);
    };
  }, [target, onClose]);

  useEffect(() => {
    if (!target || !apiClient) {
      setDetails(null);
      setError(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    setDetails(null);

    apiClient
      .getStickerSetByDoc(target.documentId, target.chatId, target.messageId)
      .then((res) => {
        if (!cancelled) setDetails(res);
      })
      .catch(() => {
        if (!cancelled) setError('Не удалось загрузить набор стикеров');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [target?.documentId, target?.chatId, target?.messageId, apiClient]);

  const stickerRows = useMemo(() => {
    const list = details?.stickers || [];
    const rows: StickerItem[][] = [];
    for (let i = 0; i < list.length; i += 4) {
      rows.push(list.slice(i, i + 4));
    }
    return rows;
  }, [details?.stickers]);

  const packVirtualizer = useVirtualizer({
    count: target && !loading && !error ? stickerRows.length : 0,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 82,
    overscan: 3,
  });

  if (!target) return null;

  const handleToggleInstall = async () => {
    if (!apiClient || !details || submitting) return;
    setSubmitting(true);
    try {
      const res = details.installed
        ? await apiClient.uninstallStickerSet(details.id_str || details.id, details.access_hash_str || details.access_hash, details.short_name)
        : await apiClient.installStickerSet(details.id_str || details.id, details.access_hash_str || details.access_hash, details.short_name);
      setDetails((prev) => (prev ? { ...prev, installed: res.installed } : prev));
      onPackMembershipChanged?.();
      showToast(
        res.installed
          ? `Набор «${details.title}» добавлен`
          : `Набор «${details.title}» удалён`,
        'success'
      );
    } catch {
      showToast('Не удалось обновить набор стикеров', 'danger');
    } finally {
      setSubmitting(false);
    }
  };

  const handleCopyLink = async () => {
    if (!details?.short_name) return;
    const url = `https://t.me/addstickers/${details.short_name}`;
    try {
      await navigator.clipboard.writeText(url);
      showToast('Ссылка на набор скопирована', 'success');
    } catch {
      showToast('Не удалось скопировать ссылку', 'danger');
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="td-sticker-pack-dialog"
      {...({ closedby: 'any' } as Record<string, string>)}
      aria-labelledby="td-sticker-pack-title"
    >
      <div className="td-sticker-pack-header">
        <h3 id="td-sticker-pack-title" className="td-sticker-pack-title">
          {details ? renderTextWithAppleEmojis(details.title, 18, 'sp_title') : 'Набор стикеров'}
        </h3>
        <div className="td-sticker-pack-header-actions">
          {details?.short_name && (
            <button
              type="button"
              className="td-tool-ico-btn"
              onClick={() => void handleCopyLink()}
              title="Копировать ссылку на набор"
              aria-label="Копировать ссылку на набор"
            >
              <IconCopy size={16} />
            </button>
          )}
          <button
            type="button"
            className="td-tool-ico-btn"
            onClick={() => dialogRef.current?.close()}
            aria-label="Закрыть"
          >
            <IconClose size={17} />
          </button>
        </div>
      </div>

      <div className="tg-scroll-shell td-sticker-pack-body-shell">
        <div ref={scrollRef} className="ios-scroll td-sticker-pack-body">
          {loading ? (
            <div className="td-sticker-pack-state">Загрузка набора...</div>
          ) : error ? (
            <div className="td-sticker-pack-state">{error}</div>
          ) : details && stickerRows.length > 0 ? (
            <div
              style={{
                height: packVirtualizer.getTotalSize(),
                position: 'relative',
                width: '100%',
              }}
            >
              {packVirtualizer.getVirtualItems().map((vi) => {
                const row = stickerRows[vi.index] || [];
                return (
                  <div
                    key={`sp_row_${vi.index}`}
                    className="td-sticker-pack-grid"
                    style={{
                      position: 'absolute',
                      top: 0,
                      left: 0,
                      width: '100%',
                      transform: `translateY(${vi.start}px)`,
                    }}
                  >
                    {row.map((st) => {
                      const docRef = st.document_id_str || st.document_id;
                      const thumbSrc = apiClient
                        ? st.preview_url
                          ? apiClient.resolveResourceUrl(st.preview_url)
                          : apiClient.getDocumentThumbUrl(docRef)
                        : null;
                      const fullSrc = apiClient
                        ? st.full_url
                          ? apiClient.resolveResourceUrl(st.full_url)
                          : apiClient.getDocumentUrl(docRef)
                        : null;
                      const isVideo = st.format === 'webm';
                      return (
                        <button
                          key={docRef}
                          type="button"
                          className="td-sticker-pack-cell"
                          title={st.emoji}
                          onClick={() => {
                            if (onSendSticker) {
                              onSendSticker(st);
                              dialogRef.current?.close();
                            }
                          }}
                        >
                          <StickerPlayer
                            src={isVideo ? (thumbSrc || fullSrc) : fullSrc}
                            fallbackSrc={isVideo ? fullSrc : thumbSrc}
                            format="auto"
                            emoji={st.emoji}
                            size={66}
                            lazy
                            playMode="once"
                          />
                        </button>
                      );
                    })}
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="td-sticker-pack-state">В наборе нет стикеров</div>
          )}
        </div>
        <CustomScrollbar
          scrollRef={scrollRef}
          variant="list"
          contentVersion={`sp_${details?.id_str ?? 'none'}_${details?.stickers.length ?? 0}`}
        />
      </div>

      {details && (
        <div className="td-sticker-pack-footer">
          <button
            type="button"
            disabled={submitting}
            className={`td-sticker-pack-action-btn ${details.installed ? 'is-installed' : 'is-install'}`}
            onClick={() => void handleToggleInstall()}
          >
            <span>
              {submitting
                ? 'Сохранение...'
                : details.installed
                  ? details.is_emoji
                    ? 'Удалить эмодзи'
                    : 'Удалить стикеры'
                  : details.is_emoji
                    ? 'Добавить эмодзи'
                    : 'Добавить стикеры'}
            </span>
            <span className="td-sticker-pack-count-pill">{details.count || details.stickers.length}</span>
          </button>
        </div>
      )}
    </dialog>
  );
};
