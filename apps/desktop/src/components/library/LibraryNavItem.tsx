import type { ReactNode } from 'react';
import { Button } from '../ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '../ui/tooltip';

interface LibraryNavItemProps {
  active?: boolean;
  collapsed?: boolean;
  embedded?: boolean;
  children: ReactNode;
  count?: number;
  disabled?: boolean;
  icon: ReactNode;
  label: string;
  onSelect?: () => void;
}

export function LibraryNavItem({
  active = false,
  collapsed = false,
  embedded = false,
  children,
  count,
  disabled = false,
  icon,
  label,
  onSelect,
}: LibraryNavItemProps) {
  return (
    <Tooltip disabled={!collapsed}>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="default"
            className={`relative grid h-[var(--rail-item-size)] min-h-[var(--rail-item-size)] w-full grid-cols-[38px_minmax(0,1fr)_auto] items-center justify-start gap-0 overflow-hidden rounded-control bg-transparent p-0 text-left text-[13px] font-medium text-text-secondary outline-none transition-colors duration-fast focus-visible:ring-offset-1 focus-visible:ring-offset-card disabled:cursor-not-allowed disabled:opacity-60 motion-reduce:transition-none ${
              collapsed ? 'pr-0' : 'pr-2'
            } ${
              embedded
                ? 'border-0 hover:bg-transparent hover:text-foreground data-[active=true]:bg-transparent data-[active=true]:text-foreground'
                : 'border border-transparent hover:bg-control-hover hover:text-foreground data-[active=true]:border-overlay-border data-[active=true]:bg-selection data-[active=true]:text-foreground data-[active=true]:hover:bg-selection data-[active=true]:forced-colors:border-[Highlight] data-[active=true]:forced-colors:bg-[Highlight] data-[active=true]:forced-colors:text-[HighlightText]'
            }`}
            data-active={active}
            data-collapsed={collapsed ? 'true' : 'false'}
            data-slot="library-nav-item"
            type="button"
            disabled={disabled}
            aria-current={active ? 'page' : undefined}
            onClick={onSelect}
            aria-label={collapsed ? label : undefined}
            title={disabled ? label : undefined}
          />
        }
      >
        <span
          data-slot="library-nav-icon"
          className={`grid size-[38px] place-items-center ${active ? 'text-foreground' : 'text-text-secondary group-hover/button:text-foreground'}`}
          aria-hidden="true"
        >
          {icon}
        </span>
        <span
          data-slot="library-nav-label"
          aria-hidden={collapsed || undefined}
          className={`min-w-0 overflow-hidden text-ellipsis whitespace-nowrap pl-1 ${
            collapsed ? 'invisible pointer-events-none' : 'visible pr-1'
          }`}
        >
          {children}
        </span>
        {count !== undefined && (
          <span
            data-slot="library-nav-count"
            aria-hidden={collapsed || undefined}
            className={`tabular-nums text-xs text-text-tertiary ${
              collapsed ? 'invisible pointer-events-none' : 'visible'
            }`}
          >
            {count}
          </span>
        )}
      </TooltipTrigger>
      <TooltipContent side="right">{label}</TooltipContent>
    </Tooltip>
  );
}
