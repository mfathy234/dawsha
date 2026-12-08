import type { SkillUse } from '../../shared/chatInventory'
import { h } from '../dom'
import { empty } from './inventoryRows'
import { INVENTORY_TEXT } from './inventoryText'

export interface SkillsActions {
  menu(skill: SkillUse, anchor: HTMLElement): void
}

/** One chip per skill: its name and how many times it ran; a leading slash marks one the person typed. A chip opens its actions. */
export function skillsBody(skills: readonly SkillUse[], actions: SkillsActions): Node[] {
  if (skills.length === 0) return [empty(INVENTORY_TEXT.noSkills)]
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
          skill.via === 'command' ? h('span', { class: 'inv-skill-slash', role: 'img', 'aria-label': INVENTORY_TEXT.typedAsCommand }, '/') : null,
          h('span', { class: 'inv-skill-name', dir: 'auto' }, skill.name),
          h('span', { class: 'inv-skill-uses' }, `×${skill.uses}`, h('span', { class: 'sr-only' }, ` ${INVENTORY_TEXT.uses(skill.uses)}`))
        )
        return h('li', { class: 'inv-skill-item', 'data-inv-item': `s:${skill.name}`, 'data-inv-sig': String(skill.uses) }, chip)
      })
    )
  ]
}
