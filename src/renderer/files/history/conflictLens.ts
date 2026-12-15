import { h } from '../../dom'
import { hasConflictMarkers, parseConflictMarkers, resolveMarker, type MarkerChoice } from '../../../shared/conflictMarkers'
import type { FileEditor } from '../editorApi'
import { decorated, onEditorChange } from '../editorHooks'
import type { SideViewHost } from '../sideViewRegistry'

const LENS_DELAY_MS = 150
const CHOICES: ReadonlyArray<{ id: MarkerChoice; label: string }> = [
  { id: 'ours', label: 'Accept current' },
  { id: 'theirs', label: 'Accept incoming' },
  { id: 'both', label: 'Accept both' }
]

/**
 * Buttons under the `<<<<<<<` line of a git conflict in the open file. Needs the editor's addZone (Worker 1's contract);
 * without it the file simply shows its markers. The text is only scanned after typing settles, and only when it contains markers.
 */
export class ConflictLens {
  private zones: Array<() => void> = []
  private shownFor: { editor: FileEditor; signature: string } | null = null
  private timer = 0
  private readonly stop: () => void

  constructor(private readonly host: SideViewHost) {
    this.stop = onEditorChange(() => {
      window.clearTimeout(this.timer)
      this.timer = window.setTimeout(() => this.update(), LENS_DELAY_MS)
    })
  }

  destroy(): void {
    this.stop()
    window.clearTimeout(this.timer)
    this.clear()
  }

  private clear(): void {
    for (const dispose of this.zones) dispose()
    this.zones = []
    this.shownFor = null
  }

  private update(): void {
    const editor = this.host.editor()
    const zone = decorated(editor).addZone
    if (!editor || !zone) {
      this.clear()
      return
    }
    const text = editor.docText()
    const conflicts = hasConflictMarkers(text) ? parseConflictMarkers(text) : []
    const signature = conflicts.map((conflict) => `${conflict.start}:${conflict.middle}:${conflict.end}`).join('|')
    if (conflicts.length === 0) {
      if (this.shownFor) this.clear()
      return
    }
    if (this.shownFor?.editor === editor && this.shownFor.signature === signature) return
    this.clear()
    this.shownFor = { editor, signature }
    for (const conflict of conflicts) {
      const lens = h('div', { class: 'files-conflict-lens', 'data-marker-conflict': String(conflict.start) },
        h('span', {}, `${conflict.ours.length} line${conflict.ours.length === 1 ? '' : 's'} current, ${conflict.theirs.length} incoming`),
        ...CHOICES.map((choice) => h('button', { class: 'files-lens-btn', type: 'button', 'data-lens': choice.id, onClick: () => editor.setText(resolveMarker(editor.getText(), conflict, choice.id)) }, choice.label)))
      this.zones.push(zone.call(editor, conflict.start - 1, lens, 28))
    }
  }
}
