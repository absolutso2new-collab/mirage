import React, { useEffect, useRef, useState } from 'react';
import { GlassSwitch } from './LiquidPrimitives';
import { useI18n } from '../utils/i18n';
import { IconClose, IconFile, IconImage, IconPlus, IconSend } from './Icons';

export interface MediaSendModalProps {
  files: File[];
  compress: boolean;
  onToggleCompress: (next: boolean) => void;
  caption: string;
  onCaptionChange: (value: string) => void;
  onAddFiles: (extra: File[]) => void;
  onRemoveFile: (index: number) => void;
  onCancel: () => void;
  onSend: () => void;
  isSending?: boolean;
}

function isPreviewableImage(file: File): boolean {
  return file.type.startsWith('image/') && !file.type.includes('gif');
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const MediaSendModal: React.FC<MediaSendModalProps> = ({
  files,
  compress,
  onToggleCompress,
  caption,
  onCaptionChange,
  onAddFiles,
  onRemoveFile,
  onCancel,
  onSend,
  isSending = false,
}) => {
  const { t } = useI18n();
  const addInputRef = useRef<HTMLInputElement | null>(null);
  const urlMapRef = useRef<Map<File, string>>(new Map());
  const [previews, setPreviews] = useState<Array<{ file: File; url: string | null }>>([]);

  useEffect(() => {
    const currentSet = new Set(files);
    for (const [f, url] of urlMapRef.current.entries()) {
      if (!currentSet.has(f)) {
        URL.revokeObjectURL(url);
        urlMapRef.current.delete(f);
      }
    }

    const nextPreviews = files.map((file) => {
      if (!isPreviewableImage(file)) {
        return { file, url: null };
      }
      let url = urlMapRef.current.get(file);
      if (!url) {
        url = URL.createObjectURL(file);
        urlMapRef.current.set(file, url);
      }
      return { file, url };
    });
    setPreviews(nextPreviews);
  }, [files]);

  useEffect(() => {
    const mapSnapshot = urlMapRef.current;
    return () => {
      for (const url of mapSnapshot.values()) {
        URL.revokeObjectURL(url);
      }
      mapSnapshot.clear();
    };
  }, []);

  useEffect(() => {
    if (files.length === 0) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (!isSending) onCancel();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [files.length, isSending, onCancel]);

  if (files.length === 0) return null;

  const hasAnyImage = files.some(isPreviewableImage);
  const imageItems = previews.filter((p) => p.url !== null);
  const docItems = previews.filter((p) => p.url === null);

  return (
    <div className="ios-modal-backdrop" onClick={() => { if (!isSending) onCancel(); }}>
      <div
        className="ios-modal-card"
        role="dialog"
        aria-modal="true"
        aria-label={t('media_send_title')}
        style={{ maxWidth: 480 }}
        onClick={(e) => e.stopPropagation()}
      >
        <input
          ref={addInputRef}
          type="file"
          multiple
          style={{ display: 'none' }}
          onChange={(e) => {
            const picked = e.target.files ? Array.from(e.target.files) : [];
            if (picked.length > 0) onAddFiles(picked);
            e.target.value = '';
          }}
        />

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <IconImage size={18} />
            <span style={{ fontSize: 16, fontWeight: 700 }}>
              {hasAnyImage && docItems.length === 0
                ? files.length > 1
                  ? `Отправить фото (${files.length})`
                  : 'Отправить фото'
                : files.length > 1
                  ? `Отправить файлы (${files.length})`
                  : 'Отправить файл'}
            </span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <button
              type="button"
              className="ios-btn-ghost"
              style={{ height: 30, padding: '0 10px', fontSize: 12 }}
              disabled={isSending}
              onClick={() => addInputRef.current?.click()}
            >
              <IconPlus size={14} />
              <span>Добавить</span>
            </button>
            <button
              type="button"
              className="ios-composer-action"
              disabled={isSending}
              onClick={() => { if (!isSending) onCancel(); }}
              aria-label="Закрыть"
            >
              <IconClose size={16} />
            </button>
          </div>
        </div>

        <div className="ios-scroll" style={{ maxHeight: 310, display: 'flex', flexDirection: 'column', gap: 10 }}>
          {imageItems.length === 1 && docItems.length === 0 && (
            <div className="ios-media-preview-hero">
              <img src={imageItems[0].url!} alt={imageItems[0].file.name} decoding="async" />
            </div>
          )}

          {(imageItems.length > 1 || (imageItems.length > 0 && docItems.length > 0)) && (
            <div className="ios-media-preview-grid">
              {imageItems.map(({ file, url }) => {
                const origIndex = files.indexOf(file);
                return (
                  <div key={`${file.name}_${origIndex}`} className="ios-media-preview-tile">
                    <img src={url!} alt={file.name} decoding="async" />
                    <button
                      type="button"
                      className="ios-media-preview-remove"
                      onClick={() => onRemoveFile(origIndex)}
                      aria-label="Удалить файл"
                    >
                      <IconClose size={12} />
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {docItems.map(({ file }) => {
            const origIndex = files.indexOf(file);
            return (
              <div
                key={`${file.name}_${origIndex}`}
                className="ios-group-card"
                style={{
                  padding: '10px 12px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 10,
                  flexShrink: 0,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                  <span className="ios-media-doc-icon">
                    <IconFile size={18} />
                  </span>
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: 13.5,
                        fontWeight: 600,
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {file.name}
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                      {formatBytes(file.size)}
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  className="ios-composer-action"
                  onClick={() => onRemoveFile(origIndex)}
                  aria-label="Удалить файл"
                >
                  <IconClose size={14} />
                </button>
              </div>
            );
          })}
        </div>

        {hasAnyImage && (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 13 }}>
            <span>Сжать изображения</span>
            <GlassSwitch checked={compress} onChange={onToggleCompress} ariaLabel="Сжать изображения" />
          </div>
        )}

        <input
          type="text"
          className="ios-input"
          autoFocus
          placeholder={t('media_send_caption')}
          aria-label={t('media_send_caption')}
          value={caption}
          onChange={(e) => onCaptionChange(e.target.value)}
          onKeyDown={(e) => {
            if (isSending) return;
            if (e.key === 'Enter' && !e.nativeEvent.isComposing && e.keyCode !== 229) {
              e.preventDefault();
              onSend();
            } else if (e.key === 'Escape') {
              e.preventDefault();
              onCancel();
            }
          }}
        />

        <div style={{ display: 'flex', gap: 8 }}>
          <button type="button" className="ios-btn-ghost" onClick={onCancel} disabled={isSending}>
            Отмена
          </button>
          <button
            type="button"
            className="ios-btn-primary"
            style={{ flex: 1 }}
            disabled={isSending}
            onClick={onSend}
          >
            <IconSend size={15} />
            <span>
              {isSending
                ? 'Отправка...'
                : files.length > 1
                  ? `Отправить (${files.length})`
                  : 'Отправить'}
            </span>
          </button>
        </div>
      </div>
    </div>
  );
};
