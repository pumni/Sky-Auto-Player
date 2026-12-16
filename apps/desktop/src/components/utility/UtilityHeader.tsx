import { ChevronRight, X } from 'lucide-react';
import type { RefObject } from 'react';
import { Button } from '../ui/button';
import { TabsList, TabsTrigger } from '../ui/tabs';

interface UtilityHeaderProps {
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
      className="flex h-[var(--pane-header-height)] min-h-[var(--pane-header-height)] w-full min-w-0 flex-none items-center justify-between gap-2 border-b border-[color:var(--connected-tab-border,var(--border))] bg-surface pl-0 pr-1"
    >
      <TabsList
        aria-label="Utility views"
        variant="connected"
        activateOnFocus
        className="min-w-0 flex-1"
      >
        <TabsTrigger
          value="details"
          className="min-w-0 max-w-[33.333%] group-data-[variant=connected]/tabs-list:!px-1.5"
        >
          <span className="block w-full min-w-0 truncate text-center">Details</span>
        </TabsTrigger>
        <TabsTrigger
          value="diagnostics"
          className="min-w-0 max-w-[33.333%] group-data-[variant=connected]/tabs-list:!px-1.5"
        >
          <span className="block w-full min-w-0 truncate text-center">Runtime</span>
        </TabsTrigger>
        <TabsTrigger
          value="network"
          className="min-w-0 max-w-[33.333%] group-data-[variant=connected]/tabs-list:!px-1.5"
        >
          <span className="block w-full min-w-0 truncate text-center">Network</span>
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
