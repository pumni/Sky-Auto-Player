import { Activity, ChevronLeft, FileMusic, Network } from 'lucide-react';
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from 'react';
import type { DesktopStoreHook, UtilityView } from '../../state/store';
import type { NetworkInspectorSession } from './NetworkInspectorSession';
import { Button } from '../ui/button';
import { Tabs, TabsContent } from '../ui/tabs';
import { Tooltip, TooltipContent, TooltipTrigger } from '../ui/tooltip';
import { RAIL_TOGGLE_CLASS } from '../workbench/workbenchGeometry';
import type { DiagnosticsTab } from './DiagnosticsView';
import { SongDetailsView } from './SongDetailsView';
import { UtilityHeader } from './UtilityHeader';
const NetworkInspectorView = lazy(() =>
  import('./NetworkInspectorView').then(({ NetworkInspectorView: component }) => ({
    default: component,
  })),
);

const DiagnosticsView = lazy(() =>
  import('./DiagnosticsView').then(({ DiagnosticsView: component }) => ({ default: component })),
);

interface UtilityRailItemProps {
  label: string;
  active: boolean;
  icon: ReactNode;
  onSelect: () => void;
}

function UtilityRailItem({ label, active, icon, onSelect }: UtilityRailItemProps) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon"
            className="relative size-[var(--rail-item-size)] rounded-control border border-transparent bg-transparent p-0 text-text-secondary hover:bg-control-hover hover:text-foreground focus-visible:ring-offset-1 focus-visible:ring-offset-card aria-pressed:border-overlay-border aria-pressed:bg-selection aria-pressed:text-foreground aria-pressed:hover:bg-selection aria-pressed:forced-colors:border-[Highlight] aria-pressed:forced-colors:bg-[Highlight] aria-pressed:forced-colors:text-[HighlightText]"
            type="button"
            aria-label={label}
            aria-pressed={active}
            data-slot="utility-rail-item"
            onClick={onSelect}
          />
        }
      >
        <span className="grid place-items-center" aria-hidden="true">
          {icon}
        </span>
      </TooltipTrigger>
      <TooltipContent side="left">{label}</TooltipContent>
    </Tooltip>
  );
}

interface UtilityPaneProps {
  networkInspector: NetworkInspectorSession;
  onGuideOpen?: () => void;
  presentationMode: 'docked' | 'overlay';
  isExiting?: boolean;
  collapsed?: boolean;
  onToggleCollapsed?: () => void;
  onExpand?: () => void;
  utilityTriggerRef: RefObject<HTMLButtonElement | null>;
  useStore: DesktopStoreHook;
}

export function UtilityPane({
  networkInspector,
  onGuideOpen,
  presentationMode,
  isExiting = false,
  collapsed = false,
  onToggleCollapsed,
  onExpand,
  utilityTriggerRef,
  useStore,
}: UtilityPaneProps) {
  const utility = useStore((store) => store.utility);
  const closeUtility = useStore((store) => store.closeUtility);
  const setUtilityView = useStore((store) => store.setUtilityView);
  const paneRef = useRef<HTMLElement>(null);
  const expandButtonRef = useRef<HTMLButtonElement>(null);
  const collapseButtonRef = useRef<HTMLButtonElement>(null);
  const pendingFocusTransition = useRef<'toCollapsed' | 'toExpanded' | null>(null);
  const hadFocusInsideRef = useRef(false);
  const previousCollapsedRef = useRef(collapsed);
  const detailsScrollTopRef = useRef(0);
  const diagnosticsScrollTopRef = useRef<Record<DiagnosticsTab, number>>({
    performance: 0,
    timing: 0,
    events: 0,
  });
  const networkScrollTopRef = useRef(0);
  const [diagnosticsTab, setDiagnosticsTab] = useState<DiagnosticsTab>('performance');
  const [networkViewMounted, setNetworkViewMounted] = useState(
    () => utility.activeView === 'network',
  );

  const rememberNetworkScroll = useCallback(() => {
    const networkViewport = paneRef.current?.querySelector<HTMLElement>(
      '[data-slot="network-inspector-view"]',
    );
    if (networkViewport) networkScrollTopRef.current = networkViewport.scrollTop;
  }, []);

  useLayoutEffect(() => {
    if (!collapsed) {
      const detailsViewport = paneRef.current?.querySelector<HTMLElement>('[data-song-details]');
      if (detailsViewport && detailsScrollTopRef.current > 0) {
        detailsViewport.scrollTop = detailsScrollTopRef.current;
      }
      const diagnosticsViewport = paneRef.current?.querySelector<HTMLElement>(
        '[data-slot="diagnostics-view"] [data-slot="scroll-area-viewport"]',
      );
      const savedDiagScroll = diagnosticsScrollTopRef.current[diagnosticsTab];
      if (diagnosticsViewport && savedDiagScroll > 0) {
        diagnosticsViewport.scrollTop = savedDiagScroll;
      }
      if (utility.activeView === 'network') {
        const networkViewport = paneRef.current?.querySelector<HTMLElement>(
          '[data-slot="network-inspector-view"]',
        );
        if (networkViewport && networkScrollTopRef.current > 0) {
          networkViewport.scrollTop = networkScrollTopRef.current;
        }
      }
    }

    const collapsedChanged = previousCollapsedRef.current !== collapsed;
    previousCollapsedRef.current = collapsed;

    if (pendingFocusTransition.current === 'toCollapsed') {
      pendingFocusTransition.current = null;
      hadFocusInsideRef.current = false;
      expandButtonRef.current?.focus();
      return;
    }
    if (pendingFocusTransition.current === 'toExpanded') {
      pendingFocusTransition.current = null;
      hadFocusInsideRef.current = false;
      collapseButtonRef.current?.focus();
      return;
    }

    if (
      collapsedChanged &&
      hadFocusInsideRef.current &&
      (document.activeElement === document.body || !document.activeElement?.isConnected)
    ) {
      hadFocusInsideRef.current = false;
      if (collapsed) {
        expandButtonRef.current?.focus();
      } else {
        collapseButtonRef.current?.focus();
      }
    }
  }, [collapsed, diagnosticsTab, utility.activeView]);

  useLayoutEffect(() => {
    if (collapsed || utility.activeView !== 'network' || networkScrollTopRef.current <= 0) {
      return undefined;
    }
    const scrollTop = networkScrollTopRef.current;
    const frame = window.requestAnimationFrame(() => {
      const networkViewport = paneRef.current?.querySelector<HTMLElement>(
        '[data-slot="network-inspector-view"]',
      );
      if (!networkViewport) return;
      networkViewport.scrollTop = scrollTop;
    });
    return () => window.cancelAnimationFrame(frame);
  }, [collapsed, utility.activeView]);

  const utilityLabel =
    utility.activeView === 'diagnostics'
      ? 'Diagnostics'
      : utility.activeView === 'network'
        ? 'Network Inspector'
        : 'Song Details';

  const handleToggleCollapsed = useCallback(() => {
    if (!collapsed && utility.activeView === 'network') rememberNetworkScroll();
    if (paneRef.current?.contains(document.activeElement)) {
      pendingFocusTransition.current = collapsed ? 'toExpanded' : 'toCollapsed';
    }
    onToggleCollapsed?.();
  }, [collapsed, onToggleCollapsed, rememberNetworkScroll, utility.activeView]);

  const handleRailExpand = useCallback(
    (targetView: UtilityView) => {
      if (paneRef.current?.contains(document.activeElement)) {
        pendingFocusTransition.current = 'toExpanded';
      }
      if (targetView === 'network') setNetworkViewMounted(true);
      setUtilityView(targetView);
      onExpand?.();
    },
    [onExpand, setUtilityView],
  );

  const restoreFocus = useCallback(
    (previousFocus: Element | null) => {
      window.queueMicrotask(() => {
        const trigger = utilityTriggerRef.current;
        const currentFocus = document.activeElement;
        if (
          trigger?.isConnected &&
          (currentFocus === previousFocus ||
            currentFocus === document.body ||
            !currentFocus?.isConnected)
        ) {
          trigger.focus();
        }
      });
    },
    [utilityTriggerRef],
  );

  const close = useCallback(() => {
    if (utility.activeView === 'network') rememberNetworkScroll();
    const previousFocus = document.activeElement;
    closeUtility();
    restoreFocus(previousFocus);
  }, [closeUtility, rememberNetworkScroll, restoreFocus, utility.activeView]);

  useEffect(() => {
    if (presentationMode !== 'overlay' || !utility.open) return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      close();
    };
    document.addEventListener('keydown', closeOnEscape);
    return () => document.removeEventListener('keydown', closeOnEscape);
  }, [close, presentationMode, utility.open]);

  if (!utility.open && !isExiting) return null;

  const isCollapsedRail = presentationMode === 'docked' && collapsed;

  if (isCollapsedRail) {
    return (
      <section
        ref={paneRef}
        id="utility-inspector"
        className="flex min-h-0 min-w-0 flex-1 flex-col items-end bg-card px-[3px] pb-2"
        role="region"
        tabIndex={-1}
        aria-label={`Utility: ${utilityLabel}`}
        data-presentation-mode={presentationMode}
        data-collapsed="true"
        onFocusCapture={() => {
          hadFocusInsideRef.current = true;
        }}
        onBlurCapture={(event) => {
          const next = event.relatedTarget;
          if (next instanceof Node && !paneRef.current?.contains(next)) {
            hadFocusInsideRef.current = false;
          }
        }}
        onKeyDown={(event) => {
          if (event.key === 'Escape' && !event.defaultPrevented) {
            event.preventDefault();
            close();
          }
        }}
      >
        <div className="mb-1 flex h-[var(--pane-header-height)] min-h-[var(--pane-header-height)] w-full items-center justify-end">
          <Button
            variant="ghost"
            size="icon-sm"
            ref={expandButtonRef}
            className={`${RAIL_TOGGLE_CLASS} text-text-secondary hover:bg-control-hover hover:text-foreground`}
            type="button"
            aria-label="Expand Inspector"
            title="Expand Inspector"
            onClick={handleToggleCollapsed}
          >
            <ChevronLeft className="size-[18px]" strokeWidth={1.75} aria-hidden="true" />
          </Button>
        </div>
        <div
          className="grid w-[var(--rail-item-size)] justify-items-center gap-1"
          role="group"
          aria-label="Utility views"
        >
          <UtilityRailItem
            label="Song Details"
            active={utility.activeView === 'details'}
            icon={<FileMusic className="size-[var(--rail-icon-size)]" strokeWidth={1.6} />}
            onSelect={() => handleRailExpand('details')}
          />
          <UtilityRailItem
            label="Runtime"
            active={utility.activeView === 'diagnostics'}
            icon={<Activity className="size-[var(--rail-icon-size)]" strokeWidth={1.6} />}
            onSelect={() => handleRailExpand('diagnostics')}
          />
          <UtilityRailItem
            label="Network Inspector"
            active={utility.activeView === 'network'}
            icon={<Network className="size-[var(--rail-icon-size)]" strokeWidth={1.6} />}
            onSelect={() => handleRailExpand('network')}
          />
        </div>
      </section>
    );
  }

  return (
    <section
      ref={paneRef}
      id="utility-inspector"
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-card"
      role="region"
      tabIndex={-1}
      aria-label={`Utility: ${utilityLabel}`}
      data-presentation-mode={presentationMode}
      onFocusCapture={() => {
        hadFocusInsideRef.current = true;
      }}
      onBlurCapture={(event) => {
        const next = event.relatedTarget;
        if (next instanceof Node && !paneRef.current?.contains(next)) {
          hadFocusInsideRef.current = false;
        }
      }}
      onScrollCapture={(event) => {
        if (!(event.target instanceof HTMLElement)) return;
        if (event.target.hasAttribute('data-song-details')) {
          detailsScrollTopRef.current = event.target.scrollTop;
        } else if (event.target.closest('[data-slot="diagnostics-view"]')) {
          diagnosticsScrollTopRef.current[diagnosticsTab] = event.target.scrollTop;
        } else if (
          utility.activeView === 'network' &&
          event.target.matches('[data-slot="network-inspector-view"]')
        ) {
          networkScrollTopRef.current = event.target.scrollTop;
        }
      }}
      onKeyDown={(event) => {
        if (event.key === 'Escape' && !event.defaultPrevented) {
          event.preventDefault();
          close();
        }
      }}
    >
      <Tabs
        className={`flex min-h-0 flex-1 flex-col gap-0 ${presentationMode === 'docked' ? 'min-w-[280px]' : 'min-w-0'}`}
        value={utility.activeView}
        onValueChange={(value) => {
          if (value === 'details' || value === 'diagnostics' || value === 'network') {
            if (value !== 'network' && utility.activeView === 'network') rememberNetworkScroll();
            if (value === 'network') setNetworkViewMounted(true);
            setUtilityView(value);
          }
        }}
      >
        <UtilityHeader
          presentationMode={presentationMode}
          collapseButtonRef={collapseButtonRef}
          {...(onToggleCollapsed ? { onCollapse: handleToggleCollapsed } : {})}
          onClose={close}
        />
        <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
          <TabsContent className="flex min-h-0 min-w-0 flex-1" value="details">
            {utility.activeView === 'details' && <SongDetailsView useStore={useStore} />}
          </TabsContent>
          <TabsContent className="flex min-h-0 min-w-0 flex-1" value="diagnostics">
            {utility.activeView === 'diagnostics' && (
              <Suspense
                fallback={
                  <div
                    className="grid flex-1 place-items-center p-4 text-sm text-muted-foreground"
                    role="status"
                  >
                    Loading diagnostics…
                  </div>
                }
              >
                <DiagnosticsView
                  useStore={useStore}
                  activeTab={diagnosticsTab}
                  onActiveTabChange={setDiagnosticsTab}
                />
              </Suspense>
            )}
          </TabsContent>
          <TabsContent className="flex min-h-0 min-w-0 flex-1" value="network" keepMounted>
            {networkViewMounted && (
              <Suspense
                fallback={
                  <div
                    className="grid flex-1 place-items-center p-4 text-sm text-muted-foreground"
                    role="status"
                  >
                    Loading Network Inspector…
                  </div>
                }
              >
                <NetworkInspectorView
                  session={networkInspector}
                  {...(onGuideOpen ? { onGuideOpen } : {})}
                  active={utility.open && !collapsed && utility.activeView === 'network'}
                />
              </Suspense>
            )}
          </TabsContent>
        </div>
      </Tabs>
    </section>
  );
}
