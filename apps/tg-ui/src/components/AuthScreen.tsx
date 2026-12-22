import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import QRCode from 'qrcode';
import { MirageApiClient, MirageApiError } from '../api/mirageClient';
import { AuthFlowResult } from '../types/mirage';
import { openExternalUrl } from '../utils/openExternal';
import { useI18n } from '../utils/i18n';
import {
  IconCheck,
  IconChevronDown,
  IconChevronUp,
  IconEye,
  IconEyeOff,
  IconLock,
  IconPhone,
  IconQr,
  IconRefresh,
  IconSettings,
  IconShield,
} from './Icons';

interface AuthScreenProps {
  apiClient: MirageApiClient;
  hasApiCredentials: boolean;
  initialProxyUrl?: string | null;
  onAuthorized: () => void | Promise<void>;
}

type AuthTab = 'qr' | 'phone';
type AuthStage = 'main' | 'code' | 'password';

const COUNTRY_CODES: ReadonlyArray<{ code: string; label: string }> = [
  { code: '+7', label: '+7 (RU/KZ)' },
  { code: '+380', label: '+380 (UA)' },
  { code: '+375', label: '+375 (BY)' },
  { code: '+1', label: '+1 (US/CA)' },
  { code: '+49', label: '+49 (DE)' },
  { code: '+44', label: '+44 (UK)' },
  { code: '+374', label: '+374 (AM)' },
  { code: '+995', label: '+995 (GE)' },
  { code: '+998', label: '+998 (UZ)' },
  { code: '+996', label: '+996 (KG)' },
  { code: '+994', label: '+994 (AZ)' },
  { code: '+373', label: '+373 (MD)' },
  { code: '+48', label: '+48 (PL)' },
  { code: '+90', label: '+90 (TR)' },
  { code: '+971', label: '+971 (AE)' },
  { code: '', label: 'Свой' },
];

export const AuthScreen: React.FC<AuthScreenProps> = ({
  apiClient,
  hasApiCredentials: initialHasApiCredentials,
  initialProxyUrl = '',
  onAuthorized,
}) => {
  const { t } = useI18n();
  const [hasCreds, setHasCreds] = useState(initialHasApiCredentials);
  const [showSettings, setShowSettings] = useState(!initialHasApiCredentials);
  const [guideOpen, setGuideOpen] = useState(!initialHasApiCredentials);
  const [tab, setTab] = useState<AuthTab>('qr');
  const [stage, setStage] = useState<AuthStage>('main');

  // API & Proxy settings
  const [apiIdInput, setApiIdInput] = useState('');
  const [apiHashInput, setApiHashInput] = useState('');
  const [showApiHash, setShowApiHash] = useState(false);
  const [proxyInput, setProxyInput] = useState(initialProxyUrl || '');
  const [savingConfig, setSavingConfig] = useState(false);

  // QR Login
  const [qrUrl, setQrUrl] = useState<string | null>(null);
  const [qrExpiresInSec, setQrExpiresInSec] = useState<number | null>(null);
  const [qrLoading, setQrLoading] = useState(false);

  // Phone + Code + 2FA
  const [countryCode, setCountryCode] = useState('+7');
  const [phoneInput, setPhoneInput] = useState('');
  const [sentPhoneDisplay, setSentPhoneDisplay] = useState('');
  const [codeInput, setCodeInput] = useState('');
  const [resendCooldownSec, setResendCooldownSec] = useState(0);
  const [floodWaitSec, setFloodWaitSec] = useState(0);
  const [passwordInput, setPasswordInput] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [passwordHint, setPasswordHint] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [statusNote, setStatusNote] = useState<string | null>(null);

  const pollTimerRef = useRef<number | null>(null);
  const pollInFlightRef = useRef(false);

  useEffect(() => {
    setHasCreds(initialHasApiCredentials);
    if (!initialHasApiCredentials) {
      setShowSettings(true);
      setGuideOpen(true);
    }
  }, [initialHasApiCredentials]);

  const stopPolling = useCallback(() => {
    if (pollTimerRef.current !== null) {
      window.clearInterval(pollTimerRef.current);
      pollTimerRef.current = null;
    }
  }, []);

  useEffect(() => {
    void apiClient
      .getAuthState()
      .then((st) => {
        setHasCreds(st.has_api_credentials);
        if (st.proxy_url) {
          setProxyInput((prev) => prev || st.proxy_url || '');
        }
        if (!st.has_api_credentials) {
          setShowSettings(true);
        }
      })
      .catch(() => {});
  }, [apiClient]);

  // Countdown timers for resend cooldown & FLOOD_WAIT_X
  useEffect(() => {
    if (resendCooldownSec <= 0 && floodWaitSec <= 0) return;
    const id = window.setInterval(() => {
      setResendCooldownSec((s) => (s > 0 ? s - 1 : 0));
      setFloodWaitSec((s) => (s > 0 ? s - 1 : 0));
    }, 1000);
    return () => window.clearInterval(id);
  }, [resendCooldownSec > 0, floodWaitSec > 0]);

  const applyApiError = useCallback((err: unknown, fallback: string) => {
    if (err instanceof MirageApiError) {
      if (err.code === 'FLOOD_WAIT' && err.waitSeconds && err.waitSeconds > 0) {
        setFloodWaitSec(err.waitSeconds);
      }
      if (err.code === 'PHONE_CODE_EXPIRED') {
        setStage('main');
        setCodeInput('');
      }
      setErrorMsg(err.message);
      return;
    }
    setErrorMsg(err instanceof Error ? err.message : fallback);
  }, []);

  const handleFlowResult = useCallback(
    async (res: AuthFlowResult) => {
      if (res.error) {
        setErrorMsg(res.error);
      }
      if (res.state === 'authorized') {
        stopPolling();
        setStatusNote('Вход выполнен! Загрузка чатов...');
        await onAuthorized();
        return;
      }
      if (res.state === 'password_required') {
        stopPolling();
        setPasswordHint(res.hint ?? null);
        setStage('password');
        return;
      }
      if (res.state === 'code_sent') {
        stopPolling();
        setResendCooldownSec(60);
        setStage('code');
        return;
      }
      if (res.state === 'qr_ready' && res.qr_url) {
        setQrUrl(res.qr_url);
        const relSec =
          typeof res.expires_in_sec === 'number' && res.expires_in_sec > 0
            ? res.expires_in_sec
            : 25;
        setQrExpiresInSec(relSec);
      }
    },
    [onAuthorized, stopPolling]
  );

  const startQr = useCallback(async () => {
    if (!hasCreds) return;
    setQrLoading(true);
    setErrorMsg(null);
    try {
      const res = await apiClient.startQrLogin();
      await handleFlowResult(res);
    } catch (e) {
      applyApiError(e, 'Не удалось получить QR-код');
    } finally {
      setQrLoading(false);
    }
  }, [apiClient, applyApiError, handleFlowResult, hasCreds]);

  // Pure SVG QR path computed directly from QRCode.create modules (zero PNG, zero dangerouslySetInnerHTML)
  const qrSvgSpec = useMemo(() => {
    if (!qrUrl) return null;
    try {
      const qr = QRCode.create(qrUrl, { errorCorrectionLevel: 'M' });
      const size = qr.modules.size;
      const parts: string[] = [];
      for (let r = 0; r < size; r++) {
        for (let c = 0; c < size; c++) {
          if (qr.modules.get(r, c)) {
            parts.push(`M${c + 2},${r + 2}h1v1h-1z`);
          }
        }
      }
      return { viewBox: `0 0 ${size + 4} ${size + 4}`, d: parts.join('') };
    } catch {
      return null;
    }
  }, [qrUrl]);

  // Auto-start & poll QR when QR tab is active
  useEffect(() => {
    if (!hasCreds || tab !== 'qr' || stage !== 'main' || showSettings) {
      stopPolling();
      return;
    }
    let stopped = { value: false };
    pollInFlightRef.current = true;
    void startQr().finally(() => {
      pollInFlightRef.current = false;
    });
    pollTimerRef.current = window.setInterval(() => {
      if (stopped.value || pollInFlightRef.current) return;
      pollInFlightRef.current = true;
      void apiClient
        .pollQrLogin()
        .then((res) => {
          if (res.state === 'error' && res.error && /API_ID_INVALID|API_ID_PUBLISHED_FLOOD/i.test(res.error)) {
            stopped.value = true;
            stopPolling();
          }
          void handleFlowResult(res);
        })
        .catch(() => {})
        .finally(() => {
          pollInFlightRef.current = false;
        });
    }, 2000);
    return () => {
      stopped.value = true;
      pollInFlightRef.current = false;
      stopPolling();
    };
  }, [hasCreds, tab, stage, showSettings, startQr, apiClient, handleFlowResult, stopPolling]);

  // Auto-refresh expired QR using relative server TTL and strict stage/settings guard
  useEffect(() => {
    if (!hasCreds || !qrExpiresInSec || tab !== 'qr' || stage !== 'main' || showSettings) return;
    const delayMs = Math.max(5000, (qrExpiresInSec - 2) * 1000);
    const timer = window.setTimeout(() => {
      void startQr();
    }, delayMs);
    return () => window.clearTimeout(timer);
  }, [hasCreds, qrExpiresInSec, tab, stage, showSettings, startQr]);

  const handleSaveConfig = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    setStatusNote(null);

    const trimmedId = apiIdInput.trim();
    const trimmedHash = apiHashInput.trim();

    if (!hasCreds && (!trimmedId || !trimmedHash)) {
      setErrorMsg('Введите API ID и 32-символьный API Hash с my.telegram.org');
      return;
    }

    let parsedId: number | undefined;
    if (trimmedId) {
      if (!/^\d+$/.test(trimmedId)) {
        setErrorMsg('API ID должен содержать только цифры');
        return;
      }
      const num = Number(trimmedId);
      if (!Number.isInteger(num) || num < 1 || num > 2147483647) {
        setErrorMsg('API ID должен быть положительным 32-битным числом (1..2147483647)');
        return;
      }
      parsedId = num;
    }

    if (trimmedHash && !/^[0-9a-fA-F]{32}$/.test(trimmedHash)) {
      setErrorMsg('API Hash должен состоять ровно из 32 hex-символов (0-9, a-f)');
      return;
    }

    setSavingConfig(true);
    try {
      const res = await apiClient.saveAuthConfig({
        ...(parsedId ? { api_id: parsedId } : {}),
        ...(trimmedHash ? { api_hash: trimmedHash } : {}),
        proxy_url: proxyInput.trim(),
      });
      setHasCreds(res.has_api_credentials);
      if (res.has_api_credentials) {
        setShowSettings(false);
        setStatusNote(t('auth_keys_saved'));
        if (res.has_session && res.needs_auth === false) {
          await onAuthorized();
        }
      } else {
        setErrorMsg('Укажите TG_API_ID и TG_API_HASH с my.telegram.org');
      }
    } catch (err) {
      applyApiError(err, 'Ошибка сохранения настроек');
    } finally {
      setSavingConfig(false);
    }
  };

  const buildFullPhone = (): string => {
    const raw = phoneInput.trim();
    if (!raw) return '';
    if (raw.startsWith('+') || !countryCode) {
      return raw.replace(/[\s()-]+/g, '');
    }
    const digits = raw.replace(/\D+/g, '');
    return `${countryCode}${digits}`;
  };

  const requestPhoneCodeNow = async (fullPhone: string) => {
    setSubmitting(true);
    setErrorMsg(null);
    try {
      const res = await apiClient.requestPhoneCode(fullPhone);
      setSentPhoneDisplay(fullPhone);
      await handleFlowResult(res);
    } catch (err) {
      applyApiError(err, 'Ошибка отправки кода');
    } finally {
      setSubmitting(false);
    }
  };

  const handleSendPhoneCode = async (e: React.FormEvent) => {
    e.preventDefault();
    if (floodWaitSec > 0) return;
    const fullPhone = buildFullPhone();
    if (!fullPhone) return;
    await requestPhoneCodeNow(fullPhone);
  };

  const handleVerifyCode = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!codeInput.trim() || floodWaitSec > 0) return;
    setSubmitting(true);
    setErrorMsg(null);
    try {
      const res = await apiClient.verifyPhoneCode(codeInput.trim());
      await handleFlowResult(res);
    } catch (err) {
      applyApiError(err, 'Неверный код');
    } finally {
      setSubmitting(false);
    }
  };

  const handleVerifyPassword = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!passwordInput || floodWaitSec > 0) return;
    setSubmitting(true);
    setErrorMsg(null);
    try {
      const res = await apiClient.verifyAuthPassword(passwordInput);
      await handleFlowResult(res);
    } catch (err) {
      applyApiError(err, 'Неверный облачный пароль');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="td-auth-screen">
      <div className="td-auth-card">
        <div className="td-auth-top-bar">
          <div className="td-auth-brand">
            <div className="td-auth-logo">M</div>
            <div>
              <div className="td-auth-title">{t('auth_title')}</div>
              <div className="td-auth-sub">Telegram MTProto</div>
            </div>
          </div>
          <button
            type="button"
            className={`td-auth-settings-btn ${showSettings ? 'active' : ''}`}
            onClick={() => {
              setErrorMsg(null);
              setShowSettings((v) => !v);
            }}
            title={t('auth_settings_btn')}
          >
            <IconSettings size={15} />
            <span>{hasCreds ? 'Сменить API-ключи' : t('settings')}</span>
          </button>
        </div>

        {showSettings ? (
          <form className="td-auth-form" onSubmit={(e) => void handleSaveConfig(e)}>
            <div className="td-auth-hint">
              Для работы клиента требуются ваши личные ключи API с{' '}
              <button
                type="button"
                className="td-export-inline-link"
                onClick={() => void openExternalUrl('https://my.telegram.org')}
              >
                my.telegram.org
              </button>{' '}
              и, при необходимости, SOCKS5 / HTTP прокси. Ключи шифруются через Windows DPAPI и
              хранятся только локально.
            </div>

            <div className="td-auth-guide">
              <button
                type="button"
                className="td-auth-guide-toggle"
                onClick={() => setGuideOpen((v) => !v)}
              >
                <span>Как получить API ID и API Hash?</span>
                {guideOpen ? <IconChevronUp size={15} /> : <IconChevronDown size={15} />}
              </button>
              {guideOpen && (
                <ol className="td-auth-guide-steps">
                  <li>
                    Откройте{' '}
                    <button
                      type="button"
                      className="td-export-inline-link"
                      onClick={() => void openExternalUrl('https://my.telegram.org')}
                    >
                      my.telegram.org
                    </button>{' '}
                    и войдите по своему номеру телефона.
                  </li>
                  <li>Перейдите в раздел «API development tools».</li>
                  <li>Создайте приложение (достаточно указать название и платформу Desktop).</li>
                  <li>Скопируйте числовой App api_id и 32-символьный App api_hash ниже.</li>
                </ol>
              )}
            </div>

            <label className="td-auth-field">
              <span>API ID (TG_API_ID)</span>
              <input
                type="text"
                inputMode="numeric"
                className="ios-input"
                placeholder={hasCreds ? 'Сохранён (оставьте пустым чтобы не менять)' : 'Например: 12345678'}
                value={apiIdInput}
                onChange={(e) => setApiIdInput(e.target.value)}
              />
            </label>
            <label className="td-auth-field">
              <span>API Hash (TG_API_HASH)</span>
              <div className="td-auth-pass-wrap">
                <input
                  type={showApiHash ? 'text' : 'password'}
                  className="ios-input"
                  placeholder={hasCreds ? 'Сохранён (32 hex-символа)' : '32-символьный hex api_hash'}
                  value={apiHashInput}
                  onChange={(e) => setApiHashInput(e.target.value)}
                />
                <button
                  type="button"
                  className="td-auth-pass-toggle"
                  onClick={() => setShowApiHash((v) => !v)}
                  aria-label={showApiHash ? 'Скрыть API Hash' : 'Показать API Hash'}
                >
                  {showApiHash ? <IconEyeOff size={15} /> : <IconEye size={15} />}
                </button>
              </div>
            </label>
            <label className="td-auth-field">
              <span>Прокси (TG_PROXY_URL, необязательно)</span>
              <input
                type="text"
                className="ios-input"
                placeholder="socks5://127.0.0.1:1080 или http://127.0.0.1:8080"
                value={proxyInput}
                onChange={(e) => setProxyInput(e.target.value)}
              />
            </label>
            <div className="td-auth-actions">
              {hasCreds && (
                <button
                  type="button"
                  className="ios-btn-ghost"
                  onClick={() => setShowSettings(false)}
                >
                  {t('auth_back_btn')}
                </button>
              )}
              <button type="submit" className="ios-btn-primary" disabled={savingConfig}>
                <IconCheck size={15} />
                <span>{savingConfig ? 'Сохранение...' : 'Сохранить'}</span>
              </button>
            </div>
          </form>
        ) : stage === 'password' ? (
          <form className="td-auth-form" onSubmit={(e) => void handleVerifyPassword(e)}>
            <div className="td-auth-2fa-head">
              <IconLock size={28} />
              <div>
                <div className="td-auth-step-title">{t('auth_2fa_title')}</div>
                <div className="td-auth-hint">
                  Аккаунт защищён облачным паролем.
                  {passwordHint ? ` Подсказка: ${passwordHint}` : ''}
                </div>
              </div>
            </div>
            <label className="td-auth-field">
              <span>Пароль</span>
              <div className="td-auth-pass-wrap">
                <input
                  type={showPassword ? 'text' : 'password'}
                  className="ios-input"
                  autoFocus
                  placeholder="Введите пароль двухфакторной защиты"
                  value={passwordInput}
                  onChange={(e) => setPasswordInput(e.target.value)}
                />
                <button
                  type="button"
                  className="td-auth-pass-toggle"
                  onClick={() => setShowPassword((v) => !v)}
                  aria-label={showPassword ? 'Скрыть пароль' : 'Показать пароль'}
                >
                  {showPassword ? <IconEyeOff size={15} /> : <IconEye size={15} />}
                </button>
              </div>
            </label>
            <div className="td-auth-actions">
              <button
                type="button"
                className="ios-btn-ghost"
                onClick={() => {
                  setStage('main');
                  setPasswordInput('');
                  setErrorMsg(null);
                }}
              >
                Отмена
              </button>
              <button
                type="submit"
                className="ios-btn-primary"
                disabled={submitting || floodWaitSec > 0}
              >
                <IconShield size={15} />
                <span>
                  {floodWaitSec > 0
                    ? `Ждите ${floodWaitSec}с`
                    : submitting
                      ? t('lock_checking')
                      : t('auth_2fa_submit')}
                </span>
              </button>
            </div>
          </form>
        ) : stage === 'code' ? (
          <form className="td-auth-form" onSubmit={(e) => void handleVerifyCode(e)}>
            <div className="td-auth-step-title">Введите код из Telegram</div>
            <div className="td-auth-hint">
              Код подтверждения отправлен в приложение Telegram или по SMS на номер{' '}
              <b>{sentPhoneDisplay || buildFullPhone()}</b>.
            </div>
            <label className="td-auth-field">
              <span>Код подтверждения</span>
              <input
                type="text"
                inputMode="numeric"
                className="ios-input"
                autoFocus
                placeholder="12345"
                value={codeInput}
                onChange={(e) => setCodeInput(e.target.value)}
              />
            </label>
            <div className="td-auth-actions">
              <button
                type="button"
                className="ios-btn-ghost"
                onClick={() => {
                  setStage('main');
                  setCodeInput('');
                  setErrorMsg(null);
                }}
              >
                Изменить номер
              </button>
              <button
                type="button"
                className="ios-btn-ghost"
                disabled={submitting || resendCooldownSec > 0 || floodWaitSec > 0}
                onClick={() => void requestPhoneCodeNow(sentPhoneDisplay || buildFullPhone())}
              >
                {resendCooldownSec > 0
                  ? `Повтор через ${resendCooldownSec}с`
                  : 'Отправить повторно'}
              </button>
              <button
                type="submit"
                className="ios-btn-primary"
                disabled={submitting || floodWaitSec > 0}
              >
                <span>
                  {floodWaitSec > 0
                    ? `Ждите ${floodWaitSec}с`
                    : submitting
                      ? 'Вход...'
                      : 'Подтвердить'}
                </span>
              </button>
            </div>
          </form>
        ) : (
          <>
            <div className="td-auth-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={tab === 'qr'}
                className={`td-auth-tab ${tab === 'qr' ? 'active' : ''}`}
                onClick={() => {
                  setTab('qr');
                  setErrorMsg(null);
                }}
              >
                <IconQr size={15} />
                <span>{t('auth_qr_tab')}</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={tab === 'phone'}
                className={`td-auth-tab ${tab === 'phone' ? 'active' : ''}`}
                onClick={() => {
                  setTab('phone');
                  setErrorMsg(null);
                }}
              >
                <IconPhone size={15} />
                <span>{t('auth_phone_tab')}</span>
              </button>
            </div>

            {tab === 'qr' ? (
              <div className="td-auth-qr-pane">
                <div className="td-auth-qr-box">
                  {qrSvgSpec ? (
                    <svg
                      viewBox={qrSvgSpec.viewBox}
                      width={230}
                      height={230}
                      role="img"
                      aria-label="Telegram QR"
                      shapeRendering="crispEdges"
                    >
                      <rect width="100%" height="100%" fill="#ffffff" />
                      <path d={qrSvgSpec.d} fill="#0d1117" />
                    </svg>
                  ) : (
                    <div className="td-auth-qr-loading">
                      {qrLoading ? 'Генерация QR-кода...' : 'Ожидание QR...'}
                    </div>
                  )}
                </div>
                <div className="td-auth-qr-steps">
                  <div className="td-auth-step-title">Сканируйте с телефона</div>
                  <ol>
                    <li>Откройте Telegram на телефоне</li>
                    <li>Перейдите в Настройки → Устройства → Подключить устройство</li>
                    <li>Наведите камеру на этот QR-код</li>
                  </ol>
                  <button
                    type="button"
                    className="ios-btn-ghost"
                    onClick={() => void startQr()}
                    disabled={qrLoading || floodWaitSec > 0}
                  >
                    <IconRefresh size={14} />
                    <span>
                      {floodWaitSec > 0 ? `Ждите ${floodWaitSec}с` : t('auth_refresh_qr')}
                    </span>
                  </button>
                </div>
              </div>
            ) : (
              <form className="td-auth-form" onSubmit={(e) => void handleSendPhoneCode(e)}>
                <div className="td-auth-hint">
                  Выберите код страны и введите номер телефона, привязанный к аккаунту Telegram.
                </div>
                <div className="td-auth-field">
                  <span>Номер телефона</span>
                  <div className="td-auth-phone-row">
                    <select
                      className="ios-input td-auth-country-select"
                      value={countryCode}
                      onChange={(e) => setCountryCode(e.target.value)}
                      aria-label="Код страны"
                    >
                      {COUNTRY_CODES.map((c) => (
                        <option key={c.label} value={c.code}>
                          {c.label}
                        </option>
                      ))}
                    </select>
                    <input
                      type="tel"
                      className="ios-input td-auth-phone-input"
                      autoFocus
                      placeholder={countryCode ? '999 000 00 00' : '+7 999 000 00 00'}
                      value={phoneInput}
                      onChange={(e) => setPhoneInput(e.target.value)}
                    />
                  </div>
                </div>
                <div className="td-auth-actions">
                  <button
                    type="submit"
                    className="ios-btn-primary"
                    disabled={submitting || floodWaitSec > 0}
                  >
                    <span>
                      {floodWaitSec > 0
                        ? `Ждите ${floodWaitSec}с`
                        : submitting
                          ? t('stg_loading')
                          : t('auth_send_code')}
                    </span>
                  </button>
                </div>
              </form>
            )}
          </>
        )}

        {errorMsg && (
          <div className="td-auth-error">
            {errorMsg}
            {floodWaitSec > 0 ? ` (осталось ${floodWaitSec} сек.)` : ''}
          </div>
        )}
        {statusNote && !errorMsg && <div className="td-auth-ok">{statusNote}</div>}
      </div>
    </div>
  );
};
