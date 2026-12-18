import type { ReactNode } from 'react';
import { Tooltip, TooltipContent, TooltipTrigger } from '../ui/tooltip';
import { WorkbenchRailButton } from '../workbench/WorkbenchRailButton';

interface LibraryNavItemProps {
  active?: boolean;
  collapsed?: boolean;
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
          <WorkbenchRailButton
            density="navigation"
            layout="navigation"
            selected={active}
            className={collapsed ? 'pr-0' : 'pr-2'}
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
          className="grid size-[38px] place-items-center"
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
