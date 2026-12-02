import type { IDisposable, Terminal } from '@xterm/xterm'
import { clipboardWrite, oscDirectory, oscProgress, type TerminalProgress } from '../shared/terminalOsc'

export interface TerminalOscHost {
  directory(folder: string): void
  progress(value: TerminalProgress): void
  clipboard(text: string): Promise<void>
}

export function registerTerminalOsc(term: Terminal, host: TerminalOscHost): IDisposable {
  const hooks = [
    term.parser.registerOscHandler(7, (data) => {
      const folder = oscDirectory(data)
      if (folder) host.directory(folder)
      return true
    }),
    term.parser.registerOscHandler(9, (data) => {
      const progress = oscProgress(data)
      if (progress) host.progress(progress)
      return true
    }),
    term.parser.registerOscHandler(52, (data) => {
      const text = clipboardWrite(data)
      if (text === null) return true
      // Programs may set the clipboard without asking; clipboardWrite never lets them read it.
      void host.clipboard(text).catch(() => undefined)
      return true
    })
  ]
  return { dispose: () => hooks.forEach((hook) => hook.dispose()) }
}
