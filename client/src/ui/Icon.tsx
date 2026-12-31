// 图标登记表：加一个图标 = 加一行。只用描边路径，颜色跟随 currentColor。
import type { JSX } from "solid-js";

const PATHS = {
  home: "M5 5h14a2 2 0 012 2v9a2 2 0 01-2 2h-8l-6 3v-3a2 2 0 01-2-2V7a2 2 0 012-2zM8 10h8m-8 4h4",
  branch: "M4 10h4v4H4zM16 4h4v4h-4zM16 16h4v4h-4zM8 12h2a2 2 0 002-2V8a2 2 0 012-2h2M10 12a2 2 0 012 2v2a2 2 0 002 2h2",
  search: "M18 10a7 7 0 11-14 0 7 7 0 0114 0zM16 16l5 5",
  minus: "M5 12h14",
  focus: "M3 9V5a2 2 0 012-2h4M15 3h4a2 2 0 012 2v4M21 15v4a2 2 0 01-2 2h-4M9 21H5a2 2 0 01-2-2v-4M9 12a3 3 0 106 0 3 3 0 00-6 0",
  pin: "M8 3h8l-1 7 3 4H6l3-4-1-7M12 14v7",
  history: "M3 12a9 9 0 109-9 9 9 0 00-8 5M3 3v5h5m4-1v5l3 2",
  arrowLeft: "M20 12H4M10 6l-6 6 6 6",
  refresh: "M4 10a8 8 0 0114-4l2 2M20 3v5h-5M20 14a8 8 0 01-14 4l-2-2M4 21v-5h5",
  mail: "M3 5h18v14H3zM3 6l9 7 9-7",
  code: "M8 7l-5 5 5 5m8-10l5 5-5 5M14 4l-4 16",
  external: "M14 4h6v6m0-6L9 15M19 14v5a1 1 0 01-1 1H5a1 1 0 01-1-1V6a1 1 0 011-1h5",
  plus: "M12 5v14M5 12h14",
  chevronRight: "M9 6l6 6-6 6",
  chevronDown: "M6 9l6 6 6-6",
  paperclip: "M21 11.5l-8.6 8.6a5 5 0 01-7.1-7.1l8.6-8.6a3.3 3.3 0 014.7 4.7l-8.6 8.6a1.7 1.7 0 01-2.4-2.4l8-8",
  arrowUp: "M12 19V5M6 11l6-6 6 6",
  stop: "M7 7h10v10H7z",
  shield: "M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6z",
  shieldCheck: "M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6zM8.5 12l2.5 2.5 4.5-5",
  link: "M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1.5 1.5M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1.5-1.5",
  unlink: "M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7M4 4l16 16",
  close: "M6 6l12 12M18 6L6 18",
  check: "M5 12.5l4.5 4.5L19 7",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  settings: "M12 15a3 3 0 100-6 3 3 0 000 6zM19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 110-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3H9a1.7 1.7 0 001-1.5V3a2 2 0 114 0v.1a1.7 1.7 0 001 1.5 1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8V9a1.7 1.7 0 001.5 1H21a2 2 0 110 4h-.1a1.7 1.7 0 00-1.5 1z",
  inbox: "M4 13l2.5-7h11L20 13M4 13v5h16v-5M4 13h4.5l1.5 2h4l1.5-2H20",
  alert: "M12 9v4M12 17h.01M10.3 3.9L2.2 18a2 2 0 001.7 3h16.2a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0z",
  file: "M14 3H7a2 2 0 00-2 2v14a2 2 0 002 2h10a2 2 0 002-2V8zM14 3v5h5",
  copy: "M9 9h10v10H9zM5 15V5h10",
  arrowDown: "M12 5v14M6 13l6 6 6-6",
  folder: "M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon(props: { name: IconName; size?: number; class?: string; style?: JSX.CSSProperties }) {
  const size = () => props.size ?? 16;
  return (
    <svg
      class={props.class}
      style={props.style}
      width={size()}
      height={size()}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[props.name]} />
    </svg>
  );
}
