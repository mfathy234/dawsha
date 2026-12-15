import type { EditorModule } from './editorApi'

let editorModule: Promise<EditorModule> | null = null

/** The editor bundle loads the first time a file is opened, so startup stays as fast as before. The one place that picks the implementation. */
export function loadEditorModule(): Promise<EditorModule> {
  editorModule ??= import('./editor').catch((error: Error) => {
    editorModule = null
    throw error
  })
  return editorModule
}
