import { openUrl } from '@tauri-apps/plugin-opener';

export const EXTERNAL_URLS = {
  koFi: 'https://ko-fi.com/pumni',
  paypal: 'https://www.paypal.com/paypalme/pe4ce28',
  project: 'https://github.com/pumni/Sky-Auto-Player',
  steam: 'https://store.steampowered.com/app/2325290/',
  fast: 'https://fast.com/',
  cloudflare: 'https://speed.cloudflare.com/',
  waveform: 'https://www.waveform.com/tools/bufferbloat',
} as const;

export type ExternalUrl = (typeof EXTERNAL_URLS)[keyof typeof EXTERNAL_URLS];

const ALLOWED_EXTERNAL_URLS = new Set<string>(Object.values(EXTERNAL_URLS));

/** Open one exact approved destination in the system browser. */
export async function openExternalUrl(url: string): Promise<void> {
  if (!ALLOWED_EXTERNAL_URLS.has(url)) {
    throw new Error('This external destination is not approved.');
  }
  await openUrl(url);
}

export function isAllowedExternalUrl(url: string): url is ExternalUrl {
  return ALLOWED_EXTERNAL_URLS.has(url);
}
