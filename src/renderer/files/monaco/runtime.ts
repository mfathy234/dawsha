import * as monaco from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import './contributions'
import './languages'
import { registerJsonLanguage } from './json'
import { patchControlKeywords } from './controlKeywords'

export type Monaco = typeof monaco

interface WorkerEnvironment {
  MonacoEnvironment?: { getWorker(workerId: string, label: string): Worker }
}

// The CSP allows workers from this origin only, so the worker is a file in the build, never a blob.
;(self as unknown as WorkerEnvironment).MonacoEnvironment = {
  getWorker: () => new Worker(new URL('./editorWorker.ts', import.meta.url), { type: 'module' })
}

registerJsonLanguage(monaco)

export const languagesReady: Promise<void> = patchControlKeywords()

export { monaco }
