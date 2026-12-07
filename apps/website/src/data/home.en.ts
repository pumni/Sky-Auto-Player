import type { HomeContent } from './home.types';

export const homeEn: HomeContent = {
  locale: 'en',
  downloadCta: 'Download for Windows',
  seo: {
    title: 'Sky Auto Player — Music Sheet Player for Sky on Windows 11',
    description:
      'A free, open-source music sheet player for Sky on Windows 11. Bring your own sheets or choose from the built-in song library.',
  },
  hero: {
    eyebrow: 'Free and open source',
    titleStart: 'Your music',
    titleEnd: 'in Sky',
    description:
      'Automatically play music in Sky: Children of the Light. Choose a built-in song or import your own sheet.',
    secondaryCta: 'Get started',
    meta: 'Windows 11 x64 · GitHub Releases',
    riskNote: 'Unofficial project. Automated playback may conflict with Sky’s Terms of Service.',
  },
  product: {
    title: 'Explore the player',
    fullSizeLabel: 'View full size',
    captureNote: 'Sample data · Browser preview, not a native capture',
    features: [
      {
        title: 'Bring your own sheets',
        description:
          'Import compatible files or folders into playlists. Your original files stay where they are.',
      },
      {
        title: 'Check compatibility before playing',
        description:
          'Inspect sheet details, choose supported tracks or pitch where available, and review possible conversion losses.',
      },
    ],
    shot: {
      alt: 'Browser mock preview of the desktop Workbench window with the Library Navigator, Track Browser and docked Inspector open together, showing the selected example song Blue Bird and its sheet details.',
      caption: 'Browse songs and inspect sheet details in one workspace.',
      src: '/assets/images/desktop-workbench-expanded-browser-preview-1366x768.webp',
      width: 1366,
      height: 768,
    },
  },
  playback: {
    kicker: 'Playback & timing',
    demoTitle: 'Playback demo',
    title: 'Make the timing yours',
    description: 'Play notes, chords and holds from the sheet. Adjust tempo and key-hold duration.',
    dryRunTitle: 'Try your settings first',
    dryRunNote:
      'In the desktop app, Test playback (no input) runs a preview without sending key presses.',
    eventTypes: { chord: 'Chord', note: 'Note', hold: 'Hold' },
    controlsLabel: 'Playback demonstration controls',
    play: 'Run demo',
    resume: 'Continue phrase',
    pause: 'Pause phrase',
    replay: 'Replay phrase',
    previous: 'Previous event',
    next: 'Next event',
    progressLabel: 'Phrase timeline progress',
    keyboardLabel: 'Keys',
    initialStatus: 'Ready. The phrase contains a chord, a note, and a held note.',
    playingStatus: 'Playing',
    pausedStatus: 'Paused',
    completeStatus: 'Phrase complete. No keys are active.',
    manualOnly: 'Reduced motion is on. Use Previous and Next to step through the phrase.',
    demoNote: '2.6-second visual demo. No audio or in-game timing measurement.',
    timingLinkLabel: 'How timing works',
    secondsAbbreviation: 's',
  },
  quickStart: {
    eyebrow: 'Getting started',
    title: 'From sheet to song',
    description: 'Set up the player, choose your music and start playing in Sky.',
    items: [
      {
        title: 'Install',
        description: 'Install the stable Windows release from the official GitHub Releases page.',
      },
      {
        title: 'Choose a song',
        description: 'Choose from the built-in library or import a compatible music sheet.',
      },
      {
        title: 'Play in Sky',
        description:
          'Open a compatible 15-key instrument in Sky. Press Play in the app, then return focus to Sky.',
      },
    ],
    setupGuideLabel: 'Read the setup guide',
    setupGuideHref: '/guides/windows-setup/',
    formatsLabel: 'Supported sheet formats',
    formats: ['.json', '.skysheet', '.txt'],
    formatsNote: 'TXT files must contain compatible JSON.',
    formatsLinkLabel: 'Read the format guide',
    formatsHref: '/guides/sheet-formats/',
  },
  trust: {
    beforeDownloadTitle: 'Before you download',
    beforeDownloadDescription:
      'Know which installer to use and understand the limits of automated playback.',
    title: 'Ready to play?',
    platformSummary: 'Windows 11 x64 · Free and open source',
    releaseLinkLabel: 'Download for Windows',
    releaseDestinationNote: 'Opens GitHub Releases',
    installationTitle: 'Choose the right installer',
    installerGuidance: 'Choose the stable Windows installer ending in',
    installerSuffix: '_x64-setup.exe',
    signatureNote: 'The .exe.sig file is for the updater, not manual installation.',
    installScope: 'Installs for the current Windows user.',
    signingValue: 'Unsigned installer; Windows may show Unknown Publisher or SmartScreen.',
    safetyNote: 'Sends keystrokes using Windows SendInput.',
    safetyBoundary: 'Does not inspect game memory or change game files.',
    safetyRisk: 'This cannot guarantee account safety.',
    safetyTitle: 'Account safety',
    safetyLink: 'Read about account risk',
    supportLabel: 'Need a hand?',
    supportDescription: 'Find answers before you start, or get help if playback does not work as expected.',
    supportLinks: [
      {
        label: 'Common questions',
        description: 'Setup, formats, compatibility and account safety.',
        href: '/faq/',
      },
      {
        label: 'Troubleshoot playback',
        description: 'Resolve playback, timing and input issues.',
        href: '/guides/troubleshooting/',
      },
    ],
  },
};
