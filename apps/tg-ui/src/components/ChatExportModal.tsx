import React, { useEffect, useState } from 'react';
import { ChatExportRequest, ChatExportResponse } from '../types/mirage';
import { MirageApiClient } from '../api/mirageClient';
import { revealPathInExplorer } from '../utils/openExternal';
import { IconCheck, IconClose } from './Icons';
import { useToast } from './LiquidToast';

interface ChatExportModalProps {
  isOpen: boolean;
  chatId: number;
  chatTitle: string;
  apiClient: MirageApiClient | null;
  onClose: () => void;
}

function formatExportBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const ChatExportModal: React.FC<ChatExportModalProps> = ({
  isOpen,
  chatId,
  chatTitle,
  apiClient,
  onClose,
}) => {
  const { showToast } = useToast();
  const [includePhotos, setIncludePhotos] = useState(true);
  const [includeVideos, setIncludeVideos] = useState(false);
  const [includeVoice, setIncludeVoice] = useState(false);
  const [includeRoundVideo, setIncludeRoundVideo] = useState(false);
  const [includeStickers, setIncludeStickers] = useState(false);
  const [includeGifs, setIncludeGifs] = useState(false);
  const [includeFiles, setIncludeFiles] = useState(false);
  const [maxSizeMb, setMaxSizeMb] = useState(8);
  const [format, setFormat] = useState<'html' | 'json' | 'both'>('html');
  const [exporting, setExporting] = useState(false);
  const [result, setResult] = useState<ChatExportResponse | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setExporting(false);
      setResult(null);
      return;
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !exporting) {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [isOpen, exporting, onClose]);

  if (!isOpen) return null;

  const cycleFormat = () => {
    setFormat((cur) => (cur === 'html' ? 'json' : cur === 'json' ? 'both' : 'html'));
  };

  const formatLabel =
    format === 'html' ? 'HTML' : format === 'json' ? 'JSON' : 'HTML + JSON';

  const handleRunExport = async () => {
    if (!apiClient || exporting) return;
    setExporting(true);
    setResult(null);
    try {
      const req: ChatExportRequest = {
        include_photos: includePhotos,
        include_videos: includeVideos,
        include_voice: includeVoice,
        include_round_videos: includeRoundVideo,
        include_stickers: includeStickers,
        include_gifs: includeGifs,
        include_files: includeFiles,
        max_size_mb: maxSizeMb,
        format,
        limit_messages: 50000,
      };
      const res = await apiClient.exportChatHistory(chatId, req);
      setResult(res);
      showToast(`Экспортировано сообщений: ${res.messages_exported}`, 'success');
    } catch (err) {
      showToast(
        err instanceof Error ? `Ошибка экспорта: ${err.message}` : 'Не удалось экспортировать чат',
        'danger'
      );
    } finally {
      setExporting(false);
    }
  };

  const toggleItems: {
    key: string;
    label: string;
    checked: boolean;
    onChange: (next: boolean) => void;
  }[] = [
    { key: 'photos', label: 'Фотографии', checked: includePhotos, onChange: setIncludePhotos },
    { key: 'videos', label: 'Видеозаписи', checked: includeVideos, onChange: setIncludeVideos },
    {
      key: 'voice',
      label: 'Голосовые сообщения',
      checked: includeVoice,
      onChange: setIncludeVoice,
    },
    {
      key: 'round',
      label: 'Видеосообщения',
      checked: includeRoundVideo,
      onChange: setIncludeRoundVideo,
    },
    { key: 'stickers', label: 'Стикеры', checked: includeStickers, onChange: setIncludeStickers },
    { key: 'gifs', label: 'GIF', checked: includeGifs, onChange: setIncludeGifs },
    { key: 'files', label: 'Файлы', checked: includeFiles, onChange: setIncludeFiles },
  ];

  return (
    <div
      className="ios-modal-backdrop td-export-backdrop"
      onClick={() => {
        if (!exporting) onClose();
      }}
    >
      <div
        className="td-export-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Настройки экспорта"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="td-export-header">
          <span className="td-export-title">Настройки экспорта</span>
          <button
            type="button"
            className="td-theme-drawer-close"
            disabled={exporting}
            onClick={onClose}
            aria-label="Закрыть"
          >
            <IconClose size={16} />
          </button>
        </div>

        {result ? (
          <div className="td-export-result-box">
            <div className="td-export-done-title">Экспорт «{chatTitle}» завершён</div>
            <div className="td-export-done-row">
              <span>Сообщений сохранено:</span>
              <strong>{result.messages_exported}</strong>
            </div>
            <div className="td-export-done-row">
              <span>Медиафайлов:</span>
              <strong>{result.media_files_exported}</strong>
            </div>
            <div className="td-export-done-row">
              <span>Общий размер:</span>
              <strong>{formatExportBytes(result.total_bytes)}</strong>
            </div>
            <div className="td-export-path-code" title={result.export_dir}>
              {result.export_dir}
            </div>

            <div className="td-export-actions">
              <button
                type="button"
                className="td-export-btn subtle"
                onClick={async () => {
                  const target = result.html_path || result.json_path || result.export_dir;
                  const opened = await revealPathInExplorer(target);
                  if (!opened) {
                    try {
                      await navigator.clipboard.writeText(result.export_dir);
                      showToast('Путь к папке экспорта скопирован', 'info');
                    } catch {
                      // ignore
                    }
                  }
                }}
              >
                Показать в папке
              </button>
              <button type="button" className="td-export-btn primary" onClick={onClose}>
                Готово
              </button>
            </div>
          </div>
        ) : (
          <>
            <div className="td-export-checklist">
              {toggleItems.map((item) => (
                <button
                  key={item.key}
                  type="button"
                  className="td-export-check-row"
                  disabled={exporting}
                  onClick={() => item.onChange(!item.checked)}
                >
                  <span className={`td-export-checkbox ${item.checked ? 'checked' : ''}`}>
                    {item.checked && <IconCheck size={13} />}
                  </span>
                  <span className="td-export-check-label">{item.label}</span>
                </button>
              ))}
            </div>

            <div className="td-export-slider-block">
              <div className="td-export-slider-top">
                <span>Ограничение по размеру: {maxSizeMb} MB</span>
              </div>
              <input
                type="range"
                min={1}
                max={256}
                step={1}
                value={maxSizeMb}
                disabled={exporting}
                onChange={(e) => setMaxSizeMb(Number(e.target.value))}
                className="td-export-range td-range-slider"
              />
            </div>

            <div className="td-export-meta-lines">
              <div>
                Формат:{' '}
                <button
                  type="button"
                  className="td-export-inline-link"
                  disabled={exporting}
                  onClick={cycleFormat}
                  title="Нажмите для смены формата (HTML / JSON / HTML + JSON)"
                >
                  {formatLabel}
                </button>
                , путь: Downloads\Mirage Desktop\...
              </div>
              <div>С первого сообщения до текущей даты.</div>
            </div>

            <div className="td-export-actions">
              <button
                type="button"
                className="td-export-btn subtle"
                disabled={exporting}
                onClick={onClose}
              >
                Отмена
              </button>
              <button
                type="button"
                className="td-export-btn primary"
                disabled={exporting}
                onClick={() => void handleRunExport()}
              >
                {exporting ? 'Экспорт...' : 'Экспортировать'}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
};
