export type Locale = "tr" | "en" | "de";

export type RoadmapStatus = "shipped" | "hardening" | "planned";

export interface RoadmapMilestone {
  version: string;
  title: string;
  subtitle: string;
  status: RoadmapStatus;
  statusLabel: string;
  dateOrPhase: string;
  items: Array<{
    title: string;
    desc: string;
    tag: string;
  }>;
}

export interface Translations {
  meta: {
    title: string;
    description: string;
    keywords: string[];
    roadmapTitle: string;
    roadmapDescription: string;
  };
  nav: {
    why: string;
    formats: string;
    metrics: string;
    whatsNew: string;
    roadmap: string;
    install: string;
    faq: string;
    github: string;
    installNow: string;
    openMenu: string;
    mobileMenu: string;
    skipLink: string;
    mainNavAria: string;
    langSelectionAria: string;
    langLabel: string;
    switchToLight: string;
    switchToDark: string;
    starProject: string;
    supportProject: string;
    logoAria: string;
    copyContentTemplate: string;
  };
  hero: {
    seoH1: string;
    displayTitle1: string;
    displayTitle2: string;
    valueProposition: string;
    oneLinerLabel: string;
    oneLinerCommand: string;
    copied: string;
    copy: string;
    exploreBtn: string;
    installBtn: string;
    allInstallOptions: string;
    supportedManagersTitle: string;
    supportedDesktops: string[];
    offlineBadge: string;
    openSourceBadge: string;
    interactiveBadge: string;
  };
  demo: {
    step1: string;
    step2: string;
    step3: string;
    windowTitle: string;
    pathUser: string;
    pathFolder: string;
    colName: string;
    colSize: string;
    contextMenuLabel: string;
    notificationTitle: string;
    notificationSuccess: string;
    notificationDetail: string;
    replay: string;
    statusIdle: string;
    statusConverting: string;
    statusDone: string;
    reset: string;
    localDisk: string;
    hint: string;
    interactiveHint: string;
    itemCountSummary: string;
    processingLabel: string;
    doneSummaryTemplate: string;
    footerIdle: string;
    footerConvertingTemplate: string;
    footerDoneTemplate: string;
    resetShort: string;
  };
  comparison: {
    badge: string;
    title: string;
    subtitle: string;
    oldWayTitle: string;
    oldWaySubtitle: string;
    oldWayTag: string;
    oldWayPoints: string[];
    oldWayResult: string;
    newWayTitle: string;
    newWaySubtitle: string;
    newWayPoints: string[];
  };
  workflow: {
    folder: string;
    fileCount1: string;
    fileCount2: string;
    sourceTag: string;
    newTag: string;
    converting: string;
    doneToastTitle: string;
    doneToastDetail: string;
    menuOpen: string;
    menuCopy: string;
    bottomStatus: string;
    replay: string;
    summaryTitle: string;
    summaryItems: string[];
  };
  trustMetrics: {
    badge: string;
    title: string;
    subtitle: string;
    cards: Array<{
      value: string;
      label: string;
      desc: string;
      tag: string;
    }>;
    specs: [string, string, string];
    comparisonTable: {
      title: string;
      subtitle: string;
      colFeature: string;
      colKonvert: string;
      colOnline: string;
      colCli: string;
      rows: Array<{
        feature: string;
        konvert: string;
        online: string;
        cli: string;
      }>;
    };
  };
  formats: {
    badge: string;
    title: string;
    subtitle: string;
    tabs: {
      image: string;
      video: string;
      audio: string;
      doc: string;
      subtitles: string;
    };
    engineTag: string;
    engineDetails: {
      image: string;
      video: string;
      audio: string;
      doc: string;
      subtitles: string;
    };
    profilesTitle: string;
    profilesDesc: string;
    profiles: Array<{
      label: string;
      name: string;
      desc: string;
    }>;
    capabilitiesTitle: string;
    capabilitiesTag: string;
    capabilities: Array<{
      flag: string;
      name: string;
      desc: string;
    }>;
    defaultRayon: string;
    perPage: string;
    params: Record<string, string>;
  };
  whatsNew: {
    badge: string;
    title: string;
    subtitle: string;
    shippedBadge: string;
    hardeningBadge: string;
    shippedTitle: string;
    shippedSubtitle: string;
    shippedItems: Array<{
      title: string;
      desc: string;
      flag: string;
    }>;
    hardeningTitle: string;
    hardeningSubtitle: string;
    hardeningItems: Array<{
      title: string;
      desc: string;
      flag: string;
    }>;
    viewRoadmap: string;
    viewReleases: string;
  };
  popularConversions: {
    badge: string;
    title: string;
    subtitle: string;
    copyHint: string;
    searchPlaceholder: string;
    noResults: string;
    footnote: string;
    categories: {
      images: string;
      video: string;
      audio: string;
      docs: string;
    };
  };
  roadmap: {
    badge: string;
    title: string;
    subtitle: string;
    backHome: string;
    viewReleases: string;
    viewIssues: string;
    milestones: RoadmapMilestone[];
  };
  install: {
    badge: string;
    title: string;
    subtitle: string;
    tabs: {
      script: string;
      arch: string;
      debian: string;
      fedora: string;
      uninstall: string;
    };
    commands: {
      script: string;
      arch: string;
      debian: string;
      fedora: string;
      uninstall: string;
    };
    captions: {
      script: string;
      arch: string;
      debian: string;
      fedora: string;
      uninstall: string;
    };
    integrationTitle: string;
    integrationDesc: string;
    integrationCmd: string;
    viewRepo: string;
    sourceContribTitle: string;
    licenseTag: string;
    sourceContribDesc: string;
    copyCommandAria: string;
    copyIntegrationAria: string;
    copiedShort: string;
    copyShort: string;
  };
  faq: {
    badge: string;
    title: string;
    subtitle: string;
    items: Array<{
      q: string;
      a: string;
    }>;
  };
  footer: {
    tagline: string;
    copyright: string;
    navTitle: string;
    devTitle: string;
    standards: string;
    chips: string[];
    links: Array<{
      href: string;
      label: string;
    }>;
  };
  mobileCta: {
    tagline: string;
    download: string;
    dismiss: string;
  };
}
