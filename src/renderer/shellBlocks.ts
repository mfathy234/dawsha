import { commandDuration, type ShellCommand } from '../shared/shellCommands'
import { h } from './dom'

export function filterShellOutput(command: string, output: string, query: string): string | null {
  const needle = query.trim().toLowerCase()
  if (!needle || command.toLowerCase().includes(needle)) return output
  return output.split('\n').filter(line => line.toLowerCase().includes(needle)).join('\n') || null
}

export interface ShellBlock {
  command: ShellCommand
  output: string
}

export class ShellBlocks {
  private readonly blocks: ShellBlock[] = []
  private readonly folded = new WeakSet<ShellBlock>()
  private readonly input = h('input', { type: 'search', placeholder: 'Filter commands or output', 'aria-label': 'Filter commands or output', autocomplete: 'off' })
  private readonly list = h('div', { class: 'shell-block-list' })
  private readonly toggle = h('button', { class: 'btn ghost small', type: 'button' })
  readonly el = h('div', { class: 'shell-blocks', hidden: true },
    h('div', { class: 'shell-block-tools' }, this.input, this.toggle), this.list)

  constructor() {
    this.input.addEventListener('input', () => this.render())
  }

  add(block: ShellBlock): void {
    this.blocks.push(block)
    if (this.blocks.length > 200) this.blocks.shift()
    if (!this.el.hidden) this.render()
  }

  show(): void {
    this.el.hidden = false
    this.render()
    this.input.focus()
    this.list.scrollTop = this.list.scrollHeight
  }

  private render(): void {
    const rows: HTMLDetailsElement[] = []
    const updateToggle = (): void => {
      this.toggle.disabled = !rows.length
      this.toggle.textContent = rows.length && rows.every(row => !row.open) ? 'Expand all' : 'Collapse all'
    }
    for (const block of this.blocks) {
      const { command, durationMs, exitCode } = block.command
      const output = filterShellOutput(command, block.output, this.input.value)
      if (output === null) continue
      const failed = exitCode !== null && exitCode !== 0
      const status = exitCode === null ? '' : failed ? `Exit ${exitCode}` : '✓'
      const row = h('details', { class: failed ? 'failed' : '', open: !!this.input.value.trim() || !this.folded.has(block) },
        h('summary', {}, h('span', { title: command }, command),
          h('span', { class: 'shell-block-status' }, status), h('time', {}, commandDuration(durationMs))),
        output ? h('pre', {}, output) : h('p', {}, 'No output'))
      row.addEventListener('toggle', () => {
        if (!this.list.contains(row)) return
        if (!this.input.value.trim()) {
          if (row.open) this.folded.delete(block)
          else this.folded.add(block)
        }
        updateToggle()
      })
      rows.push(row)
    }
    this.list.replaceChildren(...rows)
    if (!rows.length) this.list.append(h('p', {}, this.blocks.length ? 'No matching commands or output.' : 'Completed commands from PowerShell, bash or zsh will appear here.'))
    this.toggle.onclick = () => {
      const expand = rows.every(row => !row.open)
      for (const row of rows) row.open = expand
      updateToggle()
    }
    updateToggle()
  }
}
