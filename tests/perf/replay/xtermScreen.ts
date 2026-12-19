import { Terminal } from '@xterm/headless'
import { Fixture, Step, stepBytes } from './fixture'
import { Screen } from './compare'
import { loadTerminalUnicode } from '../../../src/shared/terminalUnicode'

/** Replays a terminal fixture and returns the visible screen. */
export async function screenAfter(fixture: Fixture): Promise<Screen> {
  const terminal = new Terminal({
    cols: fixture.cols,
    rows: fixture.rows,
    allowProposedApi: true,
    // Same as the app (src/renderer/terminalView.ts), so a shrink moves rows into history exactly as it does there.
    scrollback: 10000,
  })

  try {
    loadTerminalUnicode(terminal)

    for (const step of fixture.steps) {
      const bytes = stepBytes(step)
      if (bytes !== null) {
        await new Promise<void>((resolve) => {
          terminal.write(bytes, resolve)
        })
      } else if ('resize' in step) {
        terminal.resize(step.resize.cols, step.resize.rows)
      }
    }

    const buffer = terminal.buffer.active
    const lines: string[] = []
    for (let y = 0; y < terminal.rows; y++) {
      const line = buffer.getLine(buffer.viewportY + y)?.translateToString(true) ?? ''
      lines.push(line)
    }

    while (lines.length > 0 && lines[lines.length - 1] === '') {
      lines.pop()
    }

    return {
      lines,
      cursor: { row: buffer.cursorY, col: buffer.cursorX },
    }
  } finally {
    terminal.dispose()
  }
}
