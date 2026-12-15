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

    fireEvent.click(screen.getByRole('link', { name: /Official Steam system requirements/ }));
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
