import { lspApi } from '../lsp/lspApi'
import { lspStore } from '../lsp/lspStore'
import { installLanguageProviders } from '../lsp/providers'
import { toRepoPath } from '../../../shared/projectPaths'
import { lspPrefixOf, resolveLspFile } from '../lsp/lspWorkspace'
import { applyExternalEdits } from './externalEdits'
import { openFileAt } from '../fileOpener'
import type { Monaco } from './runtime'

let loading: Promise<Monaco> | null = null

/** Monaco and its worker load the first time an editor is mounted: never at startup, never when Files opens. */
export function loadMonaco(): Promise<Monaco> {
  loading ??= import('./runtime').then(async (runtime) => {
    await runtime.languagesReady
    lspStore.attach(lspApi())
    installLanguageProviders(runtime.monaco, { applyExternalEdits })
    runtime.monaco.editor.registerEditorOpener({
      openCodeEditor(_source, resource, selection) {
        const context = resolveLspFile(resource.fsPath)
        if (!context) return false
        const line = selection ? ('startLineNumber' in selection ? selection.startLineNumber : selection.lineNumber) : 1
        const column = selection ? ('startColumn' in selection ? selection.startColumn : selection.column) : 1
        return openFileAt(context.folder, toRepoPath(lspPrefixOf(context.folder), context.path), line, column)
      }
    })
    runtime.monaco.editor.addKeybindingRule({ keybinding: runtime.monaco.KeyMod.CtrlCmd | runtime.monaco.KeyCode.KeyG, command: '-editor.action.gotoLine' })
    return runtime.monaco
  }).catch((error: Error) => {
    loading = null
    throw error
  })
  return loading
}

export const monacoLoaded = (): boolean => loading !== null
