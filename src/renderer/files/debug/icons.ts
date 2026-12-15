const svg = (size: number, body: string, fill = 'none'): string =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="${fill}" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`

export const DEBUG_ICONS = {
  play: svg(15, '<polygon points="7 4 20 12 7 20 7 4"/>', 'currentColor'),
  bug: svg(15, '<path d="M9 4l1.5 2 M15 4l-1.5 2"/><rect x="7" y="7" width="10" height="13" rx="5"/><path d="M12 11v9 M3 12h4 M17 12h4 M4 6l3 2 M20 6l-3 2 M4 19l3-2 M20 19l-3-2"/>'),
  bolt: svg(15, '<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>'),
  stop: svg(15, '<rect x="6" y="6" width="12" height="12" rx="1.5"/>', 'currentColor'),
  restart: svg(15, '<path d="M20 12a8 8 0 1 1-2.5-5.8 M20 4v5h-5"/>'),
  pause: svg(15, '<path d="M8 5v14 M16 5v14"/>'),
  over: svg(15, '<path d="M3 15a9 9 0 0 1 18 0"/><path d="M17 12l4 3-4 3"/><circle cx="12" cy="19" r="1.4" fill="currentColor"/>'),
  into: svg(15, '<path d="M12 3v11 M8 10l4 4 4-4"/><circle cx="12" cy="19" r="1.4" fill="currentColor"/>'),
  out: svg(15, '<path d="M12 15V4 M8 8l4-4 4 4"/><circle cx="12" cy="19" r="1.4" fill="currentColor"/>'),
  cont: svg(15, '<path d="M5 4v16"/><polygon points="10 4 20 12 10 20 10 4"/>', 'currentColor'),
  chevron: svg(14, '<polyline points="6 9 12 15 18 9"/>'),
  gear: svg(15, '<circle cx="12" cy="12" r="3"/><path d="M12 3v3 M12 18v3 M3 12h3 M18 12h3 M5.6 5.6l2.1 2.1 M16.3 16.3l2.1 2.1 M5.6 18.4l2.1-2.1 M16.3 7.7l2.1-2.1"/>'),
  cube: svg(14, '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M12 12l8-4.5 M12 12v9 M12 12L4 7.5"/>'),
  warn: svg(15, '<path d="M12 3.5l9.5 16.5h-19z"/><path d="M12 10v4.5 M12 17.2v.3"/>'),
  trash: svg(14, '<path d="M4 7h16 M9 7V4h6v3 M6 7l1 13h10l1-13"/>'),
  close: svg(12, '<path d="M18 6L6 18 M6 6l12 12"/>')
} as const
