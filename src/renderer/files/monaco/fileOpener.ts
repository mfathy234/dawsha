export type FileOpener = (folder: string, path: string, line: number, column: number) => void

let opener: FileOpener | null = null

/** The Files view says how a file the editor library wants to show (a peek, a reference) gets opened in a tab. */
export function setFileOpener(next: FileOpener | null): void {
  opener = next
}

export const openFileAt = (folder: string, path: string, line: number, column: number): boolean => {
  if (!opener) return false
  opener(folder, path, line, column)
  return true
}
