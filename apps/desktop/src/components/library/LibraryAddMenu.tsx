import { Plus } from 'lucide-react';
import type { RefObject } from 'react';
import { WorkbenchRailButton } from '../workbench/WorkbenchRailButton';

interface LibraryAddMenuProps {
  collapsed?: boolean;
  triggerRef?: RefObject<HTMLButtonElement | null>;
  onNewPlaylist: () => void;
}

export function LibraryAddMenu({
  collapsed = false,
  triggerRef,
  onNewPlaylist,
}: LibraryAddMenuProps) {
  return (
    <WorkbenchRailButton
      density={collapsed ? 'rail' : 'compact'}
      data-slot="library-add-button"
      data-collapsed={collapsed ? 'true' : 'false'}
      ref={triggerRef}
      type="button"
      aria-label="Create playlist"
      onClick={onNewPlaylist}
    >
      <Plus
        className={collapsed ? 'size-[var(--rail-icon-size)]' : 'size-4'}
        strokeWidth={collapsed ? 1.6 : 1.75}
        aria-hidden="true"
      />
    </WorkbenchRailButton>
  );
}
