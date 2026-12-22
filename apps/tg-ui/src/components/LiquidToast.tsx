import React, { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { IconCheck, IconClose, IconSparkles } from './Icons';

export interface ToastItem {
  id: number;
  message: string;
  tone?: 'info' | 'success' | 'danger';
}

interface ToastCtxValue {
  showToast: (message: string, tone?: 'info' | 'success' | 'danger') => void;
}

const ToastContext = createContext<ToastCtxValue>({ showToast: () => {} });

export const useToast = () => useContext(ToastContext);

export const ToastProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const timersRef = useRef<Map<number, number>>(new Map());
  const seqRef = useRef(0);

  useEffect(() => {
    const map = timersRef.current;
    return () => {
      for (const tid of map.values()) {
        window.clearTimeout(tid);
      }
      map.clear();
    };
  }, []);

  const showToast = useCallback((message: string, tone: 'info' | 'success' | 'danger' = 'info') => {
    const id = Date.now() * 1000 + ((++seqRef.current) % 1000);
    setToasts((prev) => [...prev.slice(-2), { id, message, tone }]);
    const tid = window.setTimeout(() => {
      timersRef.current.delete(id);
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 3200);
    timersRef.current.set(id, tid);
  }, []);

  return (
    <ToastContext.Provider value={{ showToast }}>
      {children}
      {toasts.length > 0 && (
        <div className="ios-toast-stack" role="status" aria-live="polite">
          {toasts.map((t) => (
            <div key={t.id} className={`ios-toast-pill ${t.tone ?? 'info'}`}>
              <span className="ios-toast-icon">
                {t.tone === 'success' ? (
                  <IconCheck size={14} />
                ) : t.tone === 'danger' ? (
                  <IconClose size={14} />
                ) : (
                  <IconSparkles size={14} />
                )}
              </span>
              <span>{t.message}</span>
            </div>
          ))}
        </div>
      )}
    </ToastContext.Provider>
  );
};
