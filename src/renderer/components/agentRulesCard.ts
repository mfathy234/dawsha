import type { AgentRulesInfo } from '../../shared/agentRules/types'
import { api } from '../api'
import { setAgentRuleOverrides } from '../agentDetection'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { toast } from './toast'

const WARN = '<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2 14.5 13.5h-13z"/><path d="M8 6.5v3.2M8 11.6v.1"/></svg>'

export function rulesSummary(info: AgentRulesInfo, reloadedAt: number | null, now: number): string {
  const mine = info.loaded === 1 ? '1 of yours' : `${info.loaded} of yours`
  const loaded = `${info.builtIn} built-in rules and ${mine} loaded.`
  if (info.errors.length > 0) return 'The last good copy of your rules is still in use until these are fixed.'
  if (!info.exists) return `${info.builtIn} built-in rules loaded. Your file is created when you press Open file.`
  const seconds = reloadedAt === null ? 0 : Math.max(0, Math.round((now - reloadedAt) / 1000))
  return reloadedAt === null ? loaded : `${loaded} Reloaded ${seconds < 2 ? 'just now' : `${seconds} s ago`}.`
}

/** The rules-file block: path, Open file, Reload and any validation errors in place. */
export class AgentRulesCard {
  readonly el = h('div', { class: 'rulebox' })
  private info: AgentRulesInfo | null = null
  private reloadedAt: number | null = null

  constructor() {
    this.render()
    void this.refresh()
  }

  async refresh(): Promise<void> {
    try { this.info = await api.agentRulesInfo() } catch (error) { toast((error as Error).message || 'Could not read the rules file.') }
    this.render()
  }

  private async reload(): Promise<void> {
    try {
      const result = await api.reloadAgentRules()
      this.info = result.info
      this.reloadedAt = Date.now()
      setAgentRuleOverrides(result.rules)
    } catch (error) { toast((error as Error).message || 'Could not reload the rules file.') }
    this.render()
  }

  private async open(): Promise<void> {
    const failure = await api.openAgentRules()
    if (failure) toast(`Could not open the rules file: ${failure}`)
    else void this.refresh()
  }

  private render(): void {
    const info = this.info
    const bad = (info?.errors.length ?? 0) > 0
    const path = h('input', { class: 'text-input mono', value: info?.path ?? '', readonly: true, spellcheck: 'false', 'aria-label': 'Rules file', 'aria-invalid': bad ? 'true' : null })
    const line = h('div', { class: 'line' }, path,
      h('button', { class: 'btn small', type: 'button', id: 'agent-rules-open', onClick: () => void this.open() }, 'Open file'),
      h('button', { class: 'btn small', type: 'button', id: 'agent-rules-reload', onClick: () => void this.reload() }, icon(ICONS.refresh), 'Reload'))
    const errors = bad ? h('ul', { class: 'ruleerr', role: 'alert' }, ...info!.errors.map(message => h('li', {}, icon(WARN), h('span', {}, message)))) : null
    const note = info ? h('span', { class: 'cnt-note', id: 'agent-rules-note' }, rulesSummary(info, this.reloadedAt, Date.now())) : null
    this.el.replaceChildren(line, ...(errors ? [errors] : []), ...(note ? [note] : []))
  }
}
