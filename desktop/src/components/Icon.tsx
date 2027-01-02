import type { CSSProperties } from "react";

const SYMBOLS: [string, string][] = [
  [
    "i-logo",
    '<path d="M4 10 6 4l4 3h4l4-3 2 6v6a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z"/><circle cx="9.5" cy="13" r=".95" fill="currentColor" stroke="none"/><circle cx="14.5" cy="13" r=".95" fill="currentColor" stroke="none"/><path d="M12 15.8v1.2"/>',
  ],
  ["i-menu", '<path d="M4 7h16M4 12h16M4 17h16"/>'],
  ["i-plus", '<path d="M12 5v14M5 12h14"/>'],
  ['i-search', '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4 4"/>'],
  ['i-panel', '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/>'],
  [
    "i-sun",
    '<circle cx="12" cy="12" r="4"/><path d="M12 2.5V5M12 19v2.5M4.6 4.6l1.7 1.7M17.7 17.7l1.7 1.7M2.5 12H5M19 12h2.5M4.6 19.4l1.7-1.7M17.7 6.3l1.7-1.7"/>',
  ],
  ["i-moon", '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z"/>'],
  [
    "i-gear",
    '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.09a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.09a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.09a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>',
  ],
  ["i-chev", '<path d="m9 6 6 6-6 6"/>'],
  ["i-chev-d", '<path d="m6 9 6 6 6-6"/>'],
  ['i-reset', '<path d="M20 11.5A8 8 0 1 0 17.5 17"/><path d="M20 5.5v6h-6"/>'],
  ["i-up", '<path d="M12 19V5M6 11l6-6 6 6"/>'],
  ['i-stop', '<rect x="7" y="7" width="10" height="10" rx="1.8" fill="currentColor" stroke="none"/>'],
  [
    "i-file",
    '<path d="M14 3H7a1.5 1.5 0 0 0-1.5 1.5v15A1.5 1.5 0 0 0 7 21h10a1.5 1.5 0 0 0 1.5-1.5V8z"/><path d="M14 3v5h5"/>',
  ],
  [
    "i-folder",
    '<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2h8.5A1.5 1.5 0 0 1 21 8.5v9A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5z"/>',
  ],
  [
    "i-folder-open",
    '<path d="M3 7.5A1.5 1.5 0 0 1 4.5 6H9l2 2h8a1.5 1.5 0 0 1 1.5 1.5V11H5l-2 6z"/><path d="m5 11-2 6.5A1 1 0 0 0 4 19h15.2a1.5 1.5 0 0 0 1.45-1.12L22 11z"/>',
  ],
  ['i-lock', '<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>'],
  ["i-shield", '<path d="M12 3 4.5 6v5.5c0 4.8 3.2 8.2 7.5 9.5 4.3-1.3 7.5-4.7 7.5-9.5V6z"/>'],
  [
    "i-copy",
    '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
  ],
  ["i-check", '<path d="m4.5 12.5 5 5 10-11"/>'],
  ["i-x", '<path d="M6 6l12 12M18 6 6 18"/>'],
  ['i-undo', '<path d="M4 12.5A8 8 0 1 1 6.5 18"/><path d="M4 7v5.5h5.5"/>'],
  ["i-diff", '<path d="M12 5v8M8 9h8M8 17h8"/>'],
  [
    "i-chat",
    '<path d="M21 12a8 8 0 0 1-11.6 7.1L4 20.5l1.4-5A8 8 0 1 1 21 12z"/>',
  ],
  [
    "i-board",
    '<rect x="3" y="4" width="5" height="16" rx="1"/><rect x="10" y="4" width="5" height="11" rx="1"/><rect x="17" y="4" width="4" height="7" rx="1"/>',
  ],
  [
    "i-dag",
    '<rect x="3" y="4" width="6" height="5" rx="1"/><rect x="15" y="4" width="6" height="5" rx="1"/><rect x="9" y="15" width="6" height="5" rx="1"/><path d="M9 6.5h6M12 9v6"/>',
  ],
  ['i-sidebar', '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>'],
  [
    "i-paperclip",
    '<path d="m21.4 11.1-8.5 8.5a5 5 0 0 1-7.1-7.1l9.2-9.2a3.3 3.3 0 0 1 4.7 4.7l-9.2 9.2a1.7 1.7 0 0 1-2.4-2.4l8.5-8.5"/>',
  ],
  [
    "i-branch",
    '<circle cx="6" cy="6" r="2.5"/><circle cx="18" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><path d="M6 8.5v7M18 8.5c0 4-6 3-12 7"/>',
  ],
  [
    "i-comment",
    '<path d="M21 15a2 2 0 0 1-2 2H8l-4 4V5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2z"/>',
  ],
];

export function Sprite() {
  return (
    <svg style={{ display: "none" }} aria-hidden="true">
      {SYMBOLS.map(([id, body]) => (
        <symbol key={id} id={id} viewBox="0 0 24 24" dangerouslySetInnerHTML={{ __html: body }} />
      ))}
    </svg>
  );
}

export function Icon({
  id,
  size = "s",
  className = "",
  style,
}: {
  id: string;
  size?: "xs" | "s" | "m";
  className?: string;
  style?: CSSProperties;
}) {
  const level = size === "xs" ? "ic-xs" : size === "s" ? "ic-s" : "";
  return (
    <svg className={`ic ${level} ${className}`.trim()} style={style} aria-hidden="true">
      <use href={`#${id}`} />
    </svg>
  );
}
