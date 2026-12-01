import type { SkillUse } from '../../shared/chatInventory'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { quiet } from './todoSection'
import { INVENTORY_TEXT } from './inventoryText'

export interface SkillsActions {
  menu(skill: SkillUse, anchor: HTMLElement): void
}

/** One chip per skill: its name, how many times it ran, and how it was started. A chip opens its actions. */
export function skillsBody(skills: readonly SkillUse[], actions: SkillsActions): Node[] {
  if (skills.length === 0) return [quiet(INVENTORY_TEXT.noSkills)]
  return [
    h(
      'ul',
      { class: 'inv-skills' },
      ...skills.map((skill) => {
        const chip: HTMLButtonElement = h(
          'button',
          {
            class: 'inv-skill',
            type: 'button',
            title: skill.path ?? skill.name,
            'aria-haspopup': 'menu',
            'data-inv-focus': `s:${skill.name}`,
            onClick: () => actions.menu(skill, chip)
          },
          h('span', { class: 'inv-skill-icon', 'aria-hidden': 'true' }, icon(ICONS.navSkills)),
          h('span', { class: 'inv-skill-name' }, skill.name),
          skill.via === 'command' ? h('span', { class: 'inv-tag' }, INVENTORY_TEXT.typed) : null,
          h('span', { class: 'inv-pill' }, `×${skill.uses}`, h('span', { class: 'sr-only' }, ` ${INVENTORY_TEXT.uses(skill.uses)}`))
        )
        return h('li', { class: 'inv-skill-item', 'data-inv-item': `s:${skill.name}`, 'data-inv-sig': String(skill.uses) }, chip)
      })
    )
  ]
}
