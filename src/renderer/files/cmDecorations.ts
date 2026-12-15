import { RangeSet, StateEffect, StateField, type Extension, type Range } from '@codemirror/state'
import { Decoration, EditorView, GutterMarker, WidgetType, gutter, type DecorationSet } from '@codemirror/view'
import type { DecorationKind, EditorDecoration } from './editorApi'

const GUTTER_KINDS: ReadonlySet<DecorationKind> = new Set<DecorationKind>([
  'breakpoint', 'breakpoint-disabled', 'breakpoint-condition', 'logpoint', 'run-entry', 'test-run', 'test-pass', 'test-fail'
])

const LINE_KINDS: ReadonlySet<DecorationKind> = new Set<DecorationKind>([
  'current-line', 'coverage-hit', 'coverage-partial', 'coverage-miss'
])

const setLayer = StateEffect.define<{ layer: string; items: readonly EditorDecoration[] }>()
const addZoneEffect = StateEffect.define<{ id: number; line: number; element: HTMLElement; height: number }>()
const removeZoneEffect = StateEffect.define<number>()

class MarkerDot extends GutterMarker {
  constructor(readonly kind: DecorationKind, readonly hover: string | undefined) {
    super()
  }

  override eq(other: MarkerDot): boolean {
    return other.kind === this.kind && other.hover === this.hover
  }

  override toDOM(): HTMLElement {
    const dot = document.createElement('span')
    dot.className = `cm-deco-dot cm-deco-${this.kind}`
    if (this.hover) dot.title = this.hover
    return dot
  }
}

class AfterText extends WidgetType {
  constructor(readonly text: string, readonly kind: DecorationKind) {
    super()
  }

  override eq(other: AfterText): boolean {
    return other.text === this.text && other.kind === this.kind
  }

  override toDOM(): HTMLElement {
    const span = document.createElement('span')
    span.className = `cm-deco-after cm-deco-after-${this.kind}`
    span.textContent = this.text
    return span
  }

  override ignoreEvent(): boolean {
    return true
  }
}

class ZoneWidget extends WidgetType {
  constructor(readonly id: number, readonly element: HTMLElement, readonly height: number) {
    super()
  }

  override eq(other: ZoneWidget): boolean {
    return other.id === this.id
  }

  override toDOM(): HTMLElement {
    return this.element
  }

  override get estimatedHeight(): number {
    return this.height
  }

  override ignoreEvent(): boolean {
    return true
  }
}

interface DecoState {
  layers: ReadonlyMap<string, readonly EditorDecoration[]>
  decorations: DecorationSet
  markers: RangeSet<GutterMarker>
  zones: DecorationSet
}

function clampLine(doc: { lines: number }, line: number): number {
  return Math.min(Math.max(Math.trunc(line), 1), doc.lines)
}

function build(state: { doc: import('@codemirror/state').Text }, layers: ReadonlyMap<string, readonly EditorDecoration[]>): Pick<DecoState, 'decorations' | 'markers'> {
  const decorations: Range<Decoration>[] = []
  const markers: Range<GutterMarker>[] = []
  const doc = state.doc
  for (const items of layers.values()) {
    for (const item of items) {
      if (item.line < 1 || item.line > doc.lines) continue
      const line = doc.line(clampLine(doc, item.line))
      if (GUTTER_KINDS.has(item.kind)) markers.push(new MarkerDot(item.kind, item.hover).range(line.from))
      if (LINE_KINDS.has(item.kind)) decorations.push(Decoration.line({ class: `cm-deco-line cm-deco-${item.kind}`, attributes: item.hover ? { title: item.hover } : undefined }).range(line.from))
      if (item.kind.startsWith('diagnostic-')) {
        const endLine = doc.line(clampLine(doc, item.endLine ?? item.line))
        const from = Math.min(line.from + Math.max((item.column ?? 1) - 1, 0), line.to)
        const to = item.endColumn === undefined && item.endLine === undefined ? line.to : Math.min(endLine.from + Math.max((item.endColumn ?? 1) - 1, 0), endLine.to)
        if (to > from) decorations.push(Decoration.mark({ class: `cm-deco-${item.kind}`, attributes: item.hover ? { title: item.hover } : undefined }).range(from, to))
      }
      if (item.after) decorations.push(Decoration.widget({ widget: new AfterText(item.after, item.kind), side: 1 }).range(line.to))
    }
  }
  return {
    decorations: Decoration.set(decorations, true),
    markers: RangeSet.of(markers, true)
  }
}

const decoField = StateField.define<DecoState>({
  create: () => ({ layers: new Map(), decorations: Decoration.none, markers: RangeSet.empty, zones: Decoration.none }),
  update(value, transaction) {
    let { layers, decorations, markers, zones } = value
    let rebuilt = false
    for (const effect of transaction.effects) {
      if (effect.is(setLayer)) {
        const next = new Map(layers)
        if (effect.value.items.length === 0) next.delete(effect.value.layer)
        else next.set(effect.value.layer, effect.value.items)
        layers = next
        rebuilt = true
      } else if (effect.is(addZoneEffect)) {
        const doc = transaction.state.doc
        const at = doc.line(clampLine(doc, effect.value.line)).to
        const widget = new ZoneWidget(effect.value.id, effect.value.element, effect.value.height)
        zones = zones.update({ add: [Decoration.widget({ widget, block: true, side: 1 }).range(at)] })
      } else if (effect.is(removeZoneEffect)) {
        const id = effect.value
        zones = zones.update({ filter: (_from, _to, deco) => (deco.spec.widget as ZoneWidget).id !== id })
      }
    }
    if (rebuilt) {
      const built = build(transaction.state, layers)
      decorations = built.decorations
      markers = built.markers
    } else if (transaction.docChanged) {
      decorations = decorations.map(transaction.changes)
      markers = markers.map(transaction.changes)
    }
    if (transaction.docChanged) zones = zones.map(transaction.changes)
    return { layers, decorations, markers, zones }
  },
  provide: (field) => [
    EditorView.decorations.from(field, (value) => value.decorations),
    EditorView.decorations.from(field, (value) => value.zones)
  ]
})

export interface CmDecorations {
  extension: Extension
  setDecorations(view: EditorView, layer: string, items: readonly EditorDecoration[]): void
  onGutterClick(cb: (line: number, decoration: DecorationKind | null, event: MouseEvent) => void): () => void
  addZone(view: EditorView, line: number, element: HTMLElement, height: number): () => void
}

/** Decorations, gutter dots, click handling and inline zones for one CodeMirror editor. */
export function createCmDecorations(): CmDecorations {
  const listeners = new Set<(line: number, decoration: DecorationKind | null, event: MouseEvent) => void>()
  let zoneCount = 0

  const decorationGutter = gutter({
    class: 'cm-deco-gutter',
    markers: (view) => view.state.field(decoField).markers,
    initialSpacer: () => new MarkerDot('breakpoint', undefined),
    domEventHandlers: {
      mousedown(view, block, event) {
        const doc = view.state.doc
        const line = doc.lineAt(block.from)
        let found: DecorationKind | null = null
        view.state.field(decoField).markers.between(line.from, line.from, (_from, _to, marker) => {
          found ??= (marker as MarkerDot).kind
        })
        for (const cb of listeners) cb(line.number, found, event as MouseEvent)
        return listeners.size > 0
      }
    }
  })

  return {
    extension: [decoField, decorationGutter],
    setDecorations(view, layer, items) {
      view.dispatch({ effects: setLayer.of({ layer, items }) })
    },
    onGutterClick(cb) {
      listeners.add(cb)
      return () => {
        listeners.delete(cb)
      }
    },
    addZone(view, line, element, height) {
      zoneCount += 1
      const id = zoneCount
      view.dispatch({ effects: addZoneEffect.of({ id, line, element, height }) })
      return () => {
        view.dispatch({ effects: removeZoneEffect.of(id) })
      }
    }
  }
}
