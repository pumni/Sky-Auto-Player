import { ChevronRight, X } from 'lucide-react';
import type { RefObject } from 'react';
import type { UtilityView } from '../../state/store';
import { Button } from '../ui/button';
import { TabsList, TabsTrigger } from '../ui/tabs';

interface UtilityHeaderProps {
  activeView: UtilityView;
  presentationMode: 'docked' | 'overlay';
  collapseButtonRef?: RefObject<HTMLButtonElement | null> | undefined;
  onCollapse?: () => void;
  onClose: () => void;
}

export function UtilityHeader({
  presentationMode,
  collapseButtonRef,
  onCollapse,
  onClose,
}: UtilityHeaderProps) {
  const showCollapse = presentationMode === 'docked' && onCollapse !== undefined;

  return (
    <header
      data-slot="utility-header"
      className="flex h-9 min-h-9 w-full min-w-0 flex-none items-center justify-between gap-2 border-b border-border bg-surface pl-1 pr-1"
    >
      <TabsList aria-label="Utility views" variant="connected" activateOnFocus>
        <TabsTrigger value="details">
          <span>Details</span>
        </TabsTrigger>
        <TabsTrigger value="diagnostics">
          <span>Runtime</span>
        </TabsTrigger>
      </TabsList>
      {showCollapse ? (
        <Button
          variant="ghost"
          size="icon-sm"
          ref={collapseButtonRef}
          className="size-7 flex-none p-0 text-text-secondary hover:bg-control-hover hover:text-foreground"
          type="button"
          aria-label="Collapse Inspector"
          title="Collapse Inspector"
          onClick={onCollapse}
        >
          <ChevronRight className="size-[18px]" strokeWidth={1.75} aria-hidden="true" />
        </Button>
      ) : (
        <Button
          variant="ghost"
          size="icon-sm"
          className="size-7 flex-none p-0 text-text-secondary hover:bg-control-hover hover:text-foreground"
          type="button"
          aria-label="Close utility"
          title="Close utility"
          onClick={onClose}
        >
          <X className="size-4" aria-hidden="true" />
        </Button>
      )}
    </header>
  );
}
