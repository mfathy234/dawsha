import type { LspLanguage, LspState } from '../../../shared/lsp'

export type NoticeAction = 'install' | 'restart'
export interface Notice {
  kind: 'missing' | 'loading' | 'stopped'
  title: string
  body: string
  actions: NoticeAction[]
}

export const LANGUAGE_NAME: Record<LspLanguage, string> = { typescript: 'TypeScript', csharp: 'C#', python: 'Python' }
const FILES_OF: Record<LspLanguage, string> = { typescript: '.ts and .js files', csharp: '.cs files', python: '.py files' }

/** The degraded-state banner for a language server, or null when it works or has not been asked for. */
export function noticeFor(state: LspState | undefined): Notice | null {
  if (!state) return null
  const name = LANGUAGE_NAME[state.language]
  if (state.state === 'missing') {
    return {
      kind: 'missing', title: `No language server for ${name}`,
      body: `Completion, diagnostics, rename and go to definition are off for ${FILES_OF[state.language]}. Colours and the outline still work.`,
      actions: state.canInstall ? ['install'] : []
    }
  }
  if (state.state === 'starting' || state.state === 'loading') {
    return {
      kind: 'loading', title: state.state === 'starting' ? `Starting the ${name} language server` : 'Loading the solution',
      body: state.message ? `${state.message}. Completion and diagnostics turn on when this finishes. You can keep typing.` : 'Completion and diagnostics turn on when this finishes. You can keep typing.',
      actions: []
    }
  }
  if (state.state === 'stopped' || state.state === 'error') {
    return {
      kind: 'stopped', title: `The ${name} language server stopped`,
      body: state.message ?? 'Completion and diagnostics are off until it restarts.',
      actions: ['restart']
    }
  }
  return null
}

/** The status-bar words for a server state, as in the mockup. */
export function serverLabel(state: LspState | undefined): string {
  if (!state || state.state === 'idle') return ''
  if (state.state === 'ready') return 'Ready'
  if (state.state === 'missing') return 'No language server'
  if (state.state === 'starting' || state.state === 'loading') return state.message ?? 'Loading'
  return 'Stopped'
}
