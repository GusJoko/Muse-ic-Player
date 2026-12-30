// Trusted, static icon markup. Never interpolate user input here.
export const iconPaths = {
  home: '<path d="M4 10.5 12 4l8 6.5V20h-6.5v-6h-3v6H4z" />',
  search: '<circle cx="11" cy="11" r="6.5" /><path d="M16 16l4 4" />',
  library: '<path d="M5 4v16M10 4v16M15 5l4 15" />',
  grid: '<rect x="4" y="4" width="6.5" height="6.5" rx="2" /><rect x="13.5" y="4" width="6.5" height="6.5" rx="2" /><rect x="4" y="13.5" width="6.5" height="6.5" rx="2" /><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="2" />',
  list: '<path d="M5 7h1M9 7h10M5 12h1M9 12h10M5 17h1M9 17h10" />',
  plus: '<path d="M12 5v14M5 12h14" />',
  "arrow-right": '<path d="M5 12h13M13 6l6 6-6 6" />',
  "chevron-left": '<path d="M15 5l-7 7 7 7" />',
  "chevron-right": '<path d="M9 5l7 7-7 7" />',
  "chevron-down": '<path d="M6 9l6 6 6-6" />',
  "chevron-up": '<path d="M6 15l6-6 6 6" />',
  user: '<circle cx="12" cy="8.5" r="3.5" /><path d="M5 20c0-3.4 3.1-5.5 7-5.5s7 2.1 7 5.5" />',
  play: '<path d="M8 5v14l11-7z" fill="currentColor" stroke="none" />',
  pause: '<path d="M8 5h3v14H8zM13 5h3v14h-3z" fill="currentColor" stroke="none" />',
  previous: '<path d="M7 5v14" /><path d="M18 5v14L8 12z" />',
  next: '<path d="M17 5v14" /><path d="M6 5v14l10-7z" />',
  shuffle:
    '<path d="M4 6h3.5l9 12H20" /><path d="M4 18h3.5l9-12H20" /><path d="M16.5 3.5 20 6l-3.5 2.5M16.5 15.5 20 18l-3.5 2.5" />',
  "shuffle-smart":
    '<path d="M3.5 7h3.2l8.3 11H19" /><path d="M3.5 18h3.2l8.3-11H19" /><path d="M16 4.5 19 7l-3 2.5M16 15.5 19 18l-3 2.5" /><path d="M20.5 1.8l.6 1.7 1.7.6-1.7.6-.6 1.7-.6-1.7-1.7-.6 1.7-.6z" fill="currentColor" stroke="none" />',
  sparkles:
    '<path d="M12 3l1.7 4.8L18.5 9.5l-4.8 1.7L12 16l-1.7-4.8-4.8-1.7 4.8-1.7z" fill="currentColor" stroke="none" /><path d="M18.5 14.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z" fill="currentColor" stroke="none" />',
  repeat:
    '<path d="M17 3l3 3-3 3" /><path d="M20 6H7a4 4 0 0 0-4 4v1" /><path d="M7 21l-3-3 3-3" /><path d="M4 18h13a4 4 0 0 0 4-4v-1" />',
  "repeat-one":
    '<path d="M17 3l3 3-3 3" /><path d="M20 6H7a4 4 0 0 0-4 4v1" /><path d="M7 21l-3-3 3-3" /><path d="M4 18h13a4 4 0 0 0 4-4v-1" /><path d="M11 10.2l1.4-.9V15" />',
  volume: '<path d="M4 9.5v5h3.5L12 19V5L7.5 9.5z" /><path d="M15.5 9a4.5 4.5 0 0 1 0 6" />',
  "volume-muted": '<path d="M4 9.5v5h3.5L12 19V5L7.5 9.5z" /><path d="M16 10l4 4M20 10l-4 4" />',
  queue: '<path d="M4 7h11M4 12h11M4 17h7" /><path d="M18 14v6l4-3z" fill="currentColor" stroke="none" />',
  lyrics: '<path d="M4 5.5h16v10.5H12l-4 3.5v-3.5H4z" /><path d="M7.5 9h9M7.5 12.5h5.5" />',
  gear: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9" /><circle cx="15" cy="7" r="2.2" /><circle cx="9" cy="17" r="2.2" />',
  clock: '<circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />',
  heart: '<path d="M12 19.5S4.5 15 4.5 10.2A4.2 4.2 0 0 1 12 7.6a4.2 4.2 0 0 1 7.5 2.6c0 4.8-7.5 9.3-7.5 9.3Z" />',
  "heart-filled":
    '<path d="M12 19.5S4.5 15 4.5 10.2A4.2 4.2 0 0 1 12 7.6a4.2 4.2 0 0 1 7.5 2.6c0 4.8-7.5 9.3-7.5 9.3Z" fill="currentColor" />',
  more: '<circle cx="5" cy="12" r="1.2" fill="currentColor" stroke="none" /><circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none" /><circle cx="19" cy="12" r="1.2" fill="currentColor" stroke="none" />',
  // Brand mark: two counter-phase waves crossing, like the Figma template.
  wave: '<path d="M2 12c2.7-6.4 5.3-6.4 8 0s5.3 6.4 8 0" /><path d="M2 12c2.7 6.4 5.3 6.4 8 0s5.3-6.4 8 0" />',
  trash: '<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12" />',
  edit: '<path d="M5 19h3l10-10-3-3L5 16z" /><path d="M14 6l3 3" />',
  check: '<path d="M5 12.5 10 17 19 7" />',
  "arrow-up": '<path d="M12 19V5M6 11l6-6 6 6" />',
  "arrow-down": '<path d="M12 5v14M6 13l6 6 6-6" />',
  grip: '<circle cx="9" cy="7" r="1.2" fill="currentColor" stroke="none" /><circle cx="15" cy="7" r="1.2" fill="currentColor" stroke="none" /><circle cx="9" cy="12" r="1.2" fill="currentColor" stroke="none" /><circle cx="15" cy="12" r="1.2" fill="currentColor" stroke="none" /><circle cx="9" cy="17" r="1.2" fill="currentColor" stroke="none" /><circle cx="15" cy="17" r="1.2" fill="currentColor" stroke="none" />',
  disc: '<circle cx="12" cy="12" r="8.5" /><circle cx="12" cy="12" r="2.5" />',
  x: '<path d="M6 6l12 12M18 6L6 18" />',
  music: '<path d="M9 17.5V5.5l10-2v12" /><circle cx="6.5" cy="17.5" r="2.5" /><circle cx="16.5" cy="15.5" r="2.5" />',
  folder: '<path d="M4 7a2 2 0 0 1 2-2h4l2 2.5h6a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z" />',
  minimize: '<path d="M5 12h14" />',
  maximize: '<rect x="5.5" y="5.5" width="13" height="13" rx="2.5" />',
  close: '<path d="M6 6l12 12M18 6L6 18" />',
  share: '<path d="M12 15V4M8 8l4-4 4 4M4 13v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5" />',
  radio:
    '<circle cx="12" cy="12" r="2" fill="currentColor" stroke="none" /><path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9 9 0 0 0 0 13M18.5 5.5a9 9 0 0 1 0 13" />',
  info: '<circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" />',
  filter: '<path d="M4 7h16M7 12h10M10 17h4" />',
  fullscreen: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5" />',
  "play-next": '<path d="M4 6h14M4 11h10M4 16h10M17 11l4 3-4 3z" />',
  wifi: '<path d="M5 12.55a11 11 0 0 1 14.08 0M1.42 9a16 16 0 0 1 21.16 0M8.53 16.11a6 6 0 0 1 6.95 0" /><circle cx="12" cy="20" r="1" fill="currentColor" stroke="none" />',
  "wifi-off":
    '<path d="M2 2l20 20M8.53 16.11a6 6 0 0 1 6.95 0M5 12.55a11 11 0 0 1 5.17-2.39M14.3 9.9a11 11 0 0 1 4.7 2.65M1.42 9a16 16 0 0 1 4.3-2.9M10.7 5.05A16 16 0 0 1 22.58 9" /><circle cx="12" cy="20" r="1" fill="currentColor" stroke="none" />',
  refresh: '<path d="M21 12a9 9 0 1 1-2.64-6.36" /><path d="M21 4v5h-5" />',
  chart: '<path d="M4 20h16M7 16v-5M12 16V7M17 16v-8" />',
  languages:
    '<path d="m5 8 6 6M4 14l6-6 2-3M2 5h12M7 2h1M22 22l-5-10-5 10M14 18h6" />',
  download:
    '<path d="M12 4v11M7.5 11.5 12 16l4.5-4.5M4 18.5h16" />',
  "external-link":
    '<path d="M14 5h5v5M19 5l-9 9M10 6H6a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-4" />',
} as const;

export type IconName = keyof typeof iconPaths;
