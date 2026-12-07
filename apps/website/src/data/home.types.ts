import type { Locale } from './site';

export interface HomeContent {
  locale: Locale;
  downloadCta: string;
  seo: { title: string; description: string };
  hero: {
    eyebrow: string;
    titleStart: string;
    titleEnd: string;
    description: string;
    secondaryCta: string;
    meta: string;
    riskNote: string;
  };
  product: {
    title: string;
    fullSizeLabel: string;
    captureNote: string;
    features: readonly [
      { title: string; description: string },
      { title: string; description: string },
    ];
    shot: {
      alt: string;
      caption: string;
      src: string;
      width: number;
      height: number;
    };
  };
  quickStart: {
    eyebrow: string;
    title: string;
    description: string;
    items: { title: string; description: string }[];
    setupGuideLabel: string;
    setupGuideHref: string;
    formatsLabel: string;
    formats: readonly string[];
    formatsNote: string;
    formatsLinkLabel: string;
    formatsHref: string;
  };
  playback: {
    kicker: string;
    demoTitle: string;
    title: string;
    description: string;
    dryRunTitle: string;
    dryRunNote: string;
    eventTypes: { chord: string; note: string; hold: string };
    controlsLabel: string;
    play: string;
    resume: string;
    pause: string;
    replay: string;
    previous: string;
    next: string;
    progressLabel: string;
    keyboardLabel: string;
    initialStatus: string;
    playingStatus: string;
    pausedStatus: string;
    completeStatus: string;
    manualOnly: string;
    demoNote: string;
    timingLinkLabel: string;
    secondsAbbreviation: string;
  };
  trust: {
    beforeDownloadTitle: string;
    beforeDownloadDescription: string;
    title: string;
    platformSummary: string;
    releaseLinkLabel: string;
    releaseDestinationNote: string;
    installationTitle: string;
    installerGuidance: string;
    installerSuffix: string;
    signatureNote: string;
    installScope: string;
    signingValue: string;
    safetyNote: string;
    safetyBoundary: string;
    safetyRisk: string;
    safetyTitle: string;
    safetyLink: string;
    supportLabel: string;
    supportDescription: string;
    supportLinks: ReadonlyArray<{ label: string; description: string; href: string }>;
  };
}
