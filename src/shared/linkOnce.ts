/** How long a repeat of the same link counts as the same click. */
export const LINK_REPEAT_MS = 500

/**
 * Wraps a link opener so one click opens a link once. A terminal URL printed as an OSC 8 hyperlink whose text is
 * the URL itself is matched by both xterm's link handler and the web-links addon, and each reports the click.
 */
export function linkOnce(open: (url: string) => void, now: () => number = Date.now): (url: string) => void {
  let last = { url: '', at: -Infinity }
  return (url) => {
    const at = now()
    if (url === last.url && at - last.at < LINK_REPEAT_MS) return
    last = { url, at }
    open(url)
  }
}
