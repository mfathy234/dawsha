import { AGENT_FEATURES_TEXT, FEATURES, type AgentFeature, type FeatureState, type FeaturesResult } from '../../shared/agentFeatures'
import { api } from '../api'
import { h } from '../dom'
import { resetTodoTools } from '../inventory/todoTools'
import { toast } from './toast'
import './mcpPanel.css'

/** Settings > Claude Code features: each switch in the FEATURES table, read from and written to Claude Code's settings.json by the main process. */
export class AgentFeaturesPanel {
  readonly el = h('div', { class: 'mcp-panel', id: 'features-panel' })
  private states: FeatureState[] | null = null
  private file = ''
  private error: string | null = null
  private started = false
  private busy: string | null = null

  activate(): void {
    if (this.started) return
    this.started = true
    void this.run(() => api.agentFeatures.list())
  }

  private async run(call: () => Promise<FeaturesResult>): Promise<void> {
    const result = await call().catch((): FeaturesResult => ({ ok: false, error: AGENT_FEATURES_TEXT.unreadable, file: this.file }))
    this.file = result.file || this.file
    if (result.ok) {
      this.states = result.states
      this.error = null
    } else {
      this.error = result.error
      toast(result.error)
    }
    this.busy = null
    this.render()
  }

  private render(): void {
    const problem = this.error ? h('p', { class: 'field-error', id: 'features-error', role: 'alert' }, this.error) : null
    const rows = this.states ? FEATURES.map((feature) => this.row(feature, this.states?.find((state) => state.id === feature.id)?.on ?? false)) : this.error ? [] : [h('p', { class: 'hint', role: 'status' }, 'Reading Claude Code settings…')]
    const where = this.file ? h('p', { class: 'hint' }, `Saved in ${this.file}, under "env".`) : null
    this.el.replaceChildren(...[problem, ...rows, where].filter((node): node is HTMLElement => node !== null))
  }

  private row(feature: AgentFeature, on: boolean): HTMLElement {
    const toggle = h('button', {
      class: 'toggle', type: 'button', role: 'switch', 'aria-label': `${feature.label} on or off`, 'aria-checked': String(on),
      disabled: this.busy !== null, onClick: () => this.toggle(feature, !on)
    })
    const main = h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, feature.label), h('div', { class: 'mcp-meta' }, h('span', {}, on ? 'On' : 'Off'), h('span', {}, feature.env)), h('p', { class: 'hint' }, feature.description))
    return h('div', { class: 'set-row', 'data-feature': feature.id }, main, h('div', { class: 'set-control' }, toggle))
  }

  private toggle(feature: AgentFeature, on: boolean): void {
    this.busy = feature.id
    this.render()
    // The To-do card's hint reads these switches; let it ask again now instead of after its 30 s cache.
    void this.run(() => api.agentFeatures.set({ id: feature.id, on })).then(resetTodoTools)
  }
}
