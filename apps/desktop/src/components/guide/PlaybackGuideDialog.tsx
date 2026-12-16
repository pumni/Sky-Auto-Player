import { ExternalLink } from 'lucide-react';
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { EXTERNAL_URLS, openExternalUrl } from '../../platform/externalLinks';
import {
  ScrollAreaContent,
  ScrollAreaRoot,
  ScrollAreaScrollbar,
  ScrollAreaThumb,
  ScrollAreaViewport,
} from '../ui/scroll-area';
import { Button } from '../ui/button';
import { Dialog, DialogContent, DialogTitle } from '../ui/dialog';

interface PlaybackGuideDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function PlaybackGuideDialog({ open, onOpenChange }: PlaybackGuideDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="grid max-h-[min(760px,calc(100dvh-2rem))] w-[min(640px,calc(100%-2rem))] grid-rows-[auto_minmax(0,1fr)] gap-0 overflow-hidden p-0"
        aria-label="Playback guide"
      >
        {open && <PlaybackGuideContent />}
      </DialogContent>
    </Dialog>
  );
}

function PlaybackGuideContent() {
  const [linkError, setLinkError] = useState<{ url: string; requestId: number } | null>(null);
  const requestSequence = useRef(0);
  const mounted = useRef(false);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      requestSequence.current += 1;
    };
  }, []);

  function openLink(url: string) {
    const requestId = ++requestSequence.current;
    setLinkError(null);
    void openExternalUrl(url)
      .then(() => {
        if (mounted.current && requestSequence.current === requestId) setLinkError(null);
      })
      .catch(() => {
        if (mounted.current && requestSequence.current === requestId) {
          setLinkError({ url, requestId });
        }
      });
  }

  const currentLinkError = linkError;

  return (
    <>
      <div className="border-b border-border px-5 py-4 pr-12">
        <DialogTitle className="text-lg leading-6">Playback Guide</DialogTitle>
      </div>
      <ScrollAreaRoot className="min-h-0 min-w-0">
        <ScrollAreaViewport
          className="size-full"
          tabIndex={0}
          role="region"
          aria-label="Playback guide recommendations"
          data-playback-guide-viewport
        >
          <ScrollAreaContent className="px-5 py-4 text-sm leading-6 text-text-secondary">
            <p className="mb-4 mt-0">Music clear for you but not for others? Try these settings.</p>

            <section className="mb-4" aria-labelledby="guide-performance">
              <h3 id="guide-performance" className="m-0 text-sm font-semibold text-foreground">
                1. PC performance
              </h3>
              <p className="mb-2 mt-1">
                Meet Sky’s recommended PC requirements and keep the game at a stable 60 FPS.
              </p>
              <GuideLink
                url={EXTERNAL_URLS.steam}
                onClick={openLink}
                error={currentLinkError?.url === EXTERNAL_URLS.steam ? currentLinkError : null}
              >
                Steam system requirements
              </GuideLink>
            </section>

            <section className="mb-4" aria-labelledby="guide-connection">
              <h3 id="guide-connection" className="m-0 text-sm font-semibold text-foreground">
                2. Network stability
              </h3>
              <p className="mb-2 mt-1">
                Use Ethernet if possible. Avoid heavy uploads or downloads while playing. Test your
                connection before playback.
              </p>
              <div className="flex flex-wrap gap-2">
                <GuideLink
                  url={EXTERNAL_URLS.fast}
                  onClick={openLink}
                  error={currentLinkError?.url === EXTERNAL_URLS.fast ? currentLinkError : null}
                >
                  FAST.com — Speed
                </GuideLink>
                <GuideLink
                  url={EXTERNAL_URLS.cloudflare}
                  onClick={openLink}
                  error={
                    currentLinkError?.url === EXTERNAL_URLS.cloudflare ? currentLinkError : null
                  }
                >
                  Cloudflare — Latency &amp; jitter
                </GuideLink>
                <GuideLink
                  url={EXTERNAL_URLS.waveform}
                  onClick={openLink}
                  error={currentLinkError?.url === EXTERNAL_URLS.waveform ? currentLinkError : null}
                >
                  Waveform — Bufferbloat
                </GuideLink>
              </div>
              <p className="mb-0 mt-2 text-xs leading-5 text-text-tertiary">
                These tests do not measure the Sky server.
              </p>
            </section>

            <section aria-labelledby="guide-settings">
              <h3 id="guide-settings" className="m-0 text-sm font-semibold text-foreground">
                3. Recommended playback settings
              </h3>
              <dl className="my-2 grid grid-cols-[1fr_auto] gap-x-4 gap-y-1">
                <dt>Game FPS</dt>
                <dd className="m-0 font-medium text-foreground">60</dd>
                <dt>Target FPS</dt>
                <dd className="m-0 font-medium text-foreground">60</dd>
                <dt>Timing Margin</dt>
                <dd className="m-0 font-medium text-foreground">0 ms</dd>
              </dl>
              <p className="mb-0 mt-2 text-xs leading-5 text-text-tertiary">
                Best settings in my testing so far. Multiplayer synchronization is still under
                investigation; results may vary.
              </p>
            </section>
          </ScrollAreaContent>
        </ScrollAreaViewport>
        <ScrollAreaScrollbar orientation="vertical" aria-hidden="true">
          <ScrollAreaThumb />
        </ScrollAreaScrollbar>
      </ScrollAreaRoot>
    </>
  );
}

interface GuideLinkProps {
  url: string;
  children: ReactNode;
  onClick: (url: string) => void;
  error: { url: string; requestId: number } | null;
}

function GuideLink({ url, children, onClick, error }: GuideLinkProps) {
  const errorId = `guide-link-error-${error?.requestId ?? 'none'}`;
  return (
    <span className="inline-grid min-w-0 gap-1">
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="h-auto min-h-8 justify-start whitespace-normal py-1 text-left text-xs leading-4 text-accent-ink"
        onClick={() => onClick(url)}
        {...(error ? { 'aria-describedby': errorId } : {})}
      >
        {children}
        <ExternalLink className="size-3.5 shrink-0" aria-hidden="true" />
      </Button>
      {error && (
        <span
          id={errorId}
          className="max-w-full break-words text-xs text-text-secondary"
          role="alert"
        >
          Could not open the browser. You can visit {error.url} manually.
        </span>
      )}
    </span>
  );
}
