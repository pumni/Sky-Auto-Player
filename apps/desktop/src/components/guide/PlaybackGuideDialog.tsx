import { ExternalLink } from 'lucide-react';
import { useState, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react';
import { EXTERNAL_URLS, openExternalUrl } from '../../platform/externalLinks';
import { Dialog, DialogContent, DialogTitle } from '../ui/dialog';

interface PlaybackGuideDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function PlaybackGuideDialog({ open, onOpenChange }: PlaybackGuideDialogProps) {
  const [linkError, setLinkError] = useState<string | null>(null);

  function openLink(event: MouseEvent<HTMLSpanElement>, url: string) {
    event.preventDefault();
    setLinkError(null);
    void openExternalUrl(url).catch(() => {
      setLinkError(`Could not open the browser. You can visit ${url} manually.`);
    });
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="grid max-h-[min(760px,calc(100dvh-2rem))] w-[min(640px,calc(100%-2rem))] grid-rows-[auto_minmax(0,1fr)] gap-0 overflow-hidden p-0"
        aria-label="Playback guide"
      >
        <div className="border-b border-border px-5 py-4 pr-12">
          <DialogTitle className="text-lg leading-6">Playback Guide</DialogTitle>
        </div>
        <div className="min-h-0 overflow-y-auto px-5 py-4 text-sm leading-6 text-text-secondary">
          <p className="mt-0">
            If your music sounds clear on your own device but less clear to other players, try the
            following recommendations.
          </p>

          <section className="mt-5" aria-labelledby="guide-performance">
            <h3 id="guide-performance" className="m-0 text-sm font-semibold text-foreground">
              1. Ensure stable PC performance
            </h3>
            <p className="mb-2 mt-1">
              Aim to meet Sky&apos;s recommended system requirements on Steam and maintain a stable
              60 FPS. Lower graphics settings if necessary. Meeting the recommended hardware
              requirements does not guarantee stable performance.
            </p>
            <p className="m-0 text-xs leading-5 text-text-tertiary">
              Compact reference: Intel Core i5-8400 / AMD Ryzen 5 1600; GTX 1060 / Radeon RX 580; 8
              GB RAM; at least 2 GB VRAM; Vulkan 1.3 drivers. Steam is the authority. Sky Auto
              Player still requires Windows 11.
            </p>
            <GuideLink url={EXTERNAL_URLS.steam} onClick={openLink}>
              Official Steam system requirements
            </GuideLink>
          </section>

          <section className="mt-5" aria-labelledby="guide-connection">
            <h3 id="guide-connection" className="m-0 text-sm font-semibold text-foreground">
              2. Check your Internet connection
            </h3>
            <p className="mb-2 mt-1">
              Connection stability matters as well as speed. Check latency, latency under load,
              jitter and probe loss. Use Ethernet if possible and avoid heavy uploads or downloads
              while performing. Run speed tests before playback.
            </p>
            <ul className="my-2 grid list-disc gap-1 pl-5">
              <li>
                <GuideLink url={EXTERNAL_URLS.fast} onClick={openLink}>
                  FAST.com
                </GuideLink>{' '}
                measures speed and loaded/unloaded latency; choose “Show more info” for latency.
              </li>
              <li>
                <GuideLink url={EXTERNAL_URLS.cloudflare} onClick={openLink}>
                  Cloudflare Speed Test
                </GuideLink>{' '}
                reports latency, jitter and probe loss.
              </li>
              <li>
                <GuideLink url={EXTERNAL_URLS.waveform} onClick={openLink}>
                  Waveform Bufferbloat Test
                </GuideLink>{' '}
                measures latency under load.
              </li>
            </ul>
            <p className="mb-0 mt-2">
              These tests measure their own destinations, not the Sky game server.
            </p>
          </section>

          <section className="mb-1 mt-5" aria-labelledby="guide-settings">
            <h3 id="guide-settings" className="m-0 text-sm font-semibold text-foreground">
              3. Try the recommended playback settings
            </h3>
            <p className="mb-2 mt-1">
              Based on my testing, these settings have provided the best listening experience so
              far: In-game FPS: 60; Target FPS in Sky Auto Player: 60; Timing Margin: 0 ms.
            </p>
            <p className="mb-2 mt-0">
              Timing Margin adds extra key-hold time and can help compensate for some timing
              instability; it cannot fix network latency or guarantee note registration during long
              frame stalls. Use 0 ms as a starting point when the game maintains stable 60 FPS.
            </p>
            <p className="mb-0 mt-0">
              I am continuing to investigate how Sky synchronizes music between players. Results may
              vary.
            </p>
          </section>

          {linkError && (
            <p
              className="mb-0 mt-4 break-words rounded-control border border-border bg-background p-2 text-xs text-text-secondary"
              role="status"
            >
              {linkError}
            </p>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}

interface GuideLinkProps {
  url: string;
  children: ReactNode;
  onClick: (event: MouseEvent<HTMLSpanElement>, url: string) => void;
}

function GuideLink({ url, children, onClick }: GuideLinkProps) {
  return (
    <span
      className="inline-flex items-center gap-1 font-medium text-accent-ink underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
      role="link"
      tabIndex={0}
      onClick={(event) => onClick(event, url)}
      onAuxClick={(event) => event.preventDefault()}
      onContextMenu={(event) => event.preventDefault()}
      onKeyDown={(event: KeyboardEvent<HTMLSpanElement>) => {
        if (event.key === 'Enter' || event.key === ' ') {
          event.preventDefault();
          event.currentTarget.click();
        }
      }}
    >
      {children}
      <ExternalLink className="size-3.5" aria-hidden="true" />
    </span>
  );
}
