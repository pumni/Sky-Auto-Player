import { StrictMode } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBridge } from '../../bridge/mockBridge';
import type { NetworkStart } from '../../bridge/DesktopBridge';
import { NetworkInspectorView } from './NetworkInspectorView';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise;
  });
  return { promise, resolve };
}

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

  it('resets diagnostic consent when the selected adapter or session changes', async () => {
    const bridge = createMockBridge();
    const initial = await bridge.networkStart();
    vi.spyOn(bridge, 'networkStart').mockResolvedValueOnce({
      ...initial,
      snapshot: {
        ...initial.snapshot,
        status: 'available',
        adapterStatus: 'available',
        adapters: [
          {
            id: 'luid-10',
            interfaceIndex: 3,
            name: 'Test adapter',
            status: 'up',
            linkSpeedBps: 1_000_000,
            addresses: [{ address: '192.0.2.2', family: 'IPv4', prefixLength: 24 }],
            gateways: [],
            defaultGateways: [{ address: '192.0.2.1', family: 'IPv4', prefixLength: null }],
          },
        ],
      },
    });
    const view = render(<NetworkInspectorView bridge={bridge} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    const target = screen.getByLabelText('Optional diagnostic target (literal IP only)');
    const consent = screen.getByRole('checkbox', { name: /I confirm I’m authorized/ });
    fireEvent.change(target, { target: { value: '198.51.100.8' } });
    fireEvent.click(consent);
    expect(consent).toBeChecked();

    fireEvent.click(screen.getByRole('combobox', { name: 'Choose a network adapter' }));
    fireEvent.click(await screen.findByRole('option', { name: /Test adapter/ }));
    await waitFor(() => {
      expect(target).toHaveValue('');
      expect(consent).not.toBeChecked();
    });

    fireEvent.change(target, { target: { value: '198.51.100.8' } });
    fireEvent.click(consent);
    expect(consent).toBeChecked();
    fireEvent.click(screen.getByRole('button', { name: 'Stop inspection' }));
    await screen.findByRole('button', { name: 'Start inspection' });
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });
    await waitFor(() => {
      expect(target).toHaveValue('');
      expect(consent).not.toBeChecked();
    });

    view.unmount();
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

  it('stops on pagehide even while the document still reports visible', async () => {
    const bridge = createMockBridge();
    const networkStop = vi.spyOn(bridge, 'networkStop');
    render(<NetworkInspectorView bridge={bridge} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');

    await act(async () => {
      window.dispatchEvent(new Event('pagehide'));
    });
    await waitFor(() => expect(networkStop).toHaveBeenCalledOnce());
  });

  it('retires a late native start when the inspector becomes inactive', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const startGate = deferred<NetworkStart>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(startGate.promise);
    const networkStop = vi
      .spyOn(bridge, 'networkStop')
      .mockResolvedValue({ sessionId: nativeStart.sessionId, stopped: true });
    const view = render(<NetworkInspectorView bridge={bridge} active />);

    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(bridge.networkStart).toHaveBeenCalledOnce());
    view.rerender(<NetworkInspectorView bridge={bridge} active={false} />);
    startGate.resolve(nativeStart);

    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: nativeStart.sessionId }),
    );
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('retires a late native start when the document is minimized or hidden', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const startGate = deferred<NetworkStart>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(startGate.promise);
    const networkStop = vi
      .spyOn(bridge, 'networkStop')
      .mockResolvedValue({ sessionId: nativeStart.sessionId, stopped: true });
    render(<NetworkInspectorView bridge={bridge} active />);

    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(bridge.networkStart).toHaveBeenCalledOnce());
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    await act(async () => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
    startGate.resolve(nativeStart);

    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: nativeStart.sessionId }),
    );
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('retires a late native start after StrictMode cleanup on pagehide while visible', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const startGate = deferred<NetworkStart>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(startGate.promise);
    const networkStop = vi
      .spyOn(bridge, 'networkStop')
      .mockResolvedValue({ sessionId: nativeStart.sessionId, stopped: true });
    const view = render(
      <StrictMode>
        <NetworkInspectorView bridge={bridge} active />
      </StrictMode>,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(bridge.networkStart).toHaveBeenCalledOnce());
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');
    await act(async () => {
      window.dispatchEvent(new Event('pagehide'));
    });
    view.unmount();
    startGate.resolve(nativeStart);

    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: nativeStart.sessionId }),
    );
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
