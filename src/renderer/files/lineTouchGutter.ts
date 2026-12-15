import type { Extension } from '@codemirror/state'
import { GutterMarker, gutter } from '@codemirror/view'
import type { AgentFileTouch } from '../../shared/codeNavExtras'
import { touchMarkEl } from './annotationDom'

export interface LineTouchHooks {
  /** The mark was pressed: open the session behind it. */
  open(touch: AgentFileTouch): void
}

class TouchMarker extends GutterMarker {
  constructor(private readonly touch: AgentFileTouch) {
    super()
  }

  override eq(other: TouchMarker): boolean {
    return other.touch.sessionId === this.touch.sessionId && other.touch.at === this.touch.at && other.touch.precision === this.touch.precision
  }

  override toDOM(): HTMLElement {
    return touchMarkEl(this.touch)
  }
}

/** Which agent session changed each line, from the session logs. The mark's text says how the match was made. */
export function lineTouchGutter(lines: ReadonlyMap<number, AgentFileTouch>, hooks: LineTouchHooks): Extension {
  return gutter({
    class: 'cm-touch-gutter',
    lineMarker: (view, line) => {
      const touch = lines.get(view.state.doc.lineAt(line.from).number)
      return touch ? new TouchMarker(touch) : null
    },
    lineMarkerChange: () => true,
    domEventHandlers: {
      click(view, line) {
        const touch = lines.get(view.state.doc.lineAt(line.from).number)
        if (!touch) return false
        hooks.open(touch)
        return true
      }
    }
  })
}
