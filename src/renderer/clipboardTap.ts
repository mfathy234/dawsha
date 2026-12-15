import { api } from './api'

/** Copies made with the page's own clipboard API never pass through main; this reports them to the history. */
export function installClipboardTap(): void {
  const clipboard = navigator.clipboard
  if (!clipboard || typeof clipboard.writeText !== 'function') return
  const original = clipboard.writeText.bind(clipboard)
  clipboard.writeText = (text: string): Promise<void> => original(text).then(() => {
    api.appTools.clips.note(text)
  })
}
