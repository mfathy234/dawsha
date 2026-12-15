import { lspLanguageFor } from '../../../shared/lsp'
import type { LspApi } from '../../../shared/lspIpc'
import { SYNC_MAX_BYTES, toContentChanges, type MonacoContentChange } from './lspMap'
import { resolveLspFile } from './lspWorkspace'
import type { LspStore } from './lspStore'

export interface SyncModel {
  uri: { fsPath: string }
  getValue(): string
  getValueLength(): number
  getVersionId(): number
  onDidChangeContent(listener: (event: { changes: readonly MonacoContentChange[]; versionId: number }) => void): { dispose(): void }
  onWillDispose(listener: () => void): { dispose(): void }
}

interface Tracked { folder: string; path: string; subscriptions: Array<{ dispose(): void }> }

/** Mirrors Monaco models into the language host: full text once on open, incremental edits after, close on dispose. */
export class DocumentSync {
  private readonly tracked = new Map<SyncModel, Tracked>()

  constructor(private readonly api: () => LspApi, private readonly store: LspStore) {}

  /** Starts syncing a model when it lies in a registered folder, has a server and is under the size cap. Safe to call again. */
  track(model: SyncModel): boolean {
    if (this.tracked.has(model)) return true
    const context = resolveLspFile(model.uri.fsPath)
    const language = context ? lspLanguageFor(context.path) : null
    if (!context || !language || model.getValueLength() > SYNC_MAX_BYTES) return false
    const api = this.api()
    this.store.noteOpen(context.folder, language, context.path)
    void api.open({ folder: context.folder, path: context.path, version: model.getVersionId(), text: model.getValue() })
    const subscriptions = [
      model.onDidChangeContent((event) => {
        if (model.getValueLength() > SYNC_MAX_BYTES) { this.untrack(model); return }
        api.change({ folder: context.folder, path: context.path, version: event.versionId, changes: toContentChanges(event.changes) })
      }),
      model.onWillDispose(() => this.untrack(model))
    ]
    this.tracked.set(model, { ...context, subscriptions })
    return true
  }

  untrack(model: SyncModel): void {
    const entry = this.tracked.get(model)
    if (!entry) return
    this.tracked.delete(model)
    for (const subscription of entry.subscriptions) subscription.dispose()
    this.api().close({ folder: entry.folder, path: entry.path })
  }

  get size(): number {
    return this.tracked.size
  }
}
