import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBridge } from '../../bridge/mockBridge';
import { NetworkInspectorView } from './NetworkInspectorView';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('NetworkInspectorView lifecycle', () => {
  it('opens the offline Playback Guide from the connection quality section', () => {
    const onGuideOpen = vi.fn();
    render(<NetworkInspectorView bridge={createMockBridge()} onGuideOpen={onGuideOpen} active />);

    fireEvent.click(screen.getByRole('button', { name: 'Open Playback Guide' }));
    expect(onGuideOpen).toHaveBeenCalledOnce();
  });

  it('starts only after an explicit request and stops when the view becomes inactive', async () => {
    const bridge = createMockBridge();
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const view = render(<NetworkInspectorView bridge={bridge} active />);

    expect(networkStart).not.toHaveBeenCalled();
    expect(networkSnapshot).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(networkStart).toHaveBeenCalledOnce());
    expect(await screen.findByRole('button', { name: 'Stop inspection' })).toBeInTheDocument();
    expect(networkSnapshot).not.toHaveBeenCalled();

    view.rerender(<NetworkInspectorView bridge={bridge} active={false} />);
    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: expect.any(String) }),
    );
  });

  it('stops its native session when the webview is hidden or the view unmounts', async () => {
    const bridge = createMockBridge();
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const view = render(<NetworkInspectorView bridge={bridge} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Stop inspection' })).toBeInTheDocument(),
    );

    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    await act(async () => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await waitFor(() => expect(networkStop).toHaveBeenCalledOnce());

    view.unmount();
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('stops the session on component unmount', async () => {
    const bridge = createMockBridge();
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const view = render(<NetworkInspectorView bridge={bridge} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Stop inspection' })).toBeInTheDocument(),
    );

    view.unmount();
    await waitFor(() => expect(networkStop).toHaveBeenCalledOnce());
  });
});
