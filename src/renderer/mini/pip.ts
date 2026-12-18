import { PALETTE_COLOURS } from '../../shared/companion'
import type { MiniPip } from '../../shared/miniWindow'
import { artFor, artKey, renderAccessory, renderPuppy } from '../companionArt'
import { h } from '../dom'

/** Pip's face in the Mini window: the owner's palette and accessory, the mood the sessions give. Motion is CSS and stops under reduced motion. */
export class PipFace {
  readonly el = h('span', { class: 'mini-pip pip-live', 'aria-hidden': 'true' })
  private readonly body = h('span', { class: 'mini-pip-body' })
  private readonly accessory = h('span', { class: 'mini-pip-acc' })
  private key = ''

  constructor(size: number) {
    this.el.style.setProperty('--pip-size', `${size}px`)
    this.el.append(this.body, this.accessory)
  }

  update(pip: MiniPip): void {
    const art = artFor({ mood: pip.mood, yawning: false, happy: false, confused: false, barking: false, waving: null })
    const key = `${artKey(art)}.${pip.palette}.${pip.accessory}`
    this.el.dataset.mood = pip.mood
    if (key === this.key) return
    this.key = key
    const [body, shade, accent, ink, cheek] = PALETTE_COLOURS[pip.palette]
    for (const [name, value] of Object.entries({ '--pet-body': body, '--pet-shade': shade, '--pet-accent': accent, '--pet-ink': ink, '--pet-cheek': cheek, '--pet-acc': '#fbbf24' })) this.el.style.setProperty(name, value)
    this.body.innerHTML = renderPuppy(art)
    this.accessory.innerHTML = renderAccessory(pip.accessory)
  }
}
