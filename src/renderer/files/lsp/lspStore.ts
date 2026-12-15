import type { LspDiagnostic, LspDiagnosticsEvent, LspLanguage, LspStateEvent } from '../../../shared/lsp'
import type { LspApi } from '../../../shared/lspIpc'

export interface FileDiagnostics { folder: string; path: string; diagnostics: readonly LspDiagnostic[] }
export interface DiagnosticCounts { errors: number; warnings: number; infos: number }
export type StoreEvent = { kind: 'diagnostics'; folder: string; path: string } | { kind: 'state'; folder: string; language: LspLanguage }

const keyOf = (folder: string, path: string): string => `${folder}\u0000${path}`

/** Diagnostics and server states pushed by the language host; listeners are local, nothing goes through the app store. */
export class LspStore {
  private readonly files = new Map<string, FileDiagnostics>()
  private readonly states = new Map<string, LspStateEvent>()
  private readonly lastPath = new Map<string, string>()
  private readonly listeners = new Set<(event: StoreEvent) => void>()
  private detach: (() => void) | null = null

  attach(api: LspApi): void {
    this.detach?.()
    const offDiagnostics = api.onDiagnostics((event) => this.setDiagnostics(event))
    const offState = api.onState((event) => this.setState(event))
    this.detach = () => { offDiagnostics(); offState() }
  }

  dispose(): void {
    this.detach?.()
    this.detach = null
  }

  subscribe(listener: (event: StoreEvent) => void): () => void {
    this.listeners.add(listener)
    return () => { this.listeners.delete(listener) }
  }

  setDiagnostics(event: LspDiagnosticsEvent): void {
    const key = keyOf(event.folder, event.path)
    if (event.diagnostics.length === 0) {
      if (!this.files.delete(key)) return
    } else this.files.set(key, { folder: event.folder, path: event.path, diagnostics: event.diagnostics })
    this.emit({ kind: 'diagnostics', folder: event.folder, path: event.path })
  }

  setState(event: LspStateEvent): void {
    this.states.set(`${event.folder}\u0000${event.language}`, event)
    this.emit({ kind: 'state', folder: event.folder, language: event.language })
  }

  /** Remembers a file of a language so a Restart has a file to name. */
  noteOpen(folder: string, language: LspLanguage, path: string): void {
    this.lastPath.set(`${folder}\u0000${language}`, path)
  }

  pathFor(folder: string, language: LspLanguage): string | undefined {
    return this.lastPath.get(`${folder}\u0000${language}`)
  }

  diagnosticsFor(folder: string, path: string): readonly LspDiagnostic[] {
    return this.files.get(keyOf(folder, path))?.diagnostics ?? []
  }

  /** Files of a checkout with diagnostics, by path. */
  filesIn(folder: string): FileDiagnostics[] {
    return [...this.files.values()].filter((file) => file.folder === folder).sort((a, b) => a.path.localeCompare(b.path))
  }

  counts(folder: string): DiagnosticCounts {
    const counts: DiagnosticCounts = { errors: 0, warnings: 0, infos: 0 }
    for (const file of this.files.values()) {
      if (file.folder !== folder) continue
      for (const diagnostic of file.diagnostics) {
        if ((diagnostic.severity ?? 1) === 1) counts.errors += 1
        else if (diagnostic.severity === 2) counts.warnings += 1
        else counts.infos += 1
      }
    }
    return counts
  }

  stateOf(folder: string, language: LspLanguage): LspStateEvent | undefined {
    return this.states.get(`${folder}\u0000${language}`)
  }

  statesIn(folder: string): LspStateEvent[] {
    return [...this.states.values()].filter((state) => state.folder === folder)
  }

  private emit(event: StoreEvent): void {
    for (const listener of [...this.listeners]) listener(event)
  }
}

export const lspStore = new LspStore()
