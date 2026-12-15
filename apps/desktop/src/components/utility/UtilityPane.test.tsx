import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useRef, useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBridge } from '../../bridge/mockBridge';
import { createDesktopStore } from '../../state/store';
import { NetworkInspectorSession } from './NetworkInspectorSession';
import { UtilityPane } from './UtilityPane';

type DesktopStore = ReturnType<typeof createDesktopStore>;

function useNetworkOwner() {
  const [bridge] = useState(createMockBridge);
  const [networkInspector] = useState(() => new NetworkInspectorSession(bridge));
  return networkInspector;
}

function Fixture({ store, onGuideOpen }: { store: DesktopStore; onGuideOpen?: () => void }) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const networkInspector = useNetworkOwner();
  return (
    <>
      <button ref={triggerRef} type="button">
        Utility trigger
      </button>
      <UtilityPane
        networkInspector={networkInspector}
        {...(onGuideOpen ? { onGuideOpen } : {})}
        presentationMode="docked"
        utilityTriggerRef={triggerRef}
        useStore={store}
      />
    </>
  );
}

function createOpenStore() {
  const store = createDesktopStore(createMockBridge());
  act(() => store.getState().openUtility('details'));
  return store;
}

afterEach(cleanup);

describe('UtilityPane', () => {
  it('navigates the utility views through Base UI tabs and loads Diagnostics lazily', async () => {
    const store = createOpenStore();
    render(<Fixture store={store} />);

    expect(screen.getByRole('region', { name: 'Utility: Song Details' })).toBeInTheDocument();
    const detailsTab = screen.getByRole('tab', { name: 'Details' });
    expect(detailsTab).toHaveAttribute('aria-selected', 'true');

    fireEvent.click(screen.getByRole('tab', { name: 'Runtime' }));

    expect(store.getState().utility.activeView).toBe('diagnostics');
    expect(await screen.findByRole('tab', { name: 'Performance' })).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Utility: Diagnostics' })).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: 'Runtime' })).toHaveAttribute('aria-selected', 'true');
  });

  it('opens Network Inspector without a selected song and links to the Playback Guide', async () => {
    const store = createOpenStore();
    const onGuideOpen = vi.fn();
    render(<Fixture store={store} onGuideOpen={onGuideOpen} />);

    fireEvent.click(screen.getByRole('tab', { name: 'Network' }));
    await waitFor(() => expect(store.getState().utility.activeView).toBe('network'));
    expect(await screen.findByText('Not observed yet')).toBeInTheDocument();
    expect(screen.getByText(/Game payloads and process memory are not read/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Open Playback Guide' }));
    expect(onGuideOpen).toHaveBeenCalledOnce();
  });

  it('keeps keyboard tab selection and close focus restoration intact', async () => {
    const store = createOpenStore();
    render(<Fixture store={store} />);

    const detailsTab = screen.getByRole('tab', { name: 'Details' });
    detailsTab.focus();
    fireEvent.keyDown(detailsTab, { key: 'ArrowRight' });

    await waitFor(() => expect(store.getState().utility.activeView).toBe('diagnostics'));
    const selectedRuntimeTab = screen.getByRole('tab', { name: 'Runtime' });
    expect(selectedRuntimeTab).toHaveAttribute('aria-selected', 'true');
    expect(selectedRuntimeTab).toHaveFocus();

    fireEvent.keyDown(selectedRuntimeTab, { key: 'ArrowLeft' });

    await waitFor(() => expect(store.getState().utility.activeView).toBe('details'));
    expect(screen.getByRole('tab', { name: 'Details' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('tab', { name: 'Details' })).toHaveFocus();

    const region = screen.getByRole('region', { name: 'Utility: Song Details' });
    fireEvent.keyDown(region, { key: 'Escape' });

    await waitFor(() => expect(store.getState().utility.open).toBe(false));
    expect(screen.queryByRole('region', { name: 'Utility: Song Details' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Utility trigger' })).toHaveFocus();
  });

  it('uses Collapse Inspector in docked mode and renders a symmetric 48px icon rail when collapsed', () => {
    const store = createOpenStore();
    let collapsed = false;
    function CollapsibleFixture({ isCollapsed }: { isCollapsed: boolean }) {
      const triggerRef = useRef<HTMLButtonElement>(null);
      const networkInspector = useNetworkOwner();
      return (
        <>
          <button ref={triggerRef} type="button">
            Utility trigger
          </button>
          <UtilityPane
            networkInspector={networkInspector}
            presentationMode="docked"
            collapsed={isCollapsed}
            onToggleCollapsed={() => {
              collapsed = !collapsed;
            }}
            onExpand={() => {
              collapsed = false;
            }}
            utilityTriggerRef={triggerRef}
            useStore={store}
          />
        </>
      );
    }

    const { rerender } = render(<CollapsibleFixture isCollapsed={false} />);
    const collapseButton = screen.getByRole('button', { name: 'Collapse Inspector' });
    expect(screen.queryByRole('button', { name: 'Close utility' })).toBeNull();
    fireEvent.click(collapseButton);
    expect(collapsed).toBe(true);

    rerender(<CollapsibleFixture isCollapsed={true} />);
    expect(screen.getByRole('button', { name: 'Expand Inspector' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Song Details' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    const runtimeTile = screen.getByRole('button', { name: 'Runtime' });
    expect(runtimeTile).toHaveAttribute('aria-pressed', 'false');
    const networkTile = screen.getByRole('button', { name: 'Network Inspector' });
    expect(networkTile).toHaveAttribute('aria-pressed', 'false');

    fireEvent.click(networkTile);
    expect(collapsed).toBe(false);
    expect(store.getState().utility.activeView).toBe('network');

    collapsed = true;
    rerender(<CollapsibleFixture isCollapsed={true} />);
    fireEvent.click(screen.getByRole('button', { name: 'Runtime' }));
    expect(collapsed).toBe(false);
    expect(store.getState().utility.activeView).toBe('diagnostics');
  });

  it('keeps Close utility button in overlay mode', async () => {
    const store = createOpenStore();
    function OverlayFixture() {
      const triggerRef = useRef<HTMLButtonElement>(null);
      const networkInspector = useNetworkOwner();
      return (
        <>
          <button ref={triggerRef} type="button">
            Utility trigger
          </button>
          <UtilityPane
            networkInspector={networkInspector}
            presentationMode="overlay"
            collapsed={true}
            onToggleCollapsed={() => {}}
            utilityTriggerRef={triggerRef}
            useStore={store}
          />
        </>
      );
    }

    render(<OverlayFixture />);
    expect(screen.queryByRole('button', { name: 'Collapse Inspector' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Close utility' }));
    await waitFor(() => expect(store.getState().utility.open).toBe(false));
  });

  it('restores focus to Expand Inspector button when collapsing and to Collapse Inspector button when expanding', async () => {
    const store = createOpenStore();
    function InteractiveCollapsible() {
      const [isCollapsed, setIsCollapsed] = useState(false);
      const triggerRef = useRef<HTMLButtonElement>(null);
      const networkInspector = useNetworkOwner();
      return (
        <>
          <button ref={triggerRef} type="button">
            Outside element
          </button>
          <UtilityPane
            networkInspector={networkInspector}
            presentationMode="docked"
            collapsed={isCollapsed}
            onToggleCollapsed={() => setIsCollapsed((prev) => !prev)}
            onExpand={() => setIsCollapsed(false)}
            utilityTriggerRef={triggerRef}
            useStore={store}
          />
        </>
      );
    }

    render(<InteractiveCollapsible />);
    const collapseButton = screen.getByRole('button', { name: 'Collapse Inspector' });
    collapseButton.focus();
    expect(collapseButton).toHaveFocus();

    fireEvent.click(collapseButton);

    const expandButton = await screen.findByRole('button', { name: 'Expand Inspector' });
    expect(expandButton).toHaveFocus();

    fireEvent.click(expandButton);

    const reExpandedCollapseButton = await screen.findByRole('button', {
      name: 'Collapse Inspector',
    });
    expect(reExpandedCollapseButton).toHaveFocus();
  });

  it('does not steal focus when collapsed prop changes without focus inside inspector', async () => {
    const store = createOpenStore();
    function ExternalToggleFixture({ isCollapsed }: { isCollapsed: boolean }) {
      const triggerRef = useRef<HTMLButtonElement>(null);
      const networkInspector = useNetworkOwner();
      return (
        <>
          <button ref={triggerRef} type="button">
            Outside element
          </button>
          <UtilityPane
            networkInspector={networkInspector}
            presentationMode="docked"
            collapsed={isCollapsed}
            onToggleCollapsed={() => {}}
            onExpand={() => {}}
            utilityTriggerRef={triggerRef}
            useStore={store}
          />
        </>
      );
    }

    const { rerender } = render(<ExternalToggleFixture isCollapsed={false} />);
    const outsideBtn = screen.getByRole('button', { name: 'Outside element' });
    outsideBtn.focus();
    expect(outsideBtn).toHaveFocus();

    rerender(<ExternalToggleFixture isCollapsed={true} />);
    expect(screen.getByRole('button', { name: 'Expand Inspector' })).toBeInTheDocument();
    expect(outsideBtn).toHaveFocus();
  });
});
