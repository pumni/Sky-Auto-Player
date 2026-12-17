import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Bootstrap } from '../../bridge/DesktopBridge';
import { createMockBridge } from '../../bridge/mockBridge';
import type { WindowControls } from '../../platform/windowControls';
import { createDesktopStore } from '../../state/store';
import { AppTitleBar } from './AppTitleBar';

async function testBootstrap(): Promise<{
  bootstrap: Bootstrap;
  useStore: ReturnType<typeof createDesktopStore>;
}> {
  const bridge = createMockBridge();
  const useStore = createDesktopStore(bridge);
  await act(async () => useStore.getState().initialize());
  const bootstrap = useStore.getState().bootstrap;
  if (!bootstrap) throw new Error('mock bootstrap did not load');
  return { bootstrap, useStore };
}

describe('AppTitleBar', () => {
  afterEach(() => cleanup());

  it('exposes caption actions, search, and no version label', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    const minimize = vi.fn(async () => undefined);
    const toggleMaximize = vi.fn(async () => undefined);
    const close = vi.fn(async () => undefined);
    const controls: WindowControls = {
      minimize,
      toggleMaximize,
      close,
      isMaximized: vi.fn(async () => false),
      onResize: vi.fn(async () => () => undefined),
    };
    render(<AppTitleBar bootstrap={bootstrap} useStore={useStore} windowControls={controls} />);

    const titlebar = screen.getByRole('banner', { name: 'Sky Auto Player' });
    expect(titlebar).toHaveAttribute('data-update-available', 'true');
    expect(titlebar.querySelector('[data-tauri-drag-region="true"]')).toHaveAttribute(
      'data-tauri-drag-region',
      'true',
    );
    expect(screen.getByPlaceholderText('Search current source…')).toBeInTheDocument();
    expect(within(screen.getByRole('search')).getByText('Built-in')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Reload library' }).querySelector('svg')).toHaveClass(
      'lucide-refresh-cw',
    );
    expect(screen.getByRole('button', { name: 'Playback guide' }).querySelector('svg')).toHaveClass(
      'lucide-book-open',
    );
    const titlebarActions = [
      ...titlebar.querySelectorAll('[data-slot="titlebar-controls"] button'),
    ].map((button) => button.getAttribute('aria-label'));
    expect(titlebarActions.indexOf('Playback guide')).toBe(
      titlebarActions.indexOf('Reload library') + 1,
    );
    expect(screen.getByRole('button', { name: 'Minimize window' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Maximize window' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Close window' })).toBeInTheDocument();
    expect(screen.queryByText(`v${bootstrap.app_version}`)).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Minimize window' }));
    fireEvent.click(screen.getByRole('button', { name: 'Maximize window' }));
    fireEvent.click(screen.getByRole('button', { name: 'Close window' }));
    expect(minimize).toHaveBeenCalledOnce();
    expect(toggleMaximize).toHaveBeenCalledOnce();
    expect(close).toHaveBeenCalledOnce();
  });

  it('opens the playback guide from its titlebar action', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    const onGuideOpen = vi.fn();
    const controls: WindowControls = {
      minimize: async () => undefined,
      toggleMaximize: async () => undefined,
      close: async () => undefined,
      isMaximized: async () => false,
      onResize: async () => () => undefined,
    };
    render(
      <AppTitleBar
        bootstrap={bootstrap}
        useStore={useStore}
        windowControls={controls}
        onGuideOpen={onGuideOpen}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Playback guide' }));
    expect(onGuideOpen).toHaveBeenCalledOnce();
  });

  it('shows a subtle update indicator only when an update is available', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    const onUpdateOpen = vi.fn();
    const controls: WindowControls = {
      minimize: async () => undefined,
      toggleMaximize: async () => undefined,
      close: async () => undefined,
      isMaximized: async () => false,
      onResize: async () => () => undefined,
    };

    act(() => {
      useStore.setState({
        update: {
          ...useStore.getState().update,
          state: 'current',
          currentVersion: bootstrap.app_version,
          availableVersion: null,
          dialogOpen: false,
        },
      });
    });

    render(
      <AppTitleBar
        bootstrap={bootstrap}
        useStore={useStore}
        windowControls={controls}
        onUpdateOpen={onUpdateOpen}
      />,
    );
    expect(screen.queryByRole('button', { name: /Open update/ })).toBeNull();
    const titlebar = screen.getByRole('banner', { name: 'Sky Auto Player' });
    expect(titlebar).toHaveAttribute('data-update-available', 'false');

    act(() => {
      useStore.setState({
        update: {
          ...useStore.getState().update,
          state: 'available',
          availableVersion: '4.0.2',
        },
      });
    });

    const indicator = await screen.findByRole('button', { name: 'Open update 4.0.2' });
    expect(titlebar).toHaveAttribute('data-update-available', 'true');
    expect(indicator.querySelector('[data-update-indicator]')).toHaveAttribute(
      'aria-hidden',
      'true',
    );

    fireEvent.click(indicator);
    expect(onUpdateOpen).toHaveBeenCalledOnce();
    expect(useStore.getState().update.dialogOpen).toBe(true);

    act(() => {
      useStore.setState({
        update: {
          ...useStore.getState().update,
          state: 'current',
          availableVersion: null,
          dialogOpen: false,
        },
      });
    });
    expect(screen.queryByRole('button', { name: /Open update/ })).toBeNull();
  });

  it('refreshes the maximize state after resize', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    let maximized = false;
    let onResize: (() => void) | undefined;
    const controls: WindowControls = {
      minimize: async () => undefined,
      toggleMaximize: async () => {
        maximized = true;
      },
      close: async () => undefined,
      isMaximized: async () => maximized,
      onResize: async (listener) => {
        onResize = listener;
        return () => undefined;
      },
    };
    render(<AppTitleBar bootstrap={bootstrap} useStore={useStore} windowControls={controls} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Maximize window' })).toBeVisible(),
    );

    await act(async () => {
      await controls.toggleMaximize();
      onResize?.();
    });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Restore window' })).toBeVisible(),
    );

    await act(async () => {
      maximized = false;
      onResize?.();
    });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Maximize window' })).toBeVisible(),
    );
  });

  it('settles a delayed restore state after the first resize query', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
      frames.push(callback);
      return frames.length;
    });
    let onResize: (() => void) | undefined;
    const isMaximized = vi
      .fn<() => Promise<boolean>>()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true)
      .mockResolvedValueOnce(false);
    const controls: WindowControls = {
      minimize: async () => undefined,
      toggleMaximize: async () => undefined,
      close: async () => undefined,
      isMaximized,
      onResize: async (listener) => {
        onResize = listener;
        return () => undefined;
      },
    };

    render(<AppTitleBar bootstrap={bootstrap} useStore={useStore} windowControls={controls} />);
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Maximize window' })).toBeVisible(),
    );

    await act(async () => {
      onResize?.();
    });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Restore window' })).toBeVisible(),
    );

    await act(async () => {
      frames.shift()?.(0);
      frames.shift()?.(0);
    });
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Maximize window' })).toBeVisible(),
    );
    expect(isMaximized).toHaveBeenCalledTimes(3);
    vi.unstubAllGlobals();
  });

  it('properly cleans up onResize listener on unmount', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    let listenerCount = 0;
    const unsub = vi.fn(() => {
      listenerCount--;
    });
    const onResize = vi.fn(async () => {
      listenerCount++;
      return unsub;
    });
    const controls: WindowControls = {
      minimize: vi.fn(async () => undefined),
      toggleMaximize: vi.fn(async () => undefined),
      close: vi.fn(async () => undefined),
      isMaximized: vi.fn(async () => false),
      onResize,
    };

    const { unmount } = render(
      <AppTitleBar bootstrap={bootstrap} useStore={useStore} windowControls={controls} />,
    );

    await waitFor(() => expect(onResize).toHaveBeenCalled());
    unmount();

    expect(unsub).toHaveBeenCalled();
    expect(listenerCount).toBe(0);
  });

  it('handles rejections in window control promises without crashing or unhandled errors', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    const minimize = vi.fn(async () => {
      throw new Error('IPC minimize failed');
    });
    const toggleMaximize = vi.fn(async () => {
      throw new Error('IPC maximize failed');
    });
    const close = vi.fn(async () => {
      throw new Error('IPC close failed');
    });
    const isMaximized = vi.fn(async () => {
      throw new Error('IPC isMaximized failed');
    });
    const onResize = vi.fn(async () => {
      throw new Error('IPC onResize failed');
    });
    const controls: WindowControls = {
      minimize,
      toggleMaximize,
      close,
      isMaximized,
      onResize,
    };

    render(<AppTitleBar bootstrap={bootstrap} useStore={useStore} windowControls={controls} />);

    // Clicking buttons should not throw uncaught errors
    fireEvent.click(screen.getByRole('button', { name: 'Minimize window' }));
    fireEvent.click(screen.getByRole('button', { name: 'Maximize window' }));
    fireEvent.click(screen.getByRole('button', { name: 'Close window' }));

    expect(minimize).toHaveBeenCalledOnce();
    expect(toggleMaximize).toHaveBeenCalledOnce();
    expect(close).toHaveBeenCalledOnce();
  });

  it('cleans up delayed onResize registration if component unmounts before onResize resolves', async () => {
    const { bootstrap, useStore } = await testBootstrap();
    let resolveRegistration!: (cleanup: () => void) => void;
    const unsub = vi.fn();
    const onResize = vi.fn(
      () =>
        new Promise<() => void>((resolve) => {
          resolveRegistration = resolve;
        }),
    );
    const controls: WindowControls = {
      minimize: vi.fn(async () => undefined),
      toggleMaximize: vi.fn(async () => undefined),
      close: vi.fn(async () => undefined),
      isMaximized: vi.fn(async () => false),
      onResize,
    };

    const { unmount } = render(
      <AppTitleBar bootstrap={bootstrap} useStore={useStore} windowControls={controls} />,
    );

    // Unmount before onResize promise resolves
    unmount();

    // Now onResize resolves
    await act(async () => {
      resolveRegistration(unsub);
    });

    // unsub must have been called because component was already disposed!
    expect(unsub).toHaveBeenCalledOnce();
  });
});
