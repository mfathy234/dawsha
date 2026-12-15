let tap: ((text: string) => void) | null = null

/** The one place the app's own copies are reported from; main/ipc.ts calls it after writing the system clipboard. */
export const noteCopy = (text: string): void => tap?.(text)

export const setClipboardTap = (next: ((text: string) => void) | null): void => {
  tap = next
}
