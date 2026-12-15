// Our own outline set: 20 px grid, 1.5 px stroke, round caps and joins.
// One sprite, referenced by <use>, keeps rows light.

const paths: Record<string, string> = {
  archive:
    '<rect x="3" y="4" width="14" height="4" rx="1"/><path d="M4.5 8v7a1.5 1.5 0 0 0 1.5 1.5h8a1.5 1.5 0 0 0 1.5-1.5V8"/><path d="M8.25 11h3.5"/>',
  trash:
    '<path d="M3.5 5.5h13"/><path d="M8 5.5V4.25a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1V5.5"/><path d="M5 5.5l.75 10a1.5 1.5 0 0 0 1.5 1.4h5.5a1.5 1.5 0 0 0 1.5-1.4l.75-10"/><path d="M8.5 9v4.5M11.5 9v4.5"/>',
  star: '<path d="M10 3.5l1.88 4.41 4.78.43-3.62 3.15 1.07 4.67L10 13.7l-4.11 2.46 1.07-4.67-3.62-3.15 4.78-.43z"/>',
  "star-fill":
    '<path fill="currentColor" d="M10 3.5l1.88 4.41 4.78.43-3.62 3.15 1.07 4.67L10 13.7l-4.11 2.46 1.07-4.67-3.62-3.15 4.78-.43z"/>',
  reply: '<path d="M8 5L3.5 9.5 8 14"/><path d="M3.5 9.5H12a4.5 4.5 0 0 1 4.5 4.5v1"/>',
  "reply-all": '<path d="M10.5 5L6 9.5l4.5 4.5"/><path d="M6.5 5L2 9.5 6.5 14"/><path d="M6 9.5h7.5A4.5 4.5 0 0 1 18 14v1"/>',
  forward: '<path d="M12 5l4.5 4.5L12 14"/><path d="M16.5 9.5H8A4.5 4.5 0 0 0 3.5 14v1"/>',
  more: '<circle cx="5" cy="10" r="1.1" fill="currentColor" stroke="none"/><circle cx="10" cy="10" r="1.1" fill="currentColor" stroke="none"/><circle cx="15" cy="10" r="1.1" fill="currentColor" stroke="none"/>',
  search: '<circle cx="9" cy="9" r="5.25"/><path d="M13 13l3.75 3.75"/>',
  settings: '<path d="M3.5 6h6.75M14.75 6h1.75M3.5 14h1.75M9.75 14h6.75"/><circle cx="12.5" cy="6" r="2.25"/><circle cx="7.5" cy="14" r="2.25"/>',
  back: '<path d="M12 4.5L6.5 10l5.5 5.5"/>',
  "chevron-right": '<path d="M8 5l5 5-5 5"/>',
  "chevron-down": '<path d="M5 8l5 5 5-5"/>',
  paperclip:
    '<path d="M15.25 9.75l-5.5 5.5a3.5 3.5 0 0 1-4.95-4.95l6-6a2.33 2.33 0 0 1 3.3 3.3l-6 6a1.17 1.17 0 0 1-1.65-1.65l5.5-5.5"/>',
  tray: '<path d="M3 11.5l2-6.5h10l2 6.5"/><path d="M3 11.5v3.75a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V11.5h-4a3 3 0 0 1-6 0z"/>',
  folder:
    '<path d="M2.75 6a1.5 1.5 0 0 1 1.5-1.5h3.5l1.75 2h6.25a1.5 1.5 0 0 1 1.5 1.5v6.75a1.5 1.5 0 0 1-1.5 1.5H4.25a1.5 1.5 0 0 1-1.5-1.5z"/>',
  tag: '<path d="M3.25 4.75v4.5l7 7a1.25 1.25 0 0 0 1.77 0l4.23-4.23a1.25 1.25 0 0 0 0-1.77l-7-7h-4.5a1.5 1.5 0 0 0-1.5 1.5z"/><circle cx="6.75" cy="6.75" r="1"/>',
  send: '<path d="M16.75 3.25L8.5 11.5"/><path d="M16.75 3.25l-5 13.5-3.25-5.25L3.25 8.25z"/>',
  pencil: '<path d="M13.25 3.75l3 3-9 9h-3v-3z"/><path d="M11.25 5.75l3 3"/>',
  calendar: '<rect x="3" y="4.5" width="14" height="12" rx="1.5"/><path d="M3 8.5h14M7 3v3M13 3v3"/>',
  check: '<path d="M4.5 10.5l3.5 3.5 7.5-8"/>',
  close: '<path d="M5.5 5.5l9 9M14.5 5.5l-9 9"/>',
  mail: '<rect x="3" y="5" width="14" height="10.5" rx="1.5"/><path d="M3.75 6.25L10 11l6.25-4.75"/>',
  eye: '<path d="M2.5 10s2.75-5 7.5-5 7.5 5 7.5 5-2.75 5-7.5 5-7.5-5-7.5-5z"/><circle cx="10" cy="10" r="2.25"/>',
  sidebar: '<rect x="2.75" y="4" width="14.5" height="12" rx="1.5"/><path d="M7.5 4v12"/>',
  undo: '<path d="M7 4.5L3.5 8 7 11.5"/><path d="M3.5 8H12a4.25 4.25 0 0 1 0 8.5H8.5"/>',
};

export type IconName = keyof typeof paths;

export function IconSprite() {
  const symbols = Object.entries(paths)
    .map(([name, body]) => `<symbol id="i-${name}" viewBox="0 0 20 20">${body}</symbol>`)
    .join("");
  return <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden="true" dangerouslySetInnerHTML={{ __html: symbols }} />;
}

export function Icon({ name, small }: { name: IconName; small?: boolean }) {
  return (
    <svg className={small ? "icon icon-sm" : "icon"} aria-hidden="true" focusable="false">
      <use href={`#i-${name}`} />
    </svg>
  );
}
