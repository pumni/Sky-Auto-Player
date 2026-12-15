import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const openUrlMock = vi.hoisted(() => vi.fn().mockResolvedValue(undefined));

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: openUrlMock }));

import { EXTERNAL_URLS } from '../../platform/externalLinks';
import { PlaybackGuideDialog } from './PlaybackGuideDialog';

describe('PlaybackGuideDialog', () => {
  beforeEach(() => openUrlMock.mockClear());

  it('renders the approved offline copy and opens links only on user activation', async () => {
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    expect(screen.getByRole('heading', { name: 'Playback Guide' })).toBeInTheDocument();
    expect(screen.getByText(/maintain a stable 60 FPS/)).toBeInTheDocument();
    expect(screen.getByText(/Timing Margin: 0 ms/)).toBeInTheDocument();
    expect(openUrlMock).not.toHaveBeenCalled();

    const links = [
      screen.getByRole('link', { name: /Official Steam system requirements/ }),
      screen.getByRole('link', { name: /FAST.com/ }),
      screen.getByRole('link', { name: /Cloudflare Speed Test/ }),
      screen.getByRole('link', { name: /Waveform Bufferbloat Test/ }),
    ];
    expect(links).toHaveLength(4);
    for (const link of links) {
      expect(link).not.toHaveAttribute('href');
      fireEvent.click(link);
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

  it('activates focused links with Enter and Space without creating WebView destinations', async () => {
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    const link = screen.getByRole('link', { name: /Official Steam system requirements/ });
    const middleClick = new MouseEvent('auxclick', { button: 1, bubbles: true, cancelable: true });
    fireEvent(link, middleClick);
    expect(middleClick.defaultPrevented).toBe(true);
    fireEvent.contextMenu(link);
    expect(openUrlMock).not.toHaveBeenCalled();

    link.focus();
    fireEvent.keyDown(link, { key: 'Enter' });
    await vi.waitFor(() => expect(openUrlMock).toHaveBeenCalledWith(EXTERNAL_URLS.steam));
    openUrlMock.mockClear();
    fireEvent.keyDown(link, { key: ' ' });
    await vi.waitFor(() => expect(openUrlMock).toHaveBeenCalledWith(EXTERNAL_URLS.steam));
  });

  it('reports opener failures while keeping the guide readable', async () => {
    openUrlMock.mockRejectedValueOnce(new Error('blocked'));
    render(<PlaybackGuideDialog open onOpenChange={() => undefined} />);
    fireEvent.click(screen.getByRole('link', { name: /FAST.com/ }));
    expect(await screen.findByRole('status')).toHaveTextContent(EXTERNAL_URLS.fast);
    expect(screen.getByRole('heading', { name: 'Playback Guide' })).toBeInTheDocument();
  });
});
