import React, { useEffect, useMemo, useState } from 'react';
import { createPortal } from 'react-dom';
import { MirageApiClient } from '../api/mirageClient';
import { PremiumSubscriptionOption } from '../types/mirage';
import { useToast } from './LiquidToast';
import { openExternalUrl } from '../utils/openExternal';
import { getCurrentUiLocale } from '../utils/i18n';
import {
  IconBroadcast,
  IconChevronLeft,
  IconClock,
  IconClose,
  IconFile,
  IconPalette,
  IconPremiumBadge,
  IconShield,
  IconSparkles,
} from './Icons';

export interface PremiumPromoModalProps {
  isOpen: boolean;
  initialStep?: 'feature' | 'plans';
  apiClient: MirageApiClient | null;
  onClose: () => void;
  onOpenChat?: (chatId: number) => void;
}

function formatPlanLabel(months: number): string {
  if (months === 24) return 'На 2 года';
  if (months === 12) return 'Ежегодно';
  if (months === 6) return 'На 6 месяцев';
  if (months === 3) return 'На 3 месяца';
  if (months === 1) return 'Ежемесячно';
  return `На ${months} мес.`;
}

function formatCurrencyAmount(minorUnits: number, currency: string): string {
  const code = (currency || 'RUB').toUpperCase();
  const divisor = code === 'JPY' || code === 'KRW' ? 1 : 100;
  const val = minorUnits / divisor;
  try {
    return new Intl.NumberFormat(getCurrentUiLocale(), {
      style: 'currency',
      currency: code,
      minimumFractionDigits: Number.isInteger(val) ? 0 : 2,
      maximumFractionDigits: 2,
    }).format(val);
  } catch {
    return `${val.toFixed(2)} ${code}`;
  }
}

const PREMIUM_PERKS: ReadonlyArray<{
  id: string;
  title: string;
  desc: string;
  color: string;
  icon: 'stories' | 'storage' | 'limits' | 'business' | 'presence' | 'colors' | 'noads';
}> = [
  {
    id: 'stories',
    title: 'Истории',
    desc: 'Публикация без лимитов, приоритетный показ, режим инкогнито и сохранение истории.',
    color: '#ff9500',
    icon: 'stories',
  },
  {
    id: 'storage',
    title: 'Безлимитное хранилище',
    desc: 'Загрузка файлов размером до 4 ГБ, объём облачного хранилища не ограничен.',
    color: '#af52de',
    icon: 'storage',
  },
  {
    id: 'limits',
    title: 'Удвоенные лимиты',
    desc: 'До 1000 каналов, 30 папок, 10 закреплённых чатов, 20 публичных ссылок и многое другое.',
    color: '#5856d6',
    icon: 'limits',
  },
  {
    id: 'business',
    title: 'Telegram для бизнеса',
    desc: 'Дополнительные возможности для владельцев бизнеса, включая адрес, часы и быстрые ответы.',
    color: '#ff6b35',
    icon: 'business',
  },
  {
    id: 'presence',
    title: 'Время захода',
    desc: 'Просмотр времени захода и прочтения даже при скрытии своих.',
    color: '#ff3b30',
    icon: 'presence',
  },
  {
    id: 'colors',
    title: 'Цвета имени и профиля',
    desc: 'Выбор персонального цвета, фонового эмодзи и оформления ответов на сообщения.',
    color: '#34c759',
    icon: 'colors',
  },
  {
    id: 'noads',
    title: 'Отключение рекламы',
    desc: 'Скрытие рекламных сообщений в публичных каналах.',
    color: '#007aff',
    icon: 'noads',
  },
];

function renderPerkIcon(icon: (typeof PREMIUM_PERKS)[number]['icon']): React.ReactNode {
  switch (icon) {
    case 'stories':
      return <IconSparkles size={15} />;
    case 'storage':
      return <IconFile size={15} />;
    case 'limits':
      return <IconBroadcast size={15} />;
    case 'business':
      return <IconPremiumBadge size={15} />;
    case 'presence':
      return <IconClock size={15} />;
    case 'colors':
      return <IconPalette size={15} />;
    case 'noads':
      return <IconShield size={15} />;
  }
}

export const PremiumPromoModal: React.FC<PremiumPromoModalProps> = ({
  isOpen,
  initialStep = 'feature',
  apiClient,
  onClose,
  onOpenChat,
}) => {
  const { showToast } = useToast();
  const [step, setStep] = useState<'feature' | 'plans'>(initialStep);
  const [loadingPlans, setLoadingPlans] = useState(false);
  const [options, setOptions] = useState<PremiumSubscriptionOption[]>([]);
  const [selectedMonths, setSelectedMonths] = useState<number | null>(null);
  const [openingBot, setOpeningBot] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setStep(initialStep);
  }, [isOpen, initialStep]);

  useEffect(() => {
    if (!isOpen || step !== 'plans' || !apiClient) return;
    let cancelled = false;
    setLoadingPlans(true);
    apiClient
      .getPremiumPromo()
      .then((res) => {
        if (cancelled) return;
        const sorted = [...(res.period_options || [])].sort((a, b) => b.months - a.months);
        setOptions(sorted);
        if (sorted.length > 0) {
          setSelectedMonths((cur) =>
            cur !== null && sorted.some((o) => o.months === cur) ? cur : sorted[0].months
          );
        }
      })
      .catch(() => {
        if (!cancelled) setOptions([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingPlans(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, step, apiClient]);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [isOpen, onClose]);

  const oneMonthOption = useMemo(
    () => options.find((o) => o.months === 1) ?? null,
    [options]
  );

  const selectedOption = useMemo(
    () => options.find((o) => o.months === selectedMonths) ?? options[0] ?? null,
    [options, selectedMonths]
  );

  if (!isOpen) return null;

  const handleSubscribe = async () => {
    const fallbackUrl = selectedOption?.bot_url || 'https://t.me/PremiumBot';
    if (!apiClient) {
      void openExternalUrl(fallbackUrl);
      return;
    }
    setOpeningBot(true);
    try {
      const res = await apiClient.openPremiumBot(selectedOption?.bot_url);
      onClose();
      onOpenChat?.(res.chat_id);
    } catch {
      showToast('Открываем @PremiumBot в браузере...', 'info');
      void openExternalUrl(fallbackUrl);
    } finally {
      setOpeningBot(false);
    }
  };

  const selectedPerMonthStr = selectedOption
    ? formatCurrencyAmount(selectedOption.amount / Math.max(1, selectedOption.months), selectedOption.currency)
    : null;

  return createPortal(
    <div
      className="td-profile-backdrop"
      style={{ zIndex: 360 }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className={`td-profile-modal td-premium-modal ${step === 'plans' ? 'is-plans' : 'is-feature'}`}
        role="dialog"
        aria-modal="true"
        aria-label={step === 'feature' ? 'Цвета имени и профиля' : 'Telegram Premium'}
        onClick={(e) => e.stopPropagation()}
      >
        {step === 'feature' ? (
          <>
            <div className="td-premium-feature-hero">
              <button
                type="button"
                className="td-tool-ico-btn td-premium-hero-close"
                onClick={onClose}
                aria-label="Закрыть"
              >
                <IconClose size={17} />
              </button>

              <div className="td-premium-phone-frame">
                <div className="td-premium-phone-header">Dragon Tales</div>
                <div className="td-premium-demo-card">
                  <div className="td-premium-demo-name">Марк</div>
                  <div className="td-premium-demo-quote">
                    <div className="td-premium-demo-quote-author">Анна</div>
                    <div className="td-premium-demo-quote-text">Какой стиль профиля выбрать?</div>
                  </div>
                  <div className="td-premium-demo-text">
                    С Telegram Premium можно выбрать цвет имени, обложку профиля и фоновый эмодзи ✨
                  </div>
                </div>
              </div>
            </div>

            <div className="td-premium-feature-body">
              <h3 className="td-premium-feature-title">Цвета имени и профиля</h3>
              <p className="td-premium-feature-desc">
                Выбор цвета и фонового эмодзи для Вашего профиля и ответов на Ваши сообщения.
              </p>

              <div className="td-premium-dots" aria-hidden="true">
                <span className="active" />
                <span />
              </div>

              <button
                type="button"
                className="td-premium-cta-btn"
                onClick={() => setStep('plans')}
              >
                О Telegram Premium
              </button>
            </div>
          </>
        ) : (
          <>
            <div className="td-editor-topbar">
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={() => {
                  if (initialStep === 'feature') setStep('feature');
                  else onClose();
                }}
                aria-label="Назад"
              >
                <IconChevronLeft size={17} />
              </button>
              <span className="td-profile-modal-title" style={{ flex: 1 }}>
                Telegram Premium
              </span>
              <button
                type="button"
                className="td-tool-ico-btn"
                onClick={onClose}
                aria-label="Закрыть"
              >
                <IconClose size={17} />
              </button>
            </div>

            <div className="td-premium-plans-scroll ios-scroll">
              <div className="td-premium-plans-hero">
                <div className="td-premium-star-emblem">
                  <IconPremiumBadge size={54} />
                </div>
                <h3 className="td-premium-plans-title">Telegram Premium</h3>
                <p className="td-premium-plans-sub">
                  Больше свободы и десятки эксклюзивных функций с подпиской Telegram Premium.
                </p>
              </div>

              <div className="td-premium-plans-list">
                {loadingPlans && options.length === 0 ? (
                  <div className="td-premium-plans-hint">Загрузка тарифов Telegram...</div>
                ) : options.length === 0 ? (
                  <div className="td-premium-plans-hint">
                    Актуальные тарифы и оплата доступны в официальном боте @PremiumBot.
                  </div>
                ) : (
                  options.map((opt) => {
                    const checked = selectedOption?.months === opt.months;
                    const perMonth = opt.amount / Math.max(1, opt.months);
                    const perMonthText = formatCurrencyAmount(perMonth, opt.currency);
                    const totalText = formatCurrencyAmount(opt.amount, opt.currency);
                    const discountPct =
                      oneMonthOption && opt.months > 1 && oneMonthOption.amount > 0
                        ? Math.round((1 - perMonth / oneMonthOption.amount) * 100)
                        : 0;

                    return (
                      <button
                        key={opt.months}
                        type="button"
                        className={`td-premium-plan-row ${checked ? 'checked' : ''}`}
                        onClick={() => setSelectedMonths(opt.months)}
                      >
                        <span className={`stg-radio ${checked ? 'checked' : ''}`}>
                          {checked && <span className="stg-radio-dot" />}
                        </span>
                        <div className="td-premium-plan-main">
                          <div className="td-premium-plan-top">
                            <span className="td-premium-plan-name">{formatPlanLabel(opt.months)}</span>
                            {discountPct >= 5 && (
                              <span className="td-premium-discount-badge">-{discountPct}%</span>
                            )}
                          </div>
                          {opt.months > 1 && (
                            <div className="td-premium-plan-total">{totalText}</div>
                          )}
                        </div>
                        <div className="td-premium-plan-price">{perMonthText} в месяц</div>
                      </button>
                    );
                  })
                )}
              </div>

              <div className="td-premium-perks">
                {PREMIUM_PERKS.map((perk) => (
                  <div key={perk.id} className="td-premium-perk-row">
                    <span className="td-premium-perk-ico" style={{ background: perk.color }}>
                      {renderPerkIcon(perk.icon)}
                    </span>
                    <div className="td-premium-perk-text">
                      <div className="td-premium-perk-title">{perk.title}</div>
                      <div className="td-premium-perk-desc">{perk.desc}</div>
                    </div>
                  </div>
                ))}
              </div>
            </div>

            <div className="td-color-footer">
              <button
                type="button"
                className="td-premium-cta-btn"
                disabled={openingBot}
                onClick={() => void handleSubscribe()}
              >
                {openingBot
                  ? 'Открытие @PremiumBot...'
                  : selectedPerMonthStr
                    ? `Подключить за ${selectedPerMonthStr} в месяц`
                    : 'Открыть @PremiumBot'}
              </button>
            </div>
          </>
        )}
      </div>
    </div>,
    document.body
  );
};
