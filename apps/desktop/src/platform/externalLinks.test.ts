import { beforeEach, describe, expect, it, vi } from 'vitest';

const openUrlMock = vi.hoisted(() => vi.fn().mockResolvedValue(undefined));

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: openUrlMock }));

import { EXTERNAL_URLS, isAllowedExternalUrl, openExternalUrl } from './externalLinks';

describe('external link boundary', () => {
  beforeEach(() => openUrlMock.mockClear());

  it('opens only exact approved destinations through the system opener', async () => {
    await openExternalUrl(EXTERNAL_URLS.steam);
    await openExternalUrl(EXTERNAL_URLS.fast);
    await openExternalUrl(EXTERNAL_URLS.cloudflare);
    await openExternalUrl(EXTERNAL_URLS.waveform);
    expect(openUrlMock.mock.calls).toEqual([
      [EXTERNAL_URLS.steam],
      [EXTERNAL_URLS.fast],
      [EXTERNAL_URLS.cloudflare],
      [EXTERNAL_URLS.waveform],
    ]);
    expect(isAllowedExternalUrl(EXTERNAL_URLS.project)).toBe(true);
  });

  it('rejects modified or arbitrary URLs before invoking the opener', async () => {
    await expect(openExternalUrl('https://fast.com.evil.example/')).rejects.toThrow('not approved');
    await expect(openExternalUrl('javascript:alert(1)')).rejects.toThrow('not approved');
    expect(isAllowedExternalUrl('https://fast.com/?extra=1')).toBe(false);
    expect(openUrlMock).not.toHaveBeenCalled();
  });
});
