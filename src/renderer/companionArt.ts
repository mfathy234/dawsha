import type { CompanionAccessory, CompanionMood } from '../shared/companion'

/** Pip, the chibi pup, drawn from a few face states so every mood shares one head. Colours come from the --pet-* variables. */
export type Pose = 'sit' | 'sleep' | 'held'
export type Eyes = 'open' | 'wide' | 'down' | 'happy' | 'closed'
export type Mouth = 'smile' | 'open' | 'pant' | 'o' | 'flat' | 'yawn'
export interface ArtState { readonly pose: Pose; readonly eyes: Eyes; readonly mouth: Mouth; readonly cheer: boolean }

export interface ArtMoment {
  readonly mood: CompanionMood
  readonly yawning: boolean
  readonly happy: boolean
  readonly confused: boolean
  readonly barking: boolean
  readonly waving: boolean | null
}

const I = 'var(--pet-ink)'
const C = 'var(--pet-cheek)'
const A = 'var(--pet-accent)'
const B = 'var(--pet-body)'
const SH = 'var(--pet-shade)'

/** Which face the puppy wears right now; the first matching moment wins. */
export function artFor(moment: ArtMoment): ArtState {
  const { mood } = moment
  const sit = (eyes: Eyes, mouth: Mouth, cheer = false): ArtState => ({ pose: 'sit', eyes, mouth, cheer })
  if (mood === 'sleeping') return { pose: 'sleep', eyes: 'closed', mouth: 'flat', cheer: false }
  if (moment.yawning) return sit('closed', 'yawn')
  if (mood === 'held') return { pose: 'held', eyes: 'wide', mouth: 'o', cheer: false }
  if (moment.waving !== null) return sit(moment.waving ? 'happy' : 'wide', 'open')
  if (mood === 'done') return sit('happy', 'open', true)
  if (mood === 'waiting') return sit('wide', moment.barking ? 'open' : 'smile')
  if (moment.confused) return sit('wide', 'flat')
  if (moment.happy) return sit('happy', 'open')
  if (mood === 'focused') return sit('wide', 'smile')
  if (mood === 'working') return sit('down', 'pant')
  return sit('open', 'smile')
}

export const artKey = (state: ArtState): string => `${state.pose}.${state.eyes}.${state.mouth}.${state.cheer ? 1 : 0}`

const stroke = (d: string, width = 2.5): string => `<path d="${d}" fill="none" stroke="${I}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"/>`

function eye(cx: number, ry: number, extra = ''): string {
  return `<ellipse cx="${cx}" cy="66" rx="9" ry="${ry}" fill="${I}"/><circle cx="${cx - 3.2}" cy="61.5" r="3.8" fill="#fff"/><circle cx="${cx + 3.6}" cy="71" r="1.9" fill="#fff"/>${extra}`
}

const spark = (cx: number): string => `<path d="M${cx + 6} 55l1.2 3 3 1.2-3 1.2-1.2 3-1.2-3-3-1.2 3-1.2Z" fill="#fff" opacity=".9"/>`

function eyesFor(kind: Eyes): string {
  switch (kind) {
    case 'open': return eye(46, 10.5) + eye(82, 10.5)
    case 'wide': return eye(46, 11.5, spark(46)) + eye(82, 11.5, spark(82))
    case 'down': return eye(46, 10) + eye(82, 10)
    case 'happy': return stroke('M37 69q9 -11 18 0M73 69q9 -11 18 0', 3)
    case 'closed': return stroke('M37 66q9 8 18 0M73 66q9 8 18 0', 3)
  }
}

function mouthFor(kind: Mouth): string {
  switch (kind) {
    case 'smile': return stroke('M58 87q3 4 6 0q3 4 6 0', 2.2)
    case 'open': return `<path d="M57 86Q64 88 71 86Q70 98 64 98Q58 98 57 86Z" fill="${I}"/><ellipse cx="64" cy="94" rx="3.5" ry="2.5" fill="${C}"/>`
    case 'pant': return `<path d="M58 86Q64 90 70 86Z" fill="${I}"/><path d="M61 88h6v7Q64 100 61 95Z" fill="${C}"/>`
    case 'o': return `<ellipse cx="64" cy="91" rx="4" ry="5" fill="${I}"/>`
    case 'flat': return stroke('M59 90h10', 2.2)
    case 'yawn': return `<ellipse cx="64" cy="92" rx="7" ry="9" fill="${I}"/><ellipse cx="64" cy="97" rx="4.5" ry="3" fill="${C}"/>`
  }
}

function head(state: ArtState): string {
  return `<ellipse cx="64" cy="64" rx="47" ry="42" fill="${B}"/><path d="M19 72Q29 106 64 107Q99 106 109 72Q103 94 64 100Q25 94 19 72Z" fill="${SH}" opacity=".5"/>
<g class="pet-ear-left"><path d="M26 40C8 34 2 62 12 82C18 92 30 80 34 58Z" fill="${A}"/></g><g class="pet-ear-right"><path d="M102 40C120 34 126 62 116 82C110 92 98 80 94 58Z" fill="${A}"/></g>
<path d="M58 22Q64 12 70 22Q64 20 58 22Z" fill="${A}"/>
<g class="pet-eyes">${eyesFor(state.eyes)}</g>
<ellipse class="pet-cheek" cx="27" cy="82" rx="8" ry="4.6" fill="${C}"/><ellipse class="pet-cheek" cx="101" cy="82" rx="8" ry="4.6" fill="${C}"/>
<ellipse cx="64" cy="84" rx="13" ry="9" fill="#fff" opacity=".16"/><path d="M59 78Q64 75 69 78Q69 82 64 84Q59 82 59 78Z" fill="${I}"/><g class="pet-mouth">${mouthFor(state.mouth)}</g>`
}

function sleeping(state: ArtState): string {
  return `<g class="pet-tail"><path d="M88 112C112 112 120 94 108 88C100 85 100 94 106 97C108 102 98 106 88 104Z" fill="${A}"/></g><g transform="translate(0 26) scale(1 .8)">${head(state)}</g>
<g class="pet-paws"><ellipse class="pet-paw-l" cx="46" cy="118" rx="12" ry="6" fill="${A}"/><ellipse class="pet-paw-r" cx="70" cy="119" rx="10" ry="5" fill="${A}"/></g>`
}

function sitting(state: ArtState): string {
  const held = state.pose === 'held'
  const body = held
    ? `<path d="M46 100Q64 90 82 100V108H46Z" fill="${B}"/>`
    : `<path d="M44 102Q44 90 64 90Q84 90 84 102V110Q84 120 64 120Q44 120 44 110Z" fill="${B}"/><path d="M46 108Q64 118 82 108Q82 120 64 120Q46 120 46 108Z" fill="${SH}" opacity=".6"/>`
  const paws = held
    ? `<path class="pet-paw-l" d="M44 104Q40 126 50 126Q58 126 58 106Z" fill="${A}"/><path class="pet-paw-r" d="M70 106Q70 126 78 126Q88 126 84 104Z" fill="${A}"/>`
    : `<ellipse class="pet-paw-l" cx="49" cy="119" rx="10" ry="6.5" fill="${A}"/><ellipse class="pet-paw-r" cx="79" cy="119" rx="10" ry="6.5" fill="${A}"/>`
  const tail = state.cheer ? 'M84 104C106 98 114 82 104 78C98 77 102 92 84 96Z' : 'M84 106C104 108 114 98 108 90C104 87 102 98 86 98Z'
  const sparkles = state.cheer
    ? `<path d="M14 22L16.5 29 23 31.5 16.5 34 14 41 11.5 34 5 31.5 11.5 29ZM112 18L114 23 119 25 114 27 112 32 110 27 105 25 110 23Z" fill="${C}"/>`
    : ''
  return `<g class="pet-tail"><path d="${tail}" fill="${A}"/></g>${body}${head(state)}<g class="pet-paws">${paws}</g>${sparkles}`
}

export function renderPuppy(state: ArtState): string {
  return `<svg viewBox="0 0 128 128" aria-hidden="true">${state.pose === 'sleep' ? sleeping(state) : sitting(state)}</svg>`
}

const ACCESSORY_SHAPES: Readonly<Record<Exclude<CompanionAccessory, 'none'>, string>> = {
  bow: '<path d="M32 38Q15 23 17 40Q14 54 32 46Q48 57 47 41Q48 27 32 38Z" fill="var(--pet-acc)"/><ellipse cx="32" cy="42" rx="4" ry="5" fill="var(--pet-acc)"/><path d="M28 39l-3 -2m11 8 4 2" fill="none" stroke="var(--pet-ink)" stroke-width="1.5" stroke-linecap="round"/>',
  cap: '<path d="M36 36Q37 15 61 15Q84 15 88 36Z" fill="var(--pet-acc)"/><path d="M34 34H91Q102 34 105 40Q85 47 68 41H34Z" fill="var(--pet-acc)"/><path d="M61 19Q68 25 68 34M38 36H91" fill="none" stroke="var(--pet-ink)" stroke-width="1.5" stroke-linecap="round"/><ellipse cx="61" cy="15" rx="3" ry="2" fill="var(--pet-acc)"/>',
  glasses: '<circle cx="48" cy="64" r="12" fill="none" stroke="var(--pet-acc)" stroke-width="3"/><circle cx="79" cy="64" r="12" fill="none" stroke="var(--pet-acc)" stroke-width="3"/><path d="M60 62Q64 59 67 62M36 61l-8 -3M91 61l9 -3" fill="none" stroke="var(--pet-acc)" stroke-width="3" stroke-linecap="round"/>',
  scarf: '<path d="M34 91Q64 101 94 91L92 101Q66 111 35 102ZM77 103L89 102 95 118 82 119Z" fill="var(--pet-acc)"/><path d="M39 99Q64 105 83 99M84 115l7 -1" fill="none" stroke="var(--pet-ink)" stroke-width="1.5" stroke-linecap="round"/>',
  headphones: '<path d="M23 58V49C23 10 105 10 105 49V58" fill="none" stroke="var(--pet-acc)" stroke-width="3" stroke-linecap="round"/><path d="M20 51Q16 51 16 57V70Q16 77 23 77H28V51ZM100 51H105Q112 51 112 58V70Q112 77 105 77H100Z" fill="var(--pet-acc)"/><path d="M22 57v14M106 57v14" fill="none" stroke="var(--pet-ink)" stroke-width="2" stroke-linecap="round"/>',
  'party-hat': '<path d="M43 36L64 5 85 36Q64 45 43 36Z" fill="var(--pet-acc)"/><path d="M55 20l18 4M49 29l29 4" fill="none" stroke="var(--pet-ink)" stroke-width="2" stroke-linecap="round"/><ellipse cx="64" cy="7" rx="4" ry="4" fill="var(--pet-acc)"/>'
}

const FIT_TO_HEAD = 'translate(64 64) scale(1.1) translate(-64 -64) translate(0 -1)'

export function renderAccessory(accessory: CompanionAccessory): string {
  if (accessory === 'none') return ''
  return `<svg viewBox="0 0 128 128" role="img" aria-label="Dawsha accessory: ${accessory}"><g transform="${FIT_TO_HEAD}">${ACCESSORY_SHAPES[accessory]}</g></svg>`
}

export const HEART_SVG = '<svg viewBox="0 0 20 18" aria-hidden="true"><path d="M10 17C-6 7 3 -2 10 4C17 -2 26 7 10 17Z" fill="var(--pet-cheek)"/></svg>'
