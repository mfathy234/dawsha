export interface Rgba {
  r: number
  g: number
  b: number
  a: number
}

const byte = (value: number): number => Math.min(255, Math.max(0, Math.round(value)))
const hex2 = (value: number): string => byte(value).toString(16).padStart(2, '0')

/** Reads a colour the way the browser reports it: `rgb()`, `rgba()` or `color(srgb ...)`. Null for anything else. */
export function parseComputedColor(text: string): Rgba | null {
  const legacy = /^rgba?\(\s*([\d.]+)[ ,]+([\d.]+)[ ,]+([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/.exec(text.trim())
  if (legacy) return { r: Number(legacy[1]), g: Number(legacy[2]), b: Number(legacy[3]), a: alphaOf(legacy[4]) }
  const modern = /^color\(srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.]+%?))?\s*\)$/.exec(text.trim())
  if (modern) return { r: Number(modern[1]) * 255, g: Number(modern[2]) * 255, b: Number(modern[3]) * 255, a: alphaOf(modern[4]) }
  return null
}

function alphaOf(text: string | undefined): number {
  if (text === undefined) return 1
  return text.endsWith('%') ? Number.parseFloat(text) / 100 : Number(text)
}

/** `#rrggbb`, or `#rrggbbaa` when the colour is see-through: the only forms Monaco's themes accept. */
export function toHex({ r, g, b, a }: Rgba): string {
  return `#${hex2(r)}${hex2(g)}${hex2(b)}${a < 1 ? hex2(a * 255) : ''}`
}

/** The same colour with another opacity. */
export const withAlpha = (color: Rgba, a: number): Rgba => ({ ...color, a })

/** Resolves any CSS colour (a variable, a colour-mix) to its hex form by asking the browser. Falls back when it is not a colour. */
export function resolveColor(css: string, fallback: string, host: HTMLElement = document.body): Rgba {
  const probe = document.createElement('span')
  probe.style.color = fallback
  probe.style.color = css
  probe.style.display = 'none'
  host.append(probe)
  const computed = getComputedStyle(probe).color
  probe.remove()
  return parseComputedColor(computed) ?? parseComputedColor(fallback) ?? { r: 0, g: 0, b: 0, a: 1 }
}
