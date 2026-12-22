import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Avatar } from './Avatar';

export const GlassSwitch: React.FC<{
  checked: boolean;
  onChange: (next: boolean) => void;
  ariaLabel?: string;
  disabled?: boolean;
}> = ({ checked, onChange, ariaLabel, disabled = false }) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-label={ariaLabel}
    disabled={disabled}
    className={`lg-switch ${checked ? 'checked' : ''}`}
    onClick={(e) => {
      e.stopPropagation();
      if (!disabled) {
        onChange(!checked);
      }
    }}
    style={{ opacity: disabled ? 0.45 : 1, cursor: disabled ? 'not-allowed' : 'pointer' }}
  >
    <div className="lg-switch-thumb" />
  </button>
);

export const GlassSlider: React.FC<{
  value: number;
  min: number;
  max: number;
  step?: number;
  labels?: string[];
  onChange: (value: number) => void;
  onCommit?: (value: number) => void;
}> = ({ value, min, max, step = 1, labels, onChange, onCommit }) => (
  <div className="lg-slider-wrap">
    {labels && labels.length > 0 && (
      <div className="lg-slider-labels">
        {labels.map((l) => (
          <span key={l}>{l}</span>
        ))}
      </div>
    )}
    <input
      type="range"
      className="lg-slider"
      min={min}
      max={max}
      step={step}
      value={value}
      onChange={(e) => onChange(Number(e.target.value))}
      onPointerUp={(e) => onCommit?.(Number(e.currentTarget.value))}
      onKeyUp={(e) => onCommit?.(Number(e.currentTarget.value))}
      onBlur={(e) => onCommit?.(Number(e.currentTarget.value))}
    />
  </div>
);

export interface DockTabItem {
  id: 'contacts' | 'calls' | 'chats' | 'settings';
  label: string;
  icon: React.ReactNode;
  badge?: string | number;
}

export const FloatingLiquidDock: React.FC<{
  tabs: DockTabItem[];
  activeId: DockTabItem['id'];
  onSelect: (id: DockTabItem['id']) => void;
}> = ({ tabs, activeId, onSelect }) => {
  const dockRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [lens, setLens] = useState({ left: 4, width: 72 });
  const [stretching, setStretching] = useState(false);

  const measure = () => {
    const activeBtn = btnRefs.current[activeId];
    if (activeBtn) {
      setLens({ left: activeBtn.offsetLeft, width: activeBtn.offsetWidth });
    }
  };

  useLayoutEffect(measure, [activeId, tabs.length]);
  useEffect(() => {
    const ro = dockRef.current ? new ResizeObserver(measure) : null;
    if (dockRef.current && ro) ro.observe(dockRef.current);
    window.addEventListener('resize', measure);
    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', measure);
    };
  }, [activeId]);

  const stretchTimerRef = useRef<number | null>(null);
  useEffect(() => {
    return () => {
      if (stretchTimerRef.current !== null) window.clearTimeout(stretchTimerRef.current);
    };
  }, []);

  const handleSelect = (id: DockTabItem['id']) => {
    if (id !== activeId) {
      setStretching(true);
      if (stretchTimerRef.current !== null) window.clearTimeout(stretchTimerRef.current);
      stretchTimerRef.current = window.setTimeout(() => {
        stretchTimerRef.current = null;
        setStretching(false);
      }, 260);
    }
    onSelect(id);
  };

  return (
    <div className="ios-floating-dock-wrap">
      <div className="ios-floating-dock" ref={dockRef} role="tablist" aria-label="Разделы">
        <div
          className={`ios-dock-lens ${stretching ? 'stretching' : ''}`}
          style={{ width: lens.width, transform: `translateX(${lens.left}px)` }}
        />
        {tabs.map((tab) => (
          <button
            key={tab.id}
            ref={(el) => {
              btnRefs.current[tab.id] = el;
            }}
            type="button"
            role="tab"
            aria-selected={activeId === tab.id}
            className={`ios-dock-tab ${activeId === tab.id ? 'active' : ''}`}
            onClick={() => handleSelect(tab.id)}
          >
            {tab.badge !== undefined && tab.badge !== 0 && tab.badge !== '' && (
              <span className="ios-dock-badge">{tab.badge}</span>
            )}
            <span className="ios-dock-icon">{tab.icon}</span>
            <span>{tab.label}</span>
          </button>
        ))}
      </div>
    </div>
  );
};

export const ProfileAuraAvatar: React.FC<{
  src?: string | null;
  fallback: string;
  idSeed?: number;
  refreshKey?: number | string;
}> = ({ src, fallback, idSeed = 7, refreshKey = 0 }) => {
  return (
    <div className="ios-aura-stage">
      <div className="ios-aura-glow" aria-hidden="true" />
      <Avatar
        src={src}
        idSeed={idSeed}
        title={fallback}
        size={92}
        refreshKey={refreshKey}
        className="ios-aura-avatar-frame"
      />
    </div>
  );
};
