import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  acquireMediaUrl,
  getCachedMediaUrlSync,
  isMediaNegativeCached,
  subscribeMediaNegativeCacheClear,
} from '../api/mediaCache';
import { isFastScrolling, subscribeScrollSettle } from '../utils/scrollActivity';

export interface UseCachedMediaOptions {
  negativeOn404?: boolean;
  retryTick?: number;
  enabled?: boolean;
}

export function useCachedMediaUrl(
  src?: string | null,
  options: UseCachedMediaOptions = {}
): {
  resolvedUrl: string | null;
  pending: boolean;
  errored: boolean;
  retry: () => void;
} {
  const { negativeOn404 = false, retryTick = 0, enabled = true } = options;
  const [localTick, setLocalTick] = useState(0);
  const [negClearTick, setNegClearTick] = useState(0);

  const [resolvedUrl, setResolvedUrl] = useState<string | null>(() =>
    enabled && src ? getCachedMediaUrlSync(src) : null
  );
  const [pending, setPending] = useState<boolean>(() => {
    if (!enabled || !src) return false;
    if (getCachedMediaUrlSync(src)) return false;
    if (negativeOn404 && isMediaNegativeCached(src)) return false;
    return true;
  });
  const [errored, setErrored] = useState<boolean>(() => {
    if (!enabled || !src) return false;
    if (getCachedMediaUrlSync(src)) return false;
    return Boolean(negativeOn404 && isMediaNegativeCached(src));
  });
  const erroredRef = useRef(errored);
  erroredRef.current = errored;

  useEffect(() => {
    return subscribeMediaNegativeCacheClear(() => {
      if (erroredRef.current) {
        setNegClearTick((t) => t + 1);
      }
    });
  }, []);

  useEffect(() => {
    if (!enabled || !src) {
      setResolvedUrl(null);
      setPending(false);
      setErrored(false);
      return;
    }

    const syncHit = getCachedMediaUrlSync(src);
    if (syncHit) {
      setResolvedUrl(syncHit);
      setPending(false);
      setErrored(false);
      return;
    }

    // Only explicit per-image retry (localTick > 0) forces bypass of caches;
    // global retryTick / negClearTick re-tries previously failed images while keeping cache & coalescing intact!
    const force = localTick > 0;
    if (!force && negativeOn404 && isMediaNegativeCached(src)) {
      setResolvedUrl(null);
      setPending(false);
      setErrored(true);
      return;
    }

    let cancelled = false;
    const ac = new AbortController();
    let unsubScroll: (() => void) | null = null;
    setPending(true);
    setErrored(false);

    const startAcquire = () => {
      if (cancelled) return;
      acquireMediaUrl(src, { force, negativeOn404, signal: ac.signal })
        .then((url) => {
          if (cancelled) return;
          if (url) {
            setResolvedUrl(url);
            setErrored(false);
          } else {
            setResolvedUrl(null);
            setErrored(true);
          }
          setPending(false);
        })
        .catch(() => {
          if (cancelled) return;
          setResolvedUrl(null);
          setErrored(true);
          setPending(false);
        });
    };

    if (!force && isFastScrolling()) {
      unsubScroll = subscribeScrollSettle(() => {
        unsubScroll = null;
        startAcquire();
      });
    } else {
      startAcquire();
    }

    return () => {
      cancelled = true;
      unsubScroll?.();
      ac.abort();
    };
  }, [src, enabled, negativeOn404, retryTick, localTick, negClearTick]);

  const retry = useCallback(() => {
    setLocalTick((t) => t + 1);
  }, []);

  return { resolvedUrl, pending, errored, retry };
}

export interface CachedImgProps
  extends Omit<React.ImgHTMLAttributes<HTMLImageElement>, 'src'> {
  src?: string | null;
  negativeOn404?: boolean;
  retryTick?: number;
  placeholder?: React.ReactNode;
  onResolveError?: () => void;
  onResolveLoad?: () => void;
}

export const CachedImg: React.FC<CachedImgProps> = React.memo(({
  src,
  negativeOn404 = false,
  retryTick = 0,
  placeholder = null,
  onResolveError,
  onResolveLoad,
  onLoad,
  onError,
  alt = '',
  ...rest
}) => {
  const { resolvedUrl, errored } = useCachedMediaUrl(src, { negativeOn404, retryTick });

  useEffect(() => {
    if (errored) {
      onResolveError?.();
    }
  }, [errored, onResolveError]);

  if (!resolvedUrl) return <>{placeholder}</>;

  return (
    <img
      decoding={rest.decoding ?? 'async'}
      {...rest}
      src={resolvedUrl}
      alt={alt}
      onLoad={(e) => {
        onResolveLoad?.();
        onLoad?.(e);
      }}
      onError={(e) => {
        onResolveError?.();
        onError?.(e);
      }}
    />
  );
});
