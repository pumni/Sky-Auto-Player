import type { RefObject } from 'react';
import { cn } from '../../lib/utils';
import type { DesktopStoreHook } from '../../state/store';
import { PANEL_SURFACE_CLASS } from '../workbench/WorkbenchPane';
import { PlaybackAdmission } from './PlaybackAdmission';
import { PlayerTools } from './PlayerTools';
import { PlayerTrackInfo } from './PlayerTrackInfo';
import { PlayerTransport } from './PlayerTransport';

interface PlayerBarProps {
  useStore: DesktopStoreHook;
  utilityTriggerRef?: RefObject<HTMLButtonElement | null>;
}

export function PlayerBar({ useStore, utilityTriggerRef }: PlayerBarProps) {
  return (
    <div data-slot="player-dock-shell" className="min-w-0 px-1 pb-1">
      <footer
        data-slot="player-dock"
        className={cn(
          PANEL_SURFACE_CLASS,
          'relative grid h-[var(--player-dock-height)] min-w-0 grid-cols-[minmax(0,1fr)_minmax(0,min(600px,45vw))_minmax(0,1fr)] max-[700px]:grid-cols-[minmax(0,1fr)_minmax(0,min(600px,41vw))_minmax(0,1fr)] items-center gap-2 px-3 py-1.5 text-text-secondary',
        )}
        aria-label="Player controls"
      >
        <PlaybackAdmission useStore={useStore} />
        <PlayerTrackInfo useStore={useStore} />
        <PlayerTransport useStore={useStore} />
        <PlayerTools useStore={useStore} utilityTriggerRef={utilityTriggerRef} />
      </footer>
    </div>
  );
}
