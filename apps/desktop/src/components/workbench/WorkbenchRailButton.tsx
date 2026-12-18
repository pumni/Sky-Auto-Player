import { cn } from 'cn';
import type { ComponentProps } from 'react';
import { Button } from '../ui/button';

type ButtonDensity = 'rail' | 'toggle' | 'compact' | 'navigation';
type ButtonLayout = 'icon' | 'navigation';

interface WorkbenchRailButtonProps
  extends Omit<ComponentProps<typeof Button>, 'variant' | 'size' | 'data-active'> {
  density?: ButtonDensity;
  layout?: ButtonLayout;
  selected?: boolean;
}

const densityClasses: Record<ButtonDensity, string> = {
  rail: 'size-[var(--rail-item-size)] flex-none',
  toggle: 'mx-1 h-7 w-8 flex-none',
  compact: 'size-7 flex-none',
  navigation: 'w-full',
};

const layoutClasses: Record<ButtonLayout, string> = {
  icon: 'rounded-control border border-transparent bg-transparent p-0',
  navigation:
    'relative grid h-[var(--rail-item-size)] min-h-[var(--rail-item-size)] grid-cols-[38px_minmax(0,1fr)_auto] items-center justify-start gap-0 overflow-hidden rounded-control border border-transparent bg-transparent p-0 text-left text-[13px] font-medium outline-none disabled:cursor-not-allowed disabled:opacity-60',
};

const buttonSize: Record<ButtonDensity, 'icon' | 'icon-sm' | 'default'> = {
  rail: 'icon',
  toggle: 'icon-sm',
  compact: 'icon-sm',
  navigation: 'default',
};

const stateClasses: Record<ButtonLayout, string> = {
  icon: 'text-text-tertiary transition-colors duration-fast hover:bg-control-hover hover:text-text-secondary focus-visible:ring-offset-1 focus-visible:ring-offset-card motion-reduce:transition-none data-[active=true]:bg-selection data-[active=true]:text-foreground data-[active=true]:hover:bg-selection data-[active=true]:hover:text-foreground data-[active=true]:forced-colors:border-[Highlight] data-[active=true]:forced-colors:bg-[Highlight] data-[active=true]:forced-colors:text-[HighlightText]',
  navigation:
    'text-text-tertiary transition-colors duration-fast hover:bg-control-hover hover:text-text-secondary active:bg-transparent focus-visible:ring-offset-1 focus-visible:ring-offset-card motion-reduce:transition-none data-[active=true]:bg-selection data-[active=true]:text-foreground data-[active=true]:hover:bg-selection data-[active=true]:hover:text-foreground data-[active=true]:active:bg-selection data-[active=true]:forced-colors:border-[Highlight] data-[active=true]:forced-colors:bg-[Highlight] data-[active=true]:forced-colors:text-[HighlightText]',
};

export function WorkbenchRailButton({
  className,
  density = 'rail',
  layout = 'icon',
  selected,
  ...props
}: WorkbenchRailButtonProps) {
  return (
    <Button
      variant="ghost"
      size={buttonSize[density]}
      data-workbench-nav-item={selected !== undefined ? '' : undefined}
      data-active={selected ?? false}
      className={cn(
        stateClasses[layout],
        densityClasses[density],
        layoutClasses[layout],
        className,
      )}
      {...props}
    />
  );
}
