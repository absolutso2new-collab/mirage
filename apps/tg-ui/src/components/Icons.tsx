import React from 'react';

export interface IconProps {
  size?: number;
  className?: string;
  strokeWidth?: number;
}

const Svg: React.FC<
  IconProps & { viewBox?: string; fill?: string; children: React.ReactNode }
> = ({ size = 18, className, strokeWidth = 1.75, viewBox = '0 0 24 24', fill = 'none', children }) => (
  <svg
    width={size}
    height={size}
    viewBox={viewBox}
    fill={fill}
    stroke={fill === 'none' ? 'currentColor' : 'none'}
    strokeWidth={strokeWidth}
    strokeLinecap="round"
    strokeLinejoin="round"
    className={className}
    aria-hidden="true"
  >
    {children}
  </svg>
);

export const IconSearch: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="11" cy="11" r="7" />
    <path d="m20 20-3.8-3.8" />
  </Svg>
);

export const IconPlus: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 5v14M5 12h14" />
  </Svg>
);

export const IconEdit: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 20h9" />
    <path d="M16.5 3.5a2.12 2.12 0 1 1 3 3L7 19l-4 1 1-4Z" />
  </Svg>
);

export const IconCheck: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M5 12.5 9.5 17 19 7.5" />
  </Svg>
);

export const IconDoubleCheck: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M2.5 12.5 6.8 17 15.5 7.5" />
    <path d="M9 14.5 11.5 17 21 7.5" />
  </Svg>
);

export const IconChevronLeft: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m15 18-6-6 6-6" />
  </Svg>
);

export const IconChevronRight: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m9 18 6-6-6-6" />
  </Svg>
);

export const IconChevronDown: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m6 9 6 6 6-6" />
  </Svg>
);

export const IconChevronUp: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m18 15-6-6-6 6" />
  </Svg>
);

export const IconClose: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M18 6 6 18M6 6l12 12" />
  </Svg>
);

export const IconPaperclip: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />
  </Svg>
);

export const IconMic: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="9" y="2" width="6" height="12" rx="3" />
    <path d="M5 10a7 7 0 0 0 14 0M12 17v5M8 22h8" />
  </Svg>
);

export const IconSend: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 19V5" />
    <path d="m5 12 7-7 7 7" />
  </Svg>
);

export const IconSmile: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="9.5" />
    <path d="M8.5 14.5c.9 1.5 2.1 2.2 3.5 2.2s2.6-.7 3.5-2.2" />
    <circle cx="9" cy="9.7" r="0.9" fill="currentColor" stroke="none" />
    <circle cx="15" cy="9.7" r="0.9" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconPlay: React.FC<IconProps> = (p) => (
  <Svg {...p} fill="currentColor">
    <path d="M7.5 5.25a.75.75 0 0 1 1.13-.65l10.5 6.75a.75.75 0 0 1 0 1.3l-10.5 6.75A.75.75 0 0 1 7.5 18.75V5.25Z" />
  </Svg>
);

export const IconPause: React.FC<IconProps> = (p) => (
  <Svg {...p} fill="currentColor">
    <rect x="6" y="5" width="4" height="14" rx="1.2" />
    <rect x="14" y="5" width="4" height="14" rx="1.2" />
  </Svg>
);

export const IconStop: React.FC<IconProps> = (p) => (
  <Svg {...p} fill="currentColor">
    <rect x="6" y="6" width="12" height="12" rx="2" />
  </Svg>
);

export const IconVolumeOn: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M11 5 6 9H3v6h3l5 4V5Z" />
    <path d="M15.5 8.5a5 5 0 0 1 0 7" />
    <path d="M18.5 6a8.5 8.5 0 0 1 0 12" />
  </Svg>
);

export const IconVolumeOff: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M11 5 6 9H3v6h3l5 4V5Z" />
    <path d="m21 9-6 6M15 9l6 6" />
  </Svg>
);

export const IconTrash: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M3 6h18M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
    <path d="M10 11v6M14 11v6" />
  </Svg>
);

export const IconDeletedMark: React.FC<IconProps> = ({ size = 11, className }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 16 16"
    fill="currentColor"
    className={className}
    aria-hidden="true"
  >
    <path d="M6.2 1.5h3.6c.44 0 .8.36.8.8V3h2.9a.7.7 0 1 1 0 1.4h-.82l-.72 9.25A1.5 1.5 0 0 1 10.46 15H5.54a1.5 1.5 0 0 1-1.5-1.35L3.32 4.4H2.5a.7.7 0 1 1 0-1.4h2.9v-.7c0-.44.36-.8.8-.8Zm.6 1.5h2.4v-.5H6.8V3Zm-.25 3.1a.55.55 0 0 0-.55.55v5.6a.55.55 0 1 0 1.1 0v-5.6a.55.55 0 0 0-.55-.55Zm2.9 0a.55.55 0 0 0-.55.55v5.6a.55.55 0 1 0 1.1 0v-5.6a.55.55 0 0 0-.55-.55Z" />
  </svg>
);

export const IconLock: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="4" y="11" width="16" height="10" rx="2.5" />
    <path d="M8 11V7a4 4 0 1 1 8 0v4" />
  </Svg>
);

export const IconShield: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 2.5 4.5 5.8v5.7c0 4.9 3.2 8.9 7.5 10 4.3-1.1 7.5-5.1 7.5-10V5.8L12 2.5Z" />
  </Svg>
);

export const IconGhost: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 2.5a7.5 7.5 0 0 0-7.5 7.5v9.5l2.5-2 2.5 2 2.5-2 2.5 2 2.5-2 2.5 2V10A7.5 7.5 0 0 0 12 2.5Z" />
    <circle cx="9.5" cy="10" r="1" fill="currentColor" stroke="none" />
    <circle cx="14.5" cy="10" r="1" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconVault: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <circle cx="12" cy="12" r="3.5" />
    <path d="M12 8.5v-1M12 16.5v-1M8.5 12h-1M16.5 12h-1" />
  </Svg>
);

export const IconPalette: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 2.5a9.5 9.5 0 1 0 0 19 2 2 0 0 0 2-2 1.8 1.8 0 0 1 1.8-1.8h1.7A4.5 4.5 0 0 0 21.5 13 9.5 9.5 0 0 0 12 2.5Z" />
    <circle cx="7.8" cy="10.5" r="1.1" fill="currentColor" stroke="none" />
    <circle cx="10.8" cy="7.2" r="1.1" fill="currentColor" stroke="none" />
    <circle cx="15.2" cy="7.8" r="1.1" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconFolder: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M3 6.5A2.5 2.5 0 0 1 5.5 4H10l2 2.5h6.5A2.5 2.5 0 0 1 21 9v8.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11Z" />
  </Svg>
);

export const IconChat: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M21 11.5a8.4 8.4 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.4 8.4 0 0 1-3.8-.9L3 21l1.9-5.7a8.4 8.4 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.4 8.4 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5Z" />
  </Svg>
);

export const IconContacts: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="8.5" r="3.8" />
    <path d="M4.5 20a7.5 7.5 0 0 1 15 0" />
  </Svg>
);

export const IconPhone: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M22 16.9v3a2 2 0 0 1-2.2 2 19.8 19.8 0 0 1-8.6-3.1 19.5 19.5 0 0 1-6-6A19.8 19.8 0 0 1 2.1 4.2 2 2 0 0 1 4.1 2h3a2 2 0 0 1 2 1.7c.1.9.4 1.9.7 2.8a2 2 0 0 1-.5 2.1L8 9.9a16 16 0 0 0 6 6l1.3-1.3a2 2 0 0 1 2.1-.5c.9.3 1.9.6 2.8.7a2 2 0 0 1 1.8 2.1Z" />
  </Svg>
);

export const IconVideo: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="2.5" y="6" width="14" height="12" rx="2.5" />
    <path d="m16.5 10.5 5-3v9l-5-3v-3Z" />
  </Svg>
);

export const IconSettings: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.78 1 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z" />
  </Svg>
);

export const IconQr: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3" y="3" width="7" height="7" rx="1.5" />
    <rect x="14" y="3" width="7" height="7" rx="1.5" />
    <rect x="3" y="14" width="7" height="7" rx="1.5" />
    <path d="M14 14h3v3h-3zM18 18h3v3h-3zM14 20h2M20 14v2" />
  </Svg>
);

export const IconReply: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M9 14 4 9l5-5" />
    <path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5v5.5" />
  </Svg>
);

export const IconCopy: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="9" y="9" width="11" height="11" rx="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  </Svg>
);

export const IconImage: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <circle cx="8.5" cy="9" r="1.5" fill="currentColor" stroke="none" />
    <path d="m21 15.5-5-4.5-6.5 6.5-3-2.5L3 18" />
  </Svg>
);

export const IconFile: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M14 2.5H6.5A2.5 2.5 0 0 0 4 5v14a2.5 2.5 0 0 0 2.5 2.5h11A2.5 2.5 0 0 0 20 19V8.5L14 2.5Z" />
    <path d="M14 2.5v6h6" />
  </Svg>
);

export const IconMusic: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M9 18V5l12-2v13" />
    <circle cx="6" cy="18" r="3" />
    <circle cx="18" cy="16" r="3" />
  </Svg>
);

export const IconSparkles: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 3 13.8 8.2 19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8L12 3Z" />
    <path d="M19 16l.8 2.2L22 19l-2.2.8L19 22l-.8-2.2L16 19l2.2-.8L19 16Z" />
  </Svg>
);

export const IconCrown: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M3 18h18l-1.5-10-4.5 4-3-6-3 6-4.5-4L3 18Z" />
  </Svg>
);

export const IconGift: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3" y="8" width="18" height="4" rx="1" />
    <path d="M12 8v13M5 12v7a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-7" />
    <path d="M12 8H8.5A2.5 2.5 0 1 1 12 4.5 2.5 2.5 0 1 1 15.5 8H12Z" />
  </Svg>
);

export const IconBell: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M18 8.5a6 6 0 1 0-12 0c0 7-3 8.5-3 8.5h18s-3-1.5-3-8.5" />
    <path d="M10.3 20.5a2 2 0 0 0 3.4 0" />
  </Svg>
);

export const IconBellOff: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M8.7 3.5A6 6 0 0 1 18 8.5c0 3 .7 5.1 1.4 6.5M3 3l18 18M6 8.5c0 7-3 8.5-3 8.5h12.5M10.3 20.5a2 2 0 0 0 3.4 0" />
  </Svg>
);

export const IconUsers: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="9" cy="8" r="3.2" />
    <path d="M2.5 19.5a6.5 6.5 0 0 1 13 0" />
    <circle cx="16.8" cy="9" r="2.5" />
    <path d="M17 14.5a5 5 0 0 1 4.5 5" />
  </Svg>
);

export const IconBroadcast: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M18.5 8.5a6 6 0 0 1-3-3L5 10v4l10.5 4.5a6 6 0 0 1 3-3V8.5Z" />
    <path d="M7 14.8 8.5 20" />
  </Svg>
);

export const IconMoreHorizontal: React.FC<IconProps> = (p) => (
  <Svg {...p} fill="currentColor">
    <circle cx="5.5" cy="12" r="1.75" />
    <circle cx="12" cy="12" r="1.75" />
    <circle cx="18.5" cy="12" r="1.75" />
  </Svg>
);

export const IconArrowDown: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 5v14M5 12l7 7 7-7" />
  </Svg>
);

export const IconMonitor: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="2.5" y="4" width="19" height="13" rx="2.5" />
    <path d="M8 21h8M12 17v4" />
  </Svg>
);

export const IconRefresh: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M21 12a9 9 0 1 1-2.64-6.36" />
    <path d="M21 3v6h-6" />
  </Svg>
);

export const IconBookmark: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M6 4.5A2.5 2.5 0 0 1 8.5 2h7A2.5 2.5 0 0 1 18 4.5V21l-6-4-6 4V4.5Z" />
  </Svg>
);

export const IconPin: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m15 3 6 6-4 4 1 5-6-6-5 5-2-2 5-5-6-6 5 1 4-4Z" />
  </Svg>
);

export const IconArchive: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3" y="4" width="18" height="4.5" rx="1.4" />
    <path d="M4.5 8.5V18a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V8.5" />
    <path d="M10 13h4" />
  </Svg>
);

export const IconPanelRight: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <path d="M15 4v16" />
  </Svg>
);

export const IconCheckSquare: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="3.5" y="3.5" width="17" height="17" rx="4" />
    <path d="m8 12.2 2.7 2.8 5.3-5.8" />
  </Svg>
);

export const IconForward: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m15 14 5-5-5-5" />
    <path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5V20" />
  </Svg>
);

export const IconEye: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M2.2 12s3.5-6.5 9.8-6.5S21.8 12 21.8 12s-3.5 6.5-9.8 6.5S2.2 12 2.2 12Z" />
    <circle cx="12" cy="12" r="2.6" />
  </Svg>
);

export const IconEyeOff: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M9.9 5.3A10.7 10.7 0 0 1 12 5.1c6.3 0 9.8 6.9 9.8 6.9a17.6 17.6 0 0 1-3.2 4.1" />
    <path d="M14.1 14.1a3 3 0 0 1-4.2-4.2" />
    <path d="M6.3 6.7C3.7 8.4 2.2 12 2.2 12s3.5 6.9 9.8 6.9c1.5 0 2.9-.3 4.1-.9" />
    <path d="M3 3l18 18" />
  </Svg>
);

export const IconCamera: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M4 8.5A2.5 2.5 0 0 1 6.5 6h2l1.2-2h4.6l1.2 2h2A2.5 2.5 0 0 1 20 8.5v9A2.5 2.5 0 0 1 17.5 20h-11A2.5 2.5 0 0 1 4 17.5v-9Z" />
    <circle cx="12" cy="13" r="3.4" />
  </Svg>
);

export const IconMenu: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M4 7h16M4 12h16M4 17h16" />
  </Svg>
);

export const IconMoreVertical: React.FC<IconProps> = (p) => (
  <Svg {...p} fill="currentColor">
    <circle cx="12" cy="5.5" r="1.5" />
    <circle cx="12" cy="12" r="1.5" />
    <circle cx="12" cy="18.5" r="1.5" />
  </Svg>
);

export const IconAllChats: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M17.5 9.5a6.5 6.5 0 0 0-13 0c0 1.4.45 2.7 1.2 3.7L4.5 16.5l3.5-1a6.5 6.5 0 0 0 9.5-6Z" />
    <path d="M19.5 12.5c0 3.3-2.9 6-6.5 6-.9 0-1.8-.2-2.6-.5" />
  </Svg>
);

export const IconSliders: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M4 8h16M4 16h16" />
    <circle cx="9" cy="8" r="2" fill="currentColor" stroke="none" />
    <circle cx="15" cy="16" r="2" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconBot: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <rect x="4" y="7" width="16" height="12" rx="3.5" />
    <path d="M12 3v4" />
    <circle cx="9" cy="13" r="1.2" fill="currentColor" stroke="none" />
    <circle cx="15" cy="13" r="1.2" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconMoon: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M20 14.5A8 8 0 0 1 9.5 4a8.2 8.2 0 1 0 10.5 10.5Z" />
  </Svg>
);

export const IconSendPlane: React.FC<IconProps> = (p) => (
  <Svg {...p} fill="currentColor">
    <path d="M3.4 20.4 20.85 12.92a1 1 0 0 0 0-1.84L3.4 3.6a.99.99 0 0 0-1.39.91L2 9.12c0 .5.37.93.87.99L17 12 2.87 13.88c-.5.07-.87.5-.87 1l.01 4.61c0 .71.73 1.2 1.39.91Z" />
  </Svg>
);

export const IconVideoNote: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="8.5" />
    <circle cx="12" cy="12" r="3.2" />
  </Svg>
);

export const IconRotateCw: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M21 12a9 9 0 1 1-2.64-6.36" />
    <path d="M21 3v5.5h-5.5" />
  </Svg>
);

export const IconDownload: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M12 4v11" />
    <path d="m7.5 11.5 4.5 4.5 4.5-4.5" />
    <path d="M4 19.5h16" />
  </Svg>
);

export const IconPinnedList: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M4 7h16M4 12h12M4 17h16" />
  </Svg>
);

export const IconVerifiedBadge: React.FC<IconProps> = ({ size = 15, className }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M12 2.4 14.6 4.1 17.7 3.7 19 6.6 21.7 8.3 20.8 11.4 21.7 14.5 19 16.2 17.7 19.1 14.6 18.7 12 20.4 9.4 18.7 6.3 19.1 5 16.2 2.3 14.5 3.2 11.4 2.3 8.3 5 6.6 6.3 3.7 9.4 4.1 12 2.4Z"
      fill="var(--tg-accent)"
    />
    <path
      d="m8.5 12.2 2.3 2.3 4.8-4.9"
      stroke="#ffffff"
      strokeWidth="2.1"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconPremiumBadge: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="m12 2.5 2.75 5.75 6.25.85-4.55 4.35 1.1 6.25L12 16.75 6.45 19.7l1.1-6.25L3 9.1l6.25-.85L12 2.5Z"
      fill="url(#tgPremGrad)"
    />
    <defs>
      <linearGradient id="tgPremGrad" x1="3" y1="3" x2="21" y2="21" gradientUnits="userSpaceOnUse">
        <stop stopColor="#6B93FF" />
        <stop offset="0.55" stopColor="#976FFF" />
        <stop offset="1" stopColor="#E46ACE" />
      </linearGradient>
    </defs>
  </svg>
);

export const IconPhoneHangup: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M3 15.2c4.9-4.2 13.1-4.2 18 0a1.6 1.6 0 0 1 .2 2.2l-1.9 2.1a1.6 1.6 0 0 1-2.1.2l-2.4-1.7a1.5 1.5 0 0 1-.6-1.4l.1-1.3a13.4 13.4 0 0 0-4.6 0l.1 1.3a1.5 1.5 0 0 1-.6 1.4l-2.4 1.7a1.6 1.6 0 0 1-2.1-.2L2.8 17.4A1.6 1.6 0 0 1 3 15.2Z" />
  </Svg>
);

export const IconCallArrowIn: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M17 7 7 17" />
    <path d="M15 17H7V9" />
  </Svg>
);

export const IconCallArrowOut: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M7 17 17 7" />
    <path d="M9 7h8v8" />
  </Svg>
);

export const IconSun: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="4.2" />
    <path d="M12 2.5v2.2M12 19.3v2.2M4.9 4.9l1.6 1.6M17.5 17.5l1.6 1.6M2.5 12h2.2M19.3 12h2.2M4.9 19.1l1.6-1.6M17.5 6.5l1.6-1.6" />
  </Svg>
);

export const IconMicOff: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m3 3 18 18" />
    <path d="M9 9v3a3 3 0 0 0 5.12 2.12M15 9.34V5a3 3 0 0 0-5.68-1.33" />
    <path d="M17 16.95A7 7 0 0 1 5 12v-2m14 0v2c0 .4-.03.8-.1 1.18M12 19v3M8 22h8" />
  </Svg>
);

export const IconVideoOff: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="m3 3 18 18" />
    <path d="M10.66 6H14a2.5 2.5 0 0 1 2.5 2.5v2.34l5-3v8.66M16 16.5A2.5 2.5 0 0 1 14 18H5a2.5 2.5 0 0 1-2.5-2.5v-7A2.5 2.5 0 0 1 5 6h.5" />
  </Svg>
);

export const IconClock: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 7.5V12l3 2" />
  </Svg>
);

export const IconTranscribe: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 20 14"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.75"
    strokeLinecap="round"
    strokeLinejoin="round"
    className={className}
    aria-hidden="true"
  >
    <path d="M2 7h6.5" />
    <path d="M6 4.2 9 7l-3 2.8" />
    <path d="M11.6 11.2 14.8 2.8 18 11.2" />
    <path d="M12.6 8.6h4.4" />
  </svg>
);

export const IconMaximize: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
  </Svg>
);

export const IconMinimize: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M4 14h6v6M20 10h-6V4M14 10l7-7M10 14l-7 7" />
  </Svg>
);

export const IconTranslate: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M4 6h10M9 4v2c0 3.5-2.2 6.5-5 8" />
    <path d="M6.5 9c1.2 1.8 2.8 3.2 4.5 4" />
    <path d="M12.5 20 16 11l3.5 9M13.5 17.5h5" />
  </Svg>
);

export const IconGlobe: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="9" />
    <path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" />
  </Svg>
);

export const IconHistory: React.FC<IconProps> = (p) => (
  <Svg {...p}>
    <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
    <path d="M3 3v5h5" />
    <path d="M12 7v5l3 2" />
  </Svg>
);
