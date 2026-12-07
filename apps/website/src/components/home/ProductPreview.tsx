import { useEffect, useRef, useState } from 'react';
import { ToggleGroup, ToggleGroupItem } from '../ui/toggle-group';

export interface ProductView {
  label: string;
  alt: string;
  caption: string;
  src: string;
}

export interface ProductPreviewCopy {
  title: string;
  selectorLabel: string;
  fullSizeLabel: string;
  fallbackLabel: string;
  pendingMessage: string;
  errorMessage: string;
  captureNote: string;
}

interface Props {
  views: ProductView[];
  copy: ProductPreviewCopy;
}

const PENDING_DELAY_MS = 150;

/**
 * Home-only React island for the product view selector.
 *
 * Contract: the visible view changes only after the requested image has
 * successfully loaded. A pending request never replaces the committed image;
 * reselecting the committed view cancels a pending request; a failed request
 * surfaces an accessible status message and keeps the last good view.
 *
 * The static markup ships the default image and the direct links. Until the
 * island hydrates (`data-enhanced` on the section) CSS hides the toggle group
 * and shows the fallback links, so no-JavaScript readers keep a usable path.
 */
export default function ProductPreview({ views, copy }: Props) {
  const [committed, setCommitted] = useState(0);
  const [pending, setPending] = useState<number | null>(null);
  const [failed, setFailed] = useState<number | null>(null);
  const [enhanced, setEnhanced] = useState(false);
  /*
   * A retry of the already-committed view changes no React state that the
   * `<img>` reads, so the element would keep its failed resource and never
   * re-request it. Bumping this token remounts the image for that one case,
   * which is what makes "press the failed item again" actually retry.
   */
  const [reloadToken, setReloadToken] = useState(0);
  const committedRef = useRef(0);
  const requestRef = useRef<{ cancel: () => void } | null>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);
  const fallbackRef = useRef<HTMLUListElement | null>(null);

  const view = views[committed];

  const cancelPending = () => {
    requestRef.current?.cancel();
    requestRef.current = null;
    setPending(null);
  };

  useEffect(() => {
    setEnhanced(true);
    const initial = new AbortController();
    const image = imageRef.current;
    const settle = () => {
      initial.abort();
      if (image && image.naturalWidth === 0) setFailed(0);
    };
    if (image) {
      image.addEventListener('load', settle, { signal: initial.signal });
      image.addEventListener('error', settle, { signal: initial.signal });
      if (image.complete) settle();
    }
    const pagehide = () => cancelPending();
    window.addEventListener('pagehide', pagehide);
    return () => {
      initial.abort();
      window.removeEventListener('pagehide', pagehide);
      cancelPending();
    };
    // Mount-only: the initial eager image is inspected exactly once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Hand focus to the active toggle when the failed-view fallback disappears.
  useEffect(() => {
    const fallback = fallbackRef.current;
    if (failed !== null || !fallback) return;
    if (!fallback.contains(document.activeElement)) return;
    document
      .querySelector<HTMLButtonElement>(`[data-product-view="${committedRef.current}"]`)
      ?.focus({ preventScroll: true });
  }, [failed]);

  const select = (index: number) => {
    cancelPending();
    if (index === committedRef.current && failed === null) return;

    const request = new AbortController();
    const preview = new Image();
    let settled = false;
    const timer = window.setTimeout(() => setPending(index), PENDING_DELAY_MS);

    const finish = () => {
      if (settled) return false;
      settled = true;
      window.clearTimeout(timer);
      request.abort();
      requestRef.current = null;
      return true;
    };

    requestRef.current = {
      cancel: () => {
        if (finish()) setPending(null);
      },
    };

    const commit = () => {
      if (!finish()) return;
      setPending(null);
      /*
       * Retrying the view whose resource actually failed: the `<img>` still
       * holds that failed resource and its `src` does not change, so remount it
       * to re-request. Committing any other view updates `src` and reloads on
       * its own.
       */
      if (index === committedRef.current && failed === index) {
        setReloadToken((token) => token + 1);
      }
      committedRef.current = index;
      setCommitted(index);
      setFailed(null);
    };
    const fail = () => {
      if (!finish()) return;
      setPending(null);
      setFailed(index);
    };

    preview.addEventListener('load', commit, { signal: request.signal });
    preview.addEventListener('error', fail, { signal: request.signal });
    preview.src = views[index].src;
    if (preview.complete && preview.naturalWidth > 0) commit();
  };

  const showFallback = failed !== null;
  const statusMessage =
    pending !== null ? copy.pendingMessage : failed !== null ? copy.errorMessage : '';
  /*
   * A view that failed to load is not selected: there is no preview behind it.
   * Keeping `value` empty in that case matches the communicated state and lets
   * the reader re-press the item to retry it.
   */
  const selectedValue = failed === committed ? [] : [String(committed)];

  return (
    <section
      id="product"
      className="product-showcase"
      aria-labelledby="product-title"
      data-home-section="product"
      data-product-showcase=""
      data-enhanced={enhanced ? '' : undefined}
      data-fallback={showFallback ? '' : undefined}
    >
      <div className="product-showcase__head">
        <h2 id="product-title">{copy.title}</h2>
        <div className="product-showcase__controls">
          <ToggleGroup
            aria-label={copy.selectorLabel}
            value={selectedValue}
            onValueChange={(next) => {
              if (next.length === 0) {
                /*
                 * Single-select semantics: a view is always chosen. Base UI
                 * reports an empty value when the pressed item is pressed
                 * again; that is a re-affirmation, so clear any stale failure
                 * and keep the committed preview.
                 */
                cancelPending();
                setFailed(null);
                return;
              }
              const index = Number(next[0]);
              if (Number.isInteger(index) && index >= 0 && index < views.length) select(index);
            }}
          >
            {views.map((option, index) => (
              <ToggleGroupItem
                key={option.label}
                value={String(index)}
                data-product-view={String(index)}
                data-pending={pending === index ? '' : undefined}
              >
                {option.label}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        </div>
      </div>

      <figure className="product-showcase__figure">
        <div className="product-showcase__frame">
          <img
            key={reloadToken}
            ref={imageRef}
            className="product-showcase__image"
            data-product-image=""
            src={view.src}
            alt={view.alt}
            width={1366}
            height={768}
            loading="eager"
            fetchPriority="high"
            decoding="async"
          />
        </div>
        <figcaption className="product-showcase__caption">
          <div>
            <span data-product-caption="">{view.caption}</span>
            <p className="product-showcase__provenance">{copy.captureNote}</p>
          </div>
          <a
            className="link-inline"
            data-product-full-size=""
            href={view.src}
            target="_blank"
            rel="noreferrer"
          >
            <span>{copy.fullSizeLabel}</span>
            <span aria-hidden="true">↗</span>
          </a>
        </figcaption>
      </figure>

      <p
        className="product-showcase__status"
        role="status"
        data-product-status=""
        data-error={failed !== null && pending === null ? '' : undefined}
      >
        {statusMessage}
      </p>

      <ul ref={fallbackRef} className="product-showcase__fallback" aria-label={copy.fallbackLabel}>
        {views.map((option) => (
          <li key={option.label}>
            <a href={option.src} target="_blank" rel="noreferrer">
              {option.label}
            </a>
          </li>
        ))}
      </ul>
    </section>
  );
}
