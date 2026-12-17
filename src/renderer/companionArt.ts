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
  return `<ellipse cx="${cx}" cy="66" rx="10.5" ry="${ry}" fill="${I}"/><ellipse cx="${cx}" cy="71" rx="6.5" ry="4.5" fill="#fff" opacity=".13"/><circle cx="${cx - 3.8}" cy="60.6" r="4.6" fill="#fff"/><circle cx="${cx + 4.2}" cy="71.6" r="2.2" fill="#fff"/>${extra}`
}

const spark = (cx: number): string => `<path d="M${cx + 7} 54l1.2 3 3 1.2-3 1.2-1.2 3-1.2-3-3-1.2 3-1.2Z" fill="#fff" opacity=".9"/>`

function eyesFor(kind: Eyes): string {
  switch (kind) {
    case 'open': return eye(46, 12) + eye(82, 12)
    case 'wide': return eye(46, 13, spark(46)) + eye(82, 13, spark(82))
    case 'down': return eye(46, 11.5) + eye(82, 11.5)
    case 'happy': return stroke('M36 70q10 -14 20 0M72 70q10 -14 20 0', 3.2)
    case 'closed': return stroke('M36 66q10 9 20 0M72 66q10 9 20 0', 3.2)
  }
}

function mouthFor(kind: Mouth): string {
  switch (kind) {
    case 'smile': return stroke('M64 83.5v3M57.5 88q3.2 4 6.5 -1.5q3.3 5.5 6.5 1.5', 2.2)
    case 'open': return `<path d="M56 86.5Q64 90 72 86.5Q71.5 99 64 99Q56.5 99 56 86.5Z" fill="${I}"/><path d="M59.5 94.5Q64 91.5 68.5 94.5Q67.5 99.5 64 99.5Q60.5 99.5 59.5 94.5Z" fill="${C}"/><path d="M64 83.5v3.5" stroke="${I}" stroke-width="2.2" stroke-linecap="round"/>`
    case 'pant': return `<path d="M58 87Q64 90.5 70 87Z" fill="${I}"/><path d="M60.5 88.5h7V95Q64 100.5 60.5 95Z" fill="${C}"/><path d="M64 88v5" stroke="${SH}" stroke-width="1.1" stroke-linecap="round" opacity=".7"/>`
    case 'o': return `<ellipse cx="64" cy="91.5" rx="4" ry="5" fill="${I}"/>`
    case 'flat': return stroke('M59 90.5h10', 2.2)
    case 'yawn': return `<ellipse cx="64" cy="92" rx="7" ry="9" fill="${I}"/><ellipse cx="64" cy="97" rx="4.5" ry="3" fill="${C}"/>`
  }
}

const EAR_L = 'M28 36C10 30 2 56 9 78C13 92 30 88 36 62Q38 46 28 36Z'
const EAR_R = 'M100 36C118 30 126 56 119 78C115 92 98 88 92 62Q90 46 100 36Z'

function head(state: ArtState): string {
  return `<g class="pet-head"><ellipse cx="64" cy="64" rx="50" ry="44" fill="${B}"/><path d="M16 70Q26 106 64 108Q102 106 112 70Q106 96 64 101Q22 96 16 70Z" fill="${SH}" opacity=".42"/><ellipse cx="44" cy="37" rx="21" ry="9" fill="#fff" opacity=".2" transform="rotate(-18 44 37)"/>
<g class="pet-ear-left"><g class="pet-ear-twitch"><path d="${EAR_L}" fill="${A}"/><path d="M27 46C16 44 12 62 16 76C20 82 28 74 30 62Z" fill="#fff" opacity=".24"/></g></g><g class="pet-ear-right"><g class="pet-ear-twitch r"><path d="${EAR_R}" fill="${A}"/><path d="M101 46C112 44 116 62 112 76C108 82 100 74 98 62Z" fill="#fff" opacity=".24"/></g></g>
<path d="M56 21Q58 11 66 14Q72 17 69 23Q64 18 56 21Z" fill="${A}"/>
<ellipse cx="64" cy="85" rx="21" ry="14" fill="#fff" opacity=".2"/>
<g class="pet-eyes">${eyesFor(state.eyes)}</g>
<ellipse class="pet-cheek" cx="25" cy="82" rx="9" ry="5.2" fill="${C}"/><ellipse class="pet-cheek" cx="103" cy="82" rx="9" ry="5.2" fill="${C}"/>
<path d="M58 78.5Q58 75.5 64 75.5Q70 75.5 70 78.5Q70 83.5 64 84.5Q58 83.5 58 78.5Z" fill="${I}"/><ellipse cx="61.5" cy="77.3" rx="2.2" ry="1.1" fill="#fff" opacity=".75"/><g class="pet-mouth">${mouthFor(state.mouth)}</g></g>`
}

function sleeping(state: ArtState): string {
  return `<g class="pet-tail"><path d="M88 112C112 112 120 94 108 88C100 85 100 94 106 97C108 102 98 106 88 104Z" fill="${A}"/></g><g class="pet-body"><ellipse cx="64" cy="112" rx="34" ry="10" fill="${B}"/></g><g transform="translate(0 26) scale(1 .8)">${head(state)}</g>
<g class="pet-paws"><ellipse class="pet-paw-l" cx="46" cy="118" rx="12" ry="6" fill="${A}"/><ellipse class="pet-paw-r" cx="70" cy="119" rx="10" ry="5" fill="${A}"/></g>`
}

function sitting(state: ArtState): string {
  const held = state.pose === 'held'
  const body = held
    ? `<path d="M48 100Q64 90 80 100V108H48Z" fill="${B}"/>`
    : `<g class="pet-body"><path d="M47 102Q47 91 64 91Q81 91 81 102V112Q81 122 64 122Q47 122 47 112Z" fill="${B}"/><path d="M48 110Q64 120 80 110Q80 122 64 122Q48 122 48 110Z" fill="${SH}" opacity=".55"/><ellipse cx="64" cy="108" rx="11" ry="10" fill="#fff" opacity=".32"/></g>`
  const paws = held
    ? `<path class="pet-paw-l" d="M46 104Q42 126 52 126Q59 126 59 106Z" fill="${A}"/><path class="pet-paw-r" d="M69 106Q69 126 76 126Q86 126 82 104Z" fill="${A}"/>`
    : `<g class="pet-paw-l"><ellipse cx="52" cy="119" rx="9" ry="6" fill="${A}"/><path d="M49.5 118.5v3M54.5 118.5v3" stroke="${SH}" stroke-width="1.2" stroke-linecap="round" opacity=".7"/></g><g class="pet-paw-r"><ellipse cx="76" cy="119" rx="9" ry="6" fill="${A}"/><path d="M73.5 118.5v3M78.5 118.5v3" stroke="${SH}" stroke-width="1.2" stroke-linecap="round" opacity=".7"/></g>`
  const tail = state.cheer ? 'M79 105C102 98 112 82 102 78C96 77 100 92 79 96Z' : 'M79 108C100 110 112 99 106 90C102 86 100 99 80 99Z'
  const sparkles = state.cheer
    ? `<path d="M14 22L16.5 29 23 31.5 16.5 34 14 41 11.5 34 5 31.5 11.5 29ZM112 18L114 23 119 25 114 27 112 32 110 27 105 25 110 23Z" fill="${C}"/>`
    : ''
  return `<g class="pet-tail"><path d="${tail}" fill="${A}"/></g>${body}${head(state)}<g class="pet-paws">${paws}</g>${sparkles}`
}

export function renderPuppy(state: ArtState): string {
  const classes = ['pet-svg', state.cheer ? 'pet-cheer' : '', state.eyes === 'wide' && state.mouth === 'flat' ? 'pet-puzzled' : ''].filter(Boolean).join(' ')
  return `<svg class="${classes}" viewBox="0 0 128 128" aria-hidden="true">${state.pose === 'sleep' ? sleeping(state) : sitting(state)}</svg>`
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
