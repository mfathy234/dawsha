import type { EditorModule, SideBySideFactory } from '../editorApi'
import './monaco.css'
import { createMonacoEditor } from './editor'
import { loadMonaco } from './loader'
import { defineThemes } from './theme'

let ready: Promise<EditorModule> | null = null

/** The Monaco implementation of the editor module. Importing this file does not load Monaco; awaiting the module does. */
export function loadMonacoModule(): Promise<EditorModule> {
  ready ??= loadMonaco().then((monaco): EditorModule => {
    defineThemes(monaco)
    const loadSideBySide = async (): Promise<SideBySideFactory> => {
      const { MonacoSideBySide } = await import('./sideBySide')
      return class extends MonacoSideBySide {
        constructor(host: HTMLElement, options: ConstructorParameters<SideBySideFactory>[1]) {
          super(monaco, host, options)
        }
      }
    }
    const module: EditorModule = { createEditor: (host, options) => createMonacoEditor(monaco, host, options), loadSideBySide }
    return module
  }).catch((error: Error) => {
    ready = null
    throw error
  })
  return ready
}
