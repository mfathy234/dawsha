let recording = false

/** True while Settings listens for a new shortcut: the global keys must not run then. */
export const shortcutRecording = (): boolean => recording

export const setShortcutRecording = (on: boolean): void => {
  recording = on
}
