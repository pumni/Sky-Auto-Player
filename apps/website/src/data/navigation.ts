import type { Locale } from './site';

/**
 * Route and navigation model for the global shell.
 *
 * Localization for chrome lives here, not in homepage copy, so the header and
 * footer stay identical across every route and locale.
 */
export interface NavCopy {
  /** Accessible name for the brand link, e.g. "Sky Auto Player — home". */
  brandLabel: string;
  guides: string;
  faq: string;
  /** Accessible name for the GitHub icon link. */
  githubLabel: string;
  github: string;
  download: string;
  downloadLabel: string;
  /**
   * Accessible name for the locale link. The visible label is the language the
   * reader is already in (EN or VI); this name restates that visible text so
   * the name always contains the label (WCAG 2.5.3), then states the target
   * language the link switches to.
   */
  localeLabel: string;
  /**
   * Visible label of the locale link: the *current* language code, which is
   * what the reader is already reading. The target is communicated by the
   * accessible name and `hreflang`.
   */
  localeShort: string;
  openMenu: string;
  closeMenu: string;
  primaryNav: string;
  skipToContent: string;
  footerNav: string;
  footer: {
    tagline: string;
    releases: string;
    guides: string;
    faq: string;
    source: string;
    license: string;
    issues: string;
  };
}

export const NAV_COPY: Record<Locale, NavCopy> = {
  en: {
    brandLabel: 'Sky Auto Player — home',
    guides: 'Guides',
    faq: 'FAQ',
    githubLabel: 'GitHub repository (opens in a new tab)',
    github: 'GitHub',
    download: 'Download',
    downloadLabel: 'Download for Windows from GitHub Releases',
    localeLabel: 'EN — switch to Vietnamese',
    localeShort: 'EN',
    openMenu: 'Open navigation',
    closeMenu: 'Close navigation',
    primaryNav: 'Primary navigation',
    skipToContent: 'Skip to content',
    footerNav: 'Footer links',
    footer: {
      tagline:
        'Open source under GNU GPL v3.0 · An unofficial community project for Sky musicians.',
      releases: 'Releases',
      guides: 'Guides',
      faq: 'FAQ',
      source: 'Source',
      license: 'License',
      issues: 'Issues',
    },
  },
  vi: {
    brandLabel: 'Sky Auto Player — trang chủ',
    guides: 'Hướng dẫn',
    faq: 'FAQ',
    githubLabel: 'Kho mã nguồn GitHub (mở tab mới)',
    github: 'GitHub',
    download: 'Tải xuống',
    downloadLabel: 'Tải xuống cho Windows từ GitHub Releases',
    localeLabel: 'VI — chuyển sang tiếng Anh',
    localeShort: 'VI',
    openMenu: 'Mở điều hướng',
    closeMenu: 'Đóng điều hướng',
    primaryNav: 'Điều hướng chính',
    skipToContent: 'Chuyển đến nội dung chính',
    footerNav: 'Liên kết chân trang',
    footer: {
      tagline:
        'Mã nguồn mở theo GNU GPL v3.0 · Dự án cộng đồng không chính thức cho người chơi nhạc Sky.',
      releases: 'Bản phát hành',
      guides: 'Hướng dẫn',
      faq: 'FAQ',
      source: 'Mã nguồn',
      license: 'Giấy phép',
      issues: 'Báo lỗi',
    },
  },
};
