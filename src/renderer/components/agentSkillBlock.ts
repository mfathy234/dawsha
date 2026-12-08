import { SKILL_AGENTS, skillCurrent, skillInstalled, skillSummary, type SkillChange, type SkillStatus } from '../../shared/agentSkill'
import { SKILL_NAME } from '../../shared/dawshaSkill'
import { api } from '../api'
import { h } from '../dom'
import { confirmDialog } from './dialogs'
import { toast } from './toast'

const NAMES = { claude: 'Claude', codex: 'Codex', gemini: 'Gemini' } as const

/** The settings row that teaches agents the dawsha agent commands: install, reinstall and remove the skill, with what is installed where. */
export class AgentSkillBlock {
  readonly el = h('div', { class: 'rulebox agent-skill' })
  private status: SkillStatus | null = null
  private busy = false

  constructor() {
    this.draw()
    void this.refresh()
  }

  async refresh(): Promise<void> {
    this.status = await api.agentSkillStatus().catch(() => null)
    this.draw()
  }

  private async change(run: () => Promise<SkillChange>, done: string): Promise<void> {
    this.busy = true
    this.draw()
    const result = await run().catch((error: Error): SkillChange => ({ ok: false, error: error.message }))
    this.busy = false
    if (result.ok) {
      this.status = result.status
      toast(done, 'info')
    } else toast(result.error)
    this.draw()
  }

  private async remove(): Promise<void> {
    const where = this.status ? SKILL_AGENTS.filter((agent) => this.status?.[agent] !== 'missing').map((agent) => NAMES[agent]).join(', ') : ''
    const confirmed = await confirmDialog({
      title: `Remove the ${SKILL_NAME} skill?`,
      body: `This deletes the Dawsha skill (skills/${SKILL_NAME}/SKILL.md) from ${where || 'every agent'}. Agents stop knowing the dawsha agent commands. Your other skills stay.`,
      confirmLabel: `Remove the ${SKILL_NAME} skill`
    })
    if (confirmed) await this.change(() => api.agentSkillRemove(), 'Removed the Dawsha skill')
  }

  private draw(): void {
    const status = this.status
    const installed = status ? skillInstalled(status) : false
    const current = status ? skillCurrent(status) : false
    const install = h('button', { class: 'btn small', type: 'button', disabled: this.busy || (installed && current), onClick: () => void this.change(() => api.agentSkillInstall(), 'Installed the Dawsha skill') }, installed ? (current ? 'Installed' : 'Update skill') : 'Install skill')
    const remove = installed ? h('button', { class: 'btn small danger-text', type: 'button', disabled: this.busy, onClick: () => void this.remove() }, 'Remove…') : null
    this.el.replaceChildren(
      h('div', { class: 'line' }, h('span', { class: 'set-name grow' }, 'The Dawsha skill teaches an agent the commands.'), install, remove),
      h('span', { class: 'cnt-note' }, status ? skillSummary(status) : 'Checking what is installed…'))
  }
}
