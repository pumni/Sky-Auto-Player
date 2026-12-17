import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

afterEach(cleanup);

const openUrlMock = vi.hoisted(() => vi.fn().mockResolvedValue(undefined));

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: openUrlMock }));

import { EXTERNAL_URLS } from '../../platform/externalLinks';
import { PlaybackGuideDialog } from './PlaybackGuideDialog';

describe('PlaybackGuideDialog', () => {
  beforeEach(() => openUrlMock.mockClear());

  it('renders the approved offline copy and opens links only on user activation', async () => {
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    expect(screen.getByRole('heading', { name: 'Playback Guide' })).toBeInTheDocument();
    expect(
      screen.getByText('Music clear for you but not for others? Try these settings.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Meet Sky’s recommended PC requirements and keep the game at a stable 60 FPS.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('Timing Margin')).toBeInTheDocument();
    expect(screen.getByText('0 µs')).toBeInTheDocument();
    expect(screen.getByText(/bufferbloat grade of A or B/)).toBeInTheDocument();
    expect(screen.getByText(/Use the English keyboard layout while playing/)).toBeInTheDocument();
    expect(screen.getAllByRole('region', { name: 'Playback guide recommendations' })).toHaveLength(
      1,
    );
    expect(document.querySelectorAll('[data-slot="scroll-area-viewport"]')).toHaveLength(1);
    expect(openUrlMock).not.toHaveBeenCalled();

    const actions = [
      screen.getByRole('button', { name: /Steam system requirements/ }),
      screen.getByRole('button', { name: 'FAST.com — Speed' }),
      screen.getByRole('button', { name: 'Cloudflare — Latency & jitter' }),
      screen.getByRole('button', { name: 'Waveform — Bufferbloat' }),
    ];
    expect(actions).toHaveLength(4);
    for (const action of actions) {
      expect(action).toHaveAttribute('type', 'button');
      expect(action).not.toHaveAttribute('href');
      fireEvent.click(action);
    }
    await vi.waitFor(() => {
      expect(openUrlMock.mock.calls).toEqual([
        [EXTERNAL_URLS.steam],
        [EXTERNAL_URLS.fast],
        [EXTERNAL_URLS.cloudflare],
        [EXTERNAL_URLS.waveform],
      ]);
    });
  });

  it('uses native buttons without adding a WebView destination or custom link keyboard emulation', async () => {
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    const action = screen.getByRole('button', { name: /Steam system requirements/ });
    expect(action).toHaveAttribute('type', 'button');
    expect(action).not.toHaveAttribute('href');
    action.focus();
    expect(action).toHaveFocus();
    fireEvent.click(action);
    await vi.waitFor(() => expect(openUrlMock).toHaveBeenCalledWith(EXTERNAL_URLS.steam));
    openUrlMock.mockClear();

    fireEvent.contextMenu(action);
    expect(openUrlMock).not.toHaveBeenCalled();
  });

  it('reports opener failures while keeping the guide readable', async () => {
    openUrlMock.mockRejectedValueOnce(new Error('blocked'));
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    fireEvent.click(screen.getByRole('button', { name: /FAST.com/ }));
    expect(await screen.findByRole('alert')).toHaveTextContent(EXTERNAL_URLS.fast);
    expect(screen.getByRole('button', { name: /FAST.com/ })).toHaveAttribute('aria-describedby');
    expect(screen.getByRole('heading', { name: 'Playback Guide' })).toBeInTheDocument();
  });

  it('clears a link error when the user retries successfully', async () => {
    openUrlMock.mockRejectedValueOnce(new Error('blocked'));
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    const link = screen.getByRole('button', { name: /FAST.com/ });
    fireEvent.click(link);
    expect(await screen.findByRole('alert')).toBeInTheDocument();

    fireEvent.click(link);
    await vi.waitFor(() => {
      expect(screen.queryByRole('alert')).toBeNull();
      expect(link).not.toHaveAttribute('aria-describedby');
    });
  });

  it('fences a late opener failure after the guide closes and reopens', async () => {
    let rejectOpen!: (error: Error) => void;
    openUrlMock.mockReturnValueOnce(
      new Promise<void>((_resolve, reject) => {
        rejectOpen = reject;
      }),
    );
    const onOpenChange = vi.fn();
    const view = render(<PlaybackGuideDialog open onOpenChange={onOpenChange} />);
    fireEvent.click(screen.getByRole('button', { name: /FAST.com/ }));
    view.rerender(<PlaybackGuideDialog open={false} onOpenChange={onOpenChange} />);
    view.rerender(<PlaybackGuideDialog open onOpenChange={onOpenChange} />);
    rejectOpen(new Error('late failure'));
    await Promise.resolve();
    expect(screen.queryByRole('alert')).toBeNull();
  });
});
