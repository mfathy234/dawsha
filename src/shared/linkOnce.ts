/** How long after opening a link another open counts as the same click. */
export const LINK_REPEAT_MS = 500

/**
 * Wraps a link opener so one click opens one link. A terminal URL printed as an OSC 8 hyperlink is matched by both
 * xterm's link handler and the web-links addon, and each reports the click. The two can report slightly different
 * URLs (the OSC 8 target against the text the addon matched, which may lose a trailing slash or stop at a wrap), so
 * any second open inside the window is dropped, not only an exact repeat. Nobody Ctrl+clicks two links in 500ms.
 */
export function linkOnce(open: (url: string) => void, now: () => number = Date.now): (url: string) => void {
  let lastAt = -Infinity
  return (url) => {
    const at = now()
    if (at - lastAt < LINK_REPEAT_MS) return
    lastAt = at
    open(url)
  }
}
