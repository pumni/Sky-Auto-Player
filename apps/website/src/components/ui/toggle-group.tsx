import * as React from 'react';
import { ToggleGroup as ToggleGroupPrimitive } from '@base-ui/react/toggle-group';
import { Toggle as TogglePrimitive } from '@base-ui/react/toggle';

import { cn } from '../../utils/cn';

/**
 * shadcn/ui source component, Base UI variant.
 *
 * The single-select segmented control from the shadcn registry, adapted to the
 * Base UI primitives and to this project's semantic theme roles. It is the only
 * place Tailwind utility classes are authored; Astro markup uses the shared
 * `.btn` / `.card` / `.disclosure` recipe in `styles/components.css` instead, so
 * no visual rule is written twice.
 */

function ToggleGroup({ className, ...props }: ToggleGroupPrimitive.Props<string>) {
  return (
    <ToggleGroupPrimitive
      className={cn(
        'inline-flex max-w-full items-center gap-0.5 rounded-control border border-border bg-card p-0.5',
        'max-sm:w-full',
        className,
      )}
      {...props}
    />
  );
}

function ToggleGroupItem({ className, ...props }: TogglePrimitive.Props) {
  return (
    <TogglePrimitive
      className={cn(
        'inline-flex min-h-11 min-w-0 flex-1 items-center justify-center rounded-[6px] border border-transparent px-3',
        'text-sm font-medium whitespace-nowrap text-muted-foreground',
        'transition-colors hover:bg-accent hover:text-foreground',
        'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
        'aria-pressed:border-border aria-pressed:bg-accent aria-pressed:font-semibold aria-pressed:text-foreground',
        'data-[pending]:border-dashed data-[pending]:border-control-border data-[pending]:text-foreground',
        'max-sm:px-2 max-sm:text-xs max-sm:whitespace-normal',
        'forced-colors:aria-pressed:outline-1 forced-colors:aria-pressed:-outline-offset-1 forced-colors:aria-pressed:outline-highlight',
        className,
      )}
      {...props}
    />
  );
}

export { ToggleGroup, ToggleGroupItem };
