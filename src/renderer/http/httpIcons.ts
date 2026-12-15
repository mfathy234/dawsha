const svg = (size: number, body: string, stroke = 1.5, box = 20): string =>
  `<svg width="${size}" height="${size}" viewBox="0 0 ${box} ${box}" fill="none" stroke="currentColor" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`

export const HX = {
  chev: svg(12, '<path d="M4 6l4 4 4-4"/>', 1.6, 16),
  coll: svg(18, '<path d="M3 6a2 2 0 0 1 2-2h3l2 2h5a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
  env: svg(18, '<rect x="3" y="4" width="14" height="12" rx="2"/><path d="M6 8h4M6 11h8"/>'),
  hist: svg(18, '<circle cx="10" cy="10" r="7"/><path d="M10 6v4l3 2"/>'),
  run: svg(18, '<path d="M6 4l10 6-10 6z"/>'),
  key: svg(18, '<circle cx="7" cy="13" r="3"/><path d="M9.5 11L16 4.5M13.5 7l2 2M15 5.5l2 2"/>'),
  braces: svg(18, '<path d="M7 4c-2 0-2 1-2 3v1c0 1-1 2-2 2 1 0 2 1 2 2v1c0 2 0 3 2 3M13 4c2 0 2 1 2 3v1c0 1 1 2 2 2-1 0-2 1-2 2v1c0 2 0 3-2 3"/>'),
  lock: svg(18, '<rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V7a3 3 0 0 1 6 0v2"/>'),
  refresh: svg(14, '<path d="M13 8a5 5 0 1 1-1.5-3.5M13 2.5V5h-2.5"/>', 1.5, 16),
  swap: svg(14, '<path d="M3 5.5h10M10.5 3l2.5 2.5-2.5 2.5M13 10.5H3M5.5 8L3 10.5 5.5 13"/>', 1.5, 16),
  mock: svg(18, '<rect x="3" y="4" width="14" height="5" rx="1.5"/><rect x="3" y="11" width="14" height="5" rx="1.5"/><path d="M6 6.5h.01M6 13.5h.01"/>'),
  search: svg(13, '<circle cx="7" cy="7" r="4"/><path d="M10 10l3 3"/>', 1.5, 16),
  pencil: svg(13, '<path d="M10.5 3l2.5 2.5L6 12.5H3.5V10z"/><path d="M9 4.5l2.5 2.5"/>', 1.5, 16),
  plus: svg(14, '<path d="M8 3v10M3 8h10"/>', 1.6, 16),
  x: svg(12, '<path d="M4 4l8 8M12 4l-8 8"/>', 1.6, 16),
  code: svg(14, '<path d="M6 4L2 8l4 4M10 4l4 4-4 4"/>', 1.5, 16),
  term: svg(14, '<path d="M3 4l4 4-4 4M8 12h5"/>', 1.5, 16),
  copy: svg(14, '<rect x="5" y="5" width="8" height="8" rx="2"/><path d="M3 10V4a1 1 0 0 1 1-1h6"/>', 1.5, 16),
  save: svg(14, '<path d="M4 3h6l3 3v7H4z"/><path d="M6 3v3h4"/>', 1.5, 16),
  stack: svg(14, '<rect x="2.5" y="2.5" width="11" height="11" rx="2"/><path d="M2.5 8h11"/>', 1.5, 16),
  side: svg(14, '<rect x="2.5" y="2.5" width="11" height="11" rx="2"/><path d="M8 2.5v11"/>', 1.5, 16),
  eye: svg(14, '<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle cx="8" cy="8" r="2"/>', 1.5, 16),
  ext: svg(14, '<path d="M9 3h4v4M13 3L7 9M11 9v4H3V5h4"/>', 1.5, 16),
  more: svg(14, '<circle cx="4" cy="8" r="1.1"/><circle cx="8" cy="8" r="1.1"/><circle cx="12" cy="8" r="1.1"/>', 1, 16),
  http: svg(16, '<path d="M4 7h11l-3-3M16 13H5l3 3"/>'),
  import: svg(14, '<path d="M8 10V3M5 6l3-3 3 3M3 10v3h10v-3"/>', 1.5, 16),
  grip: svg(12, '<circle cx="6" cy="4" r=".8"/><circle cx="10" cy="4" r=".8"/><circle cx="6" cy="8" r=".8"/><circle cx="10" cy="8" r=".8"/><circle cx="6" cy="12" r=".8"/><circle cx="10" cy="12" r=".8"/>', 1, 16)
}
