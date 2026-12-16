import { resolve } from 'node:path'
import { app, ipcMain, type BrowserWindow } from 'electron'
import { HELP_TEXT, cliWords, parseCli, type CliCommand, type CliReply, type CliRequest } from '../shared/cli'
import { IPC } from '../shared/ipc'

const RENDERER_WAIT_MS = 30_000
const COMMAND_WAIT_MS = 60_000

export class CliRunner {
  private ready = false
  private waiting: (() => void)[] = []
  private counter = 0
  private agentControl: ((request: CliRequest) => Promise<CliReply>) | null = null
  private http: ((request: CliRequest) => Promise<CliReply>) | null = null
  private missions: ((request: CliRequest) => Promise<CliReply>) | null = null

  constructor(private readonly getWindow: () => BrowserWindow | null) {
    ipcMain.on(IPC.cliReady, () => {
      this.ready = true
      for (const release of this.waiting.splice(0)) release()
    })
  }

  /** Where `dawsha agent ...` requests go; they carry a pane secret and are checked there, never here. */
  useAgentControl(handler: (request: CliRequest) => Promise<CliReply>): void {
    this.agentControl = handler
  }

  /** HTTP runs in main and authenticates the pane through the same registry as agent control. */
  useHttp(handler: (request: CliRequest) => Promise<CliReply>): void {
    this.http = handler
  }

  /** The dawsha-missions MCP server. Like HTTP, it runs in main and checks the pane secret there. */
  useMissions(handler: (request: CliRequest) => Promise<CliReply>): void {
    this.missions = handler
  }

  private whenReady(): Promise<boolean> {
    if (this.ready) return Promise.resolve(true)
    return new Promise((done) => {
      const timer = setTimeout(() => done(false), RENDERER_WAIT_MS)
      this.waiting.push(() => {
        clearTimeout(timer)
        done(true)
      })
    })
  }

  private reveal(): void {
    const window = this.getWindow()
    if (!window || window.isDestroyed()) return
    if (window.isMinimized()) window.restore()
    window.show()
    window.focus()
  }

  async openSessionPicker(): Promise<void> {
    if (!(await this.whenReady())) return
    this.reveal()
    const window = this.getWindow()
    if (window && !window.isDestroyed()) window.webContents.send(IPC.desktopNewSession)
  }

  /** Sends a command to the window and waits for its reply. Gives up after the given limit. */
  forward(command: CliCommand, limitMs: number = COMMAND_WAIT_MS): Promise<CliReply> {
    const window = this.getWindow()
    if (!window || window.isDestroyed()) return Promise.resolve({ ok: false, exit: 1, out: 'dawsha: the window is not open.' })
    this.counter += 1
    const id = this.counter
    return new Promise((done) => {
      const finish = (reply: CliReply): void => {
        clearTimeout(timer)
        ipcMain.removeListener(IPC.cliDone, onDone)
        done(reply)
      }
      const onDone = (_event: unknown, replyId: number, reply: CliReply): void => {
        if (replyId === id) finish(reply)
      }
      const timer = setTimeout(() => finish({ ok: false, exit: 1, out: 'dawsha: Dawsha did not answer in time.' }), limitMs)
      ipcMain.on(IPC.cliDone, onDone)
      window.webContents.send(IPC.cliRun, id, command)
    })
  }

  async execute(request: CliRequest): Promise<CliReply> {
    if (request.args[0] === 'http') return this.http ? this.http(request) : { ok: false, exit: 1, out: JSON.stringify({ ok: false, error: { code: 'unavailable', message: 'HTTP is not available yet.' } }) }
    if (request.args[0] === 'missions') return this.missions ? this.missions(request) : { ok: false, exit: 1, out: JSON.stringify({ ok: false, error: { code: 'unavailable', message: 'Missions are not available yet.' } }) }
    if (request.args[0] === 'agent') {
      if (!(await this.whenReady())) return { ok: false, exit: 1, out: 'dawsha: Dawsha is still starting. Try again.' }
      return this.agentControl ? this.agentControl(request) : { ok: false, exit: 1, out: 'dawsha: agent control is not available.' }
    }
    const parsed = parseCli(request.args, request.cwd, (path) => resolve(request.cwd, path))
    if (!parsed.ok) return { ok: false, exit: 2, out: `dawsha: ${parsed.error}` }
    const { command } = parsed
    if (command.kind === 'help') return { ok: true, exit: 0, out: HELP_TEXT }
    if (command.kind === 'version') return { ok: true, exit: 0, out: `Dawsha ${app.getVersion()}` }
    if (!(await this.whenReady())) return { ok: false, exit: 1, out: 'dawsha: Dawsha is still starting. Try again.' }
    this.reveal()
    if (command.kind === 'open') return { ok: true, exit: 0, out: 'Opened Dawsha' }
    return this.forward(command)
  }

  async executeFromArgv(argv: string[], cwd: string): Promise<void> {
    const words = cliWords(argv.slice(1))
    if (!words) return
    const reply = await this.execute({ args: words, cwd })
    const window = this.getWindow()
    if (window && !window.isDestroyed() && reply.out) window.webContents.send(IPC.cliNotice, reply.out, reply.ok)
  }
}
