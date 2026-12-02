// Small line icons in the spirit of SF Symbols; they take the current text color.
const base = { width: 16, height: 16, viewBox: "0 0 16 16", fill: "none", stroke: "currentColor", strokeWidth: 1.4, strokeLinecap: "round", strokeLinejoin: "round" } as const;

export const RackIcon = () => (
  <svg {...base} aria-hidden>
    <rect x="2" y="2.5" width="12" height="4.5" rx="1.2" />
    <rect x="2" y="9" width="12" height="4.5" rx="1.2" />
    <circle cx="11.2" cy="4.75" r="0.6" fill="currentColor" />
    <circle cx="11.2" cy="11.25" r="0.6" fill="currentColor" />
  </svg>
);
export const GlobeIcon = () => (
  <svg {...base} aria-hidden>
    <circle cx="8" cy="8" r="6" />
    <path d="M2 8h12M8 2c1.8 1.7 2.6 3.7 2.6 6S9.8 12.3 8 14C6.2 12.3 5.4 10.3 5.4 8S6.2 3.7 8 2z" />
  </svg>
);
export const BoxIcon = () => (
  <svg {...base} aria-hidden>
    <path d="M8 1.8 13.5 4.6v6.8L8 14.2 2.5 11.4V4.6z" />
    <path d="M2.5 4.6 8 7.4l5.5-2.8M8 7.4v6.8" />
  </svg>
);
export const PulseIcon = () => (
  <svg {...base} aria-hidden>
    <path d="M1.5 8.5h3l1.8-4 3.2 8 1.8-4h3.2" />
  </svg>
);
export const GearIcon = () => (
  <svg {...base} aria-hidden>
    <circle cx="8" cy="8" r="2.2" />
    <path d="M8 1.8v1.6M8 12.6v1.6M14.2 8h-1.6M3.4 8H1.8M12.4 3.6l-1.1 1.1M4.7 11.3l-1.1 1.1M12.4 12.4l-1.1-1.1M4.7 4.7 3.6 3.6" />
  </svg>
);
export const GridIcon = () => (
  <svg {...base} aria-hidden>
    <rect x="2" y="2" width="5" height="5" rx="1.2" />
    <rect x="9" y="2" width="5" height="5" rx="1.2" />
    <rect x="2" y="9" width="5" height="5" rx="1.2" />
    <path d="M11.5 9v5M9 11.5h5" />
  </svg>
);
export const QueueIcon = () => (
  <svg {...base} aria-hidden>
    <rect x="2" y="2.5" width="12" height="3" rx="1" />
    <rect x="2" y="6.5" width="12" height="3" rx="1" />
    <rect x="2" y="10.5" width="7" height="3" rx="1" />
  </svg>
);
export const AutopilotIcon = () => (
  <svg {...base} aria-hidden>
    <path d="M8 1.8 9.6 6.4 14.2 8 9.6 9.6 8 14.2 6.4 9.6 1.8 8 6.4 6.4Z" />
  </svg>
);
export const PlugIcon = () => (
  <svg {...base} aria-hidden>
    <path d="M6 1.8v3M10 1.8v3M4.2 4.8h7.6v2.6a3.8 3.8 0 0 1-7.6 0Z" />
    <path d="M8 11.2v3" />
  </svg>
);
