import { Tabs as TabsPrimitive } from '@base-ui/react/tabs';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from 'cn';

function Tabs({ className, orientation = 'horizontal', ...props }: TabsPrimitive.Root.Props) {
  return (
    <TabsPrimitive.Root
      data-slot="tabs"
      data-orientation={orientation}
      className={cn('group/tabs flex gap-2 data-horizontal:flex-col', className)}
      {...props}
    />
  );
}

const tabsListVariants = cva(
  'group/tabs-list relative min-w-0 items-center text-muted-foreground group-data-vertical/tabs:h-fit',
  {
    variants: {
      variant: {
        line: 'grid h-8 w-full grid-flow-col auto-cols-fr justify-start gap-0 rounded-none border-b border-border bg-transparent p-0',
        connected: 'flex h-full w-auto items-stretch justify-start gap-0 bg-transparent',
      },
    },
  },
);

function TabsList({
  className,
  variant,
  ...props
}: TabsPrimitive.List.Props &
  VariantProps<typeof tabsListVariants> & {
    variant: 'line' | 'connected';
  }) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      data-variant={variant}
      className={cn('relative', tabsListVariants({ variant }), className)}
      {...props}
    />
  );
}

function TabsIndicator({ className, ...props }: TabsPrimitive.Indicator.Props) {
  return (
    <TabsPrimitive.Indicator
      data-slot="tabs-indicator"
      className={cn(
        'pointer-events-none absolute left-[var(--active-tab-left)] z-0 w-[var(--active-tab-width)] transition-[left,width,top,bottom,height] duration-tab ease-standard motion-reduce:transition-none',
        'group-data-[variant=line]/tabs-list:bottom-0 group-data-[variant=line]/tabs-list:h-0.5 group-data-[variant=line]/tabs-list:bg-accent-ink',
        className,
      )}
      {...props}
    />
  );
}

function TabsTrigger({ className, ...props }: TabsPrimitive.Tab.Props) {
  return (
    <TabsPrimitive.Tab
      data-slot="tabs-trigger"
      className={cn(
        "relative z-[1] inline-flex min-w-0 flex-none items-center justify-center gap-1.5 border border-transparent bg-transparent font-medium whitespace-nowrap text-muted-foreground transition-[color,background-color,border-color] duration-fast ease-standard hover:text-foreground focus-visible:z-20 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 motion-reduce:transition-none",
        'group-data-[variant=line]/tabs-list:h-full group-data-[variant=line]/tabs-list:rounded-none group-data-[variant=line]/tabs-list:border-0 group-data-[variant=line]/tabs-list:px-2.5 group-data-[variant=line]/tabs-list:text-xs group-data-[variant=line]/tabs-list:leading-4 group-data-[variant=line]/tabs-list:aria-selected:font-semibold group-data-[variant=line]/tabs-list:aria-selected:text-accent-ink group-data-[variant=line]/tabs-list:aria-selected:hover:text-accent-ink',
        'group-data-[variant=connected]/tabs-list:h-full group-data-[variant=connected]/tabs-list:rounded-t-[var(--connected-tab-radius)] group-data-[variant=connected]/tabs-list:rounded-b-none group-data-[variant=connected]/tabs-list:border-x group-data-[variant=connected]/tabs-list:border-t group-data-[variant=connected]/tabs-list:border-b-0 group-data-[variant=connected]/tabs-list:px-3.5 group-data-[variant=connected]/tabs-list:text-[13px] group-data-[variant=connected]/tabs-list:leading-4 group-data-[variant=connected]/tabs-list:text-text-secondary group-data-[variant=connected]/tabs-list:hover:border-[color:var(--connected-tab-border,var(--border))] group-data-[variant=connected]/tabs-list:hover:bg-control-hover group-data-[variant=connected]/tabs-list:aria-selected:z-10 group-data-[variant=connected]/tabs-list:aria-selected:-mb-px group-data-[variant=connected]/tabs-list:aria-selected:h-[calc(100%+1px)] group-data-[variant=connected]/tabs-list:aria-selected:border-[color:var(--connected-tab-border,var(--border))] group-data-[variant=connected]/tabs-list:aria-selected:bg-card group-data-[variant=connected]/tabs-list:aria-selected:font-semibold group-data-[variant=connected]/tabs-list:aria-selected:text-foreground group-data-[variant=connected]/tabs-list:aria-selected:transition-none group-data-[variant=connected]/tabs-list:aria-selected:hover:bg-card group-data-[variant=connected]/tabs-list:aria-selected:forced-colors:border-[Highlight] group-data-[variant=connected]/tabs-list:aria-selected:forced-colors:bg-[Highlight] group-data-[variant=connected]/tabs-list:aria-selected:forced-colors:text-[HighlightText] group-data-[variant=connected]/tabs-list:aria-selected:hover:forced-colors:bg-[Highlight] group-data-[variant=connected]/tabs-list:aria-selected:hover:forced-colors:text-[HighlightText]',
        className,
      )}
      {...props}
    />
  );
}

function TabsContent({ className, ...props }: TabsPrimitive.Panel.Props) {
  return (
    <TabsPrimitive.Panel
      data-slot="tabs-content"
      className={cn('flex-1 text-sm outline-none', className)}
      {...props}
    />
  );
}

export { Tabs, TabsContent, TabsIndicator, TabsList, TabsTrigger };
