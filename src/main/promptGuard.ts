import { explainDetection } from '../shared/agentRules/engine'
import type { AgentRule } from '../shared/agentRules/types'
import { promptRefusal, PromptStartWatch } from '../shared/promptGuard'
import type { RemoteTerminalSnapshot } from './remoteTerminalState'

export interface RemotePromptGuard {
  refusal(id: string): Promise<string | null>
  submitted(id: string): void
  inform?(message: string): void
}

interface Dependencies {
  snapshot(id: string): RemoteTerminalSnapshot[]
  tail(id: string): Promise<string | null>
  config(): { guardApproval: boolean; promptStartNotice: boolean; enhancedDetection: boolean; titleSpinner: boolean }
  overrides?(): readonly AgentRule[]
  label(id: string): string
  notice(message: string): void
}

export function createRemotePromptGuard(dependencies: Dependencies): RemotePromptGuard {
  const watch = new PromptStartWatch(dependencies.notice, () => dependencies.config().promptStartNotice)

  async function screen(id: string) {
    const terminal = dependencies.snapshot(id)[0]
    if (!terminal?.agent) return null
    const tail = await dependencies.tail(id) ?? ''
    const config = dependencies.config()
    const title = dependencies.snapshot(id)[0]?.title
    const detection = { enhanced: config.enhancedDetection, titleSpinner: config.titleSpinner, overrides: dependencies.overrides?.() }
    const state = explainDetection(terminal.agent, { text: tail, title }, detection)?.state
    return { agent: terminal.agent, tail, state, label: dependencies.label(id), enabled: config.guardApproval, detection }
  }

  function observe(id: string): void {
    if (!watch.ids().includes(id)) return
    void screen(id).then((current) => {
      watch.observe(id, current?.state ?? (current ? 'idle' : 'gone'))
      if (!watch.ids().includes(id)) return
      const timer = setTimeout(() => observe(id), 100)
      timer.unref?.()
    }, () => watch.cancel(id))
  }

  return {
    inform: dependencies.notice,
    async refusal(id) {
      const current = await screen(id)
      return current ? promptRefusal(current) : 'That session is gone.'
    },
    submitted(id) {
      const agent = dependencies.snapshot(id)[0]?.agent
      if (!agent || agent === 'shell') return
      watch.submitted(id, dependencies.label(id))
      observe(id)
    }
  }
}
