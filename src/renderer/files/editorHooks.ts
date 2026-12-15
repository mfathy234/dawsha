/** Feature views hear that the active file, its editor or its text changed. */
const editorListeners = new Set<() => void>()

/** Tells feature views the active file, its editor or its text changed. Cheap; listeners debounce. */
export function emitEditorChange(): void {
  for (const listener of editorListeners) listener()
}

export function onEditorChange(cb: () => void): () => void {
  editorListeners.add(cb)
  return () => editorListeners.delete(cb)
}
