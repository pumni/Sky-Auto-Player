import {
  ExternalLink,
  Info,
  type LucideIcon,
  Monitor,
  SlidersHorizontal,
  Wifi,
} from 'lucide-react';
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

            <section className="mb-5" aria-labelledby="guide-performance">
              <GuideSectionHeading id="guide-performance" icon={Monitor}>
                1. PC performance
              </GuideSectionHeading>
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

            <section
              className="mb-5 border-t border-border pt-4"
              aria-labelledby="guide-connection"
            >
              <GuideSectionHeading id="guide-connection" icon={Wifi}>
                2. Network stability
              </GuideSectionHeading>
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
              <p className="mb-0 mt-2 text-[13px] leading-5 text-text-secondary">
                Aim for low, stable latency and jitter, and a bufferbloat grade of A or B; if
                results vary, retry with nothing downloading. These tests do not measure the Sky
                server.
              </p>
            </section>

            <section className="border-t border-border pt-4" aria-labelledby="guide-settings">
              <GuideSectionHeading id="guide-settings" icon={SlidersHorizontal}>
                3. Recommended playback settings
              </GuideSectionHeading>
              <dl className="my-2 grid grid-cols-1 gap-2 min-[420px]:grid-cols-3">
                <div className="rounded-pane border border-border bg-surface px-3 py-2">
                  <dt className="text-xs leading-[18px] text-text-tertiary">Game FPS</dt>
                  <dd className="m-0 text-lg font-semibold leading-6 text-foreground">60 FPS</dd>
                </div>
                <div className="rounded-pane border border-border bg-surface px-3 py-2">
                  <dt className="text-xs leading-[18px] text-text-tertiary">Target FPS</dt>
                  <dd className="m-0 text-lg font-semibold leading-6 text-foreground">60 FPS</dd>
                </div>
                <div className="rounded-pane border border-border bg-surface px-3 py-2">
                  <dt className="text-xs leading-[18px] text-text-tertiary">Timing Margin</dt>
                  <dd className="m-0 text-lg font-semibold leading-6 text-foreground">0 µs</dd>
                </div>
              </dl>
              <p className="mb-0 mt-1.5">
                Use the English keyboard layout while playing. Composite-language input on Windows
                adds latency to every keystroke.
              </p>
              <p className="mb-0 mt-2 flex gap-2 rounded-pane border border-border bg-surface px-3 py-2.5 text-[13px] leading-5 text-text-secondary">
                <Info className="mt-0.5 size-4 shrink-0 text-accent-ink" aria-hidden="true" />
                <span>
                  These settings worked best in testing so far. Multiplayer synchronization is still
                  under investigation, so results may vary.
                </span>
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

function GuideSectionHeading({
  id,
  icon: Icon,
  children,
}: {
  id: string;
  icon: LucideIcon;
  children: ReactNode;
}) {
  return (
    <h3 id={id} className="m-0 flex items-center gap-2 text-[15px] font-semibold text-foreground">
      <Icon className="size-[18px] shrink-0 text-accent-ink" aria-hidden="true" />
      {children}
    </h3>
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
