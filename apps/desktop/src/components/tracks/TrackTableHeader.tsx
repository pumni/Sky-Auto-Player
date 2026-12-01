import { Heart } from 'lucide-react';
import {
  TRACK_TABLE_GRID_CLASS,
  TRACK_TABLE_HEADER_HEIGHT_PX,
  TRACK_TABLE_HEADER_PADDING_CLASS,
} from './trackTableGeometry';

export function TrackTableHeader() {
  return (
    <div
      className={`sticky top-0 z-[1] shrink-0 bg-surface text-[11px] font-semibold leading-4 text-text-tertiary after:absolute after:bottom-0 after:h-px after:bg-border after:content-[''] ${TRACK_TABLE_GRID_CLASS} ${TRACK_TABLE_HEADER_PADDING_CLASS}`}
      style={{ height: TRACK_TABLE_HEADER_HEIGHT_PX }}
      role="row"
      aria-rowindex={1}
    >
      <span className="min-w-0 text-center tabular-nums" role="columnheader">
        #
      </span>
      <span className="min-w-0" role="columnheader">
        Title
      </span>
      <span
        className="flex min-w-0 items-center justify-center"
        role="columnheader"
        aria-label="Liked"
      >
        <Heart size={14} aria-hidden="true" />
      </span>
      <span
        className="min-w-0 text-right tabular-nums @max-[520px]/track-browser:hidden"
        role="columnheader"
      >
        Notes
      </span>
      <span className="min-w-0 text-right tabular-nums" role="columnheader">
        Duration
      </span>
    </div>
  );
}
