import { COMPANION_PALETTES, PALETTE_COLOURS, type CompanionPalette } from './companion'
import type { TrayPipState } from './miniPip'

export const TRAY_PIP_SIZE = 32
export const TRAY_PIP_SCALE = 2

export interface TrayPipMessage { state: TrayPipState; palette: CompanionPalette }

export function isTrayPipMessage(value: unknown): value is TrayPipMessage {
  if (!value || typeof value !== 'object') return false
  const v = value as Record<string, unknown>
  return (v.state === 'needs' || v.state === 'working' || v.state === 'quiet') && (COMPANION_PALETTES as readonly unknown[]).includes(v.palette) && Object.keys(v).length === 2
}

type Rgb = readonly [number, number, number]
const parse = (hex: string): Rgb => [parseInt(hex.slice(1, 3), 16), parseInt(hex.slice(3, 5), 16), parseInt(hex.slice(5, 7), 16)]
const INK: Rgb = [0x10, 0x14, 0x1a]
const WHITE: Rgb = [255, 255, 255]
const BADGE: Readonly<Record<TrayPipState, Rgb | null>> = { needs: [0xf5, 0xa5, 0x24], working: [0x34, 0xd3, 0x99], quiet: null }

interface Ellipse { cx: number; cy: number; rx: number; ry: number; colour: Rgb }
const inside = (e: Ellipse, x: number, y: number): boolean => ((x - e.cx) / e.rx) ** 2 + ((y - e.cy) / e.ry) ** 2 <= 1

/** Pip's face as a premultiplied 32x32 BGRA bitmap (for a 16 pixel tray icon at 2x): ears and head in the palette, eyes by state, and a badge for needs you / working. */
export function trayPipBitmap(state: TrayPipState, palette: CompanionPalette): Buffer {
  const [body, , accent] = PALETTE_COLOURS[palette]
  const bodyColour = parse(body)
  const accentColour = parse(accent)
  const eyeRy = state === 'quiet' ? 1 : state === 'needs' ? 3.4 : 2.5
  const eyes = (cx: number): Ellipse[] => state === 'needs'
    ? [{ cx, cy: 18, rx: 2.8, ry: eyeRy, colour: INK }, { cx: cx - 0.9, cy: 16.8, rx: 1, ry: 1, colour: WHITE }]
    : [{ cx, cy: state === 'quiet' ? 19 : 18, rx: state === 'quiet' ? 2.8 : 2.2, ry: eyeRy, colour: INK }]
  const layers: Ellipse[] = [
    { cx: 6.5, cy: 12, rx: 4.6, ry: 8, colour: accentColour }, { cx: 25.5, cy: 12, rx: 4.6, ry: 8, colour: accentColour },
    { cx: 16, cy: 19, rx: 13.5, ry: 11.5, colour: bodyColour },
    ...eyes(10.5), ...eyes(21.5),
    { cx: 16, cy: 23.4, rx: 2.2, ry: 1.5, colour: INK }
  ]
  const badge = BADGE[state]
  const data = Buffer.alloc(TRAY_PIP_SIZE * TRAY_PIP_SIZE * 4)
  const samples = 3
  for (let y = 0; y < TRAY_PIP_SIZE; y++) {
    for (let x = 0; x < TRAY_PIP_SIZE; x++) {
      let r = 0, g = 0, b = 0, covered = 0
      for (let sy = 0; sy < samples; sy++) {
        for (let sx = 0; sx < samples; sx++) {
          const px = x + (sx + 0.5) / samples
          const py = y + (sy + 0.5) / samples
          let colour: Rgb | null = null
          for (const layer of layers) if (inside(layer, px, py)) colour = layer.colour
          if (badge) {
            if (inside({ cx: 25, cy: 7, rx: 7, ry: 7, colour: INK }, px, py)) colour = INK
            if (inside({ cx: 25, cy: 7, rx: 5.2, ry: 5.2, colour: badge }, px, py)) colour = badge
          }
          if (colour) { r += colour[0]; g += colour[1]; b += colour[2]; covered++ }
        }
      }
      if (covered === 0) continue
      const at = (y * TRAY_PIP_SIZE + x) * 4
      data[at] = Math.round(b / (samples * samples))
      data[at + 1] = Math.round(g / (samples * samples))
      data[at + 2] = Math.round(r / (samples * samples))
      data[at + 3] = Math.round(255 * covered / (samples * samples))
    }
  }
  return data
}
