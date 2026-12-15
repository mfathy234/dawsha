import type { LanguageServerState } from '../../shared/codeNav'
import { lspLanguageFor, type LspLanguage, type LspServerState } from '../../shared/lsp'
import type { LspService } from '../lsp/service'
import type { ServerLocation } from './locations'
import type { NavigationClient, QueryPosition } from './navigationClient'
import { lspCalls, lspHover, lspLocations, lspRename } from './lspExtras'
import type { ExtrasPosition, ServerCall, ServerFileEdits, ServerHover } from './protocolExtras'

const WARM_LIMIT_MS = 90_000
const METHOD = { definition: 'textDocument/definition', implementation: 'textDocument/implementation', references: 'textDocument/references' } as const
const stateOf = (state: LspServerState | undefined): LanguageServerState => {
  switch (state) {
    case 'starting': return 'starting'
    case undefined: case 'ready': case 'loading': case 'idle': return 'ready'
    case 'missing': return 'missing'
    default: return 'stopped'
  }
}
const at = (position: ExtrasPosition): { line: number; character: number } => ({ line: position.line - 1, character: position.column - 1 })

/** The code navigation engine for one folder and language, answering through the language host that also serves the editor. */
export class LspNavClient implements NavigationClient {
  private detached = false

  constructor(
    private readonly service: LspService,
    private readonly folder: string,
    private readonly language: LspLanguage,
    private readonly relative: (file: string) => Promise<string | null>
  ) {}

  get state(): LanguageServerState { return this.detached ? 'stopped' : stateOf(this.service.stateOf(this.folder, this.language)?.state) }

  /** False while the server is still loading its project. */
  get warmed(): boolean {
    if (this.detached) return true
    const state = this.service.stateOf(this.folder, this.language)?.state
    return state !== undefined && state !== 'loading' && state !== 'starting'
  }

  async warmUp(file?: string, text?: string): Promise<void> {
    if (this.warmed) return
    const rel = file ? await this.relative(file) : null
    if (rel && text !== undefined) await this.service.ask(this.folder, rel, 'textDocument/documentSymbol', {}, text).catch(() => null)
    else if (rel && !this.service.stateOf(this.folder, this.language)) await this.service.ensure(this.folder, rel).catch(() => null)
    if (this.warmed) return
    await new Promise<void>((resolve) => {
      const done = (): void => { clearTimeout(timer); off(); resolve() }
      const timer = setTimeout(done, WARM_LIMIT_MS)
      const off = this.service.onState((event) => { if (event.folder === this.folder && event.language === this.language && event.state !== 'loading') done() })
    })
  }

  private async ask(file: string, text: string, method: string, params: unknown): Promise<unknown> {
    const rel = await this.relative(file)
    if (!rel || lspLanguageFor(rel) !== this.language) throw new Error('This file is outside the project.')
    const reply = await this.service.ask(this.folder, rel, method, params, text)
    if (!reply.ok) throw new Error(reply.error)
    return reply.result
  }

  async query(file: string, text: string, position: QueryPosition): Promise<ServerLocation[]> {
    const params = { position: at(position), ...(position.kind === 'references' ? { context: { includeDeclaration: true } } : {}) }
    return lspLocations(await this.ask(file, text, METHOD[position.kind], params))
  }

  async hover(file: string, text: string, position: ExtrasPosition): Promise<ServerHover> {
    return lspHover(await this.ask(file, text, 'textDocument/hover', { position: at(position) }))
  }

  async rename(file: string, text: string, position: ExtrasPosition, newName: string): Promise<ServerFileEdits[]> {
    return lspRename(await this.ask(file, text, 'textDocument/rename', { position: at(position), newName }))
  }

  calls(file: string, text: string, position: ExtrasPosition, direction: 'incoming' | 'outgoing'): Promise<ServerCall[]> {
    return lspCalls((method, params) => this.ask(file, text, method, params), { position: at(position) }, direction)
  }

  async restart(path: string): Promise<void> { await this.service.restart(this.folder, path) }

  stop(): void { this.detached = true }
}
