import type * as Monaco from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import type { GridApi } from '../../../shared/api'
import { lspLanguageFor } from '../../../shared/lsp'
import { DocumentSync } from './documentSync'
import { LspClient } from './lspClient'
import { lspApi } from './lspApi'
import {
  completionItems, diagnosticToMarker, documentHighlightKind, formattingOptions, fromLspRange, mapCompletionItem, mapLocations, mapSignatureHelp, mapSymbols,
  markerToDiagnostic, markupText, toLspPosition, toLspRange, workspaceEditFiles, type FileEdits, type LspCompletionItem, type LspWorkspaceEdit, type MappedLocation
} from './lspMap'
import { lspStore } from './lspStore'
import { onLspFolders, resolveLspFile, type LspModelContext } from './lspWorkspace'

export const LSP_MONACO_LANGUAGES = ['typescript', 'javascript', 'csharp', 'python'] as const
export const EXECUTE_COMMAND_ID = 'dawsha.lsp.executeCommand'
export const APPLY_EDIT_COMMAND_ID = 'dawsha.lsp.applyEdit'

export interface LanguageProviderOptions {
  /** Applies edits to files that have no open model, such as the other files of a rename. Without it those edits are skipped. */
  applyExternalEdits?(files: FileEdits[], folder: string): boolean | void | Promise<boolean | void>
}

const installed = new WeakSet<object>()
const MODEL_KEY = (context: LspModelContext): string => `${context.folder}\u0000${context.path}`

type M = typeof Monaco
type Model = Monaco.editor.ITextModel
type Token = Monaco.CancellationToken

const contextOf = (model: Model): LspModelContext | null => {
  const context = resolveLspFile(model.uri.fsPath)
  return context && lspLanguageFor(context.path) ? context : null
}

/** Registers every language feature once per Monaco instance and starts mirroring models into the language host. */
export function installLanguageProviders(monaco: M, options: LanguageProviderOptions = {}): void {
  if (installed.has(monaco)) return
  installed.add(monaco)
  const client = new LspClient(lspApi)
  const sync = new DocumentSync(lspApi, lspStore)
  const models = new Map<string, Model>()
  const languages = [...LSP_MONACO_LANGUAGES]
  const uriOf = (value: string): Monaco.Uri => monaco.Uri.parse(value)

  const ask = async <T>(model: Model, method: string, params: unknown, token?: Token): Promise<T | null> => {
    const context = contextOf(model)
    return context ? client.request<T>(context, method, params, token) : null
  }
  const at = (position: Monaco.Position): { position: ReturnType<typeof toLspPosition> } => ({ position: toLspPosition(position) })
  const targets = (list: MappedLocation[]): Monaco.languages.Location[] => list.map((item) => ({ uri: uriOf(item.uri), range: item.range }))
  const links = (list: MappedLocation[]): Monaco.languages.LocationLink[] => list.map((item) => ({
    uri: uriOf(item.uri), range: item.range, ...(item.originSelectionRange ? { originSelectionRange: item.originSelectionRange } : {}),
    ...(item.targetSelectionRange ? { targetSelectionRange: item.targetSelectionRange } : {})
  }))

  const markModel = (model: Model): void => {
    const context = contextOf(model)
    if (!context) return
    monaco.editor.setModelMarkers(model, 'lsp', lspStore.diagnosticsFor(context.folder, context.path).map(diagnosticToMarker) as Monaco.editor.IMarkerData[])
  }
  const attach = (model: Model): void => {
    const context = contextOf(model)
    if (!context || !sync.track(model)) return
    models.set(MODEL_KEY(context), model)
    model.onWillDispose(() => { models.delete(MODEL_KEY(context)) })
    markModel(model)
  }
  const rescan = (): void => { for (const model of monaco.editor.getModels()) attach(model) }

  monaco.editor.onDidCreateModel(attach)
  onLspFolders(rescan)
  lspStore.subscribe((event) => {
    if (event.kind !== 'diagnostics') return
    const model = models.get(MODEL_KEY(event))
    if (model && !model.isDisposed()) markModel(model)
  })
  rescan()

  monaco.languages.registerCompletionItemProvider(languages, {
    triggerCharacters: ['.', '"', "'", '/', '<', '@'],
    async provideCompletionItems(model, position, context, token) {
      const word = model.getWordUntilPosition(position)
      const fallback = { startLineNumber: position.lineNumber, startColumn: word.startColumn, endLineNumber: position.lineNumber, endColumn: word.endColumn }
      const raw = await ask<unknown>(model, 'textDocument/completion', {
        ...at(position), context: { triggerKind: context.triggerKind + 1, ...(context.triggerCharacter ? { triggerCharacter: context.triggerCharacter } : {}) }
      }, token)
      if (!raw) return { suggestions: [] }
      const owner = contextOf(model)
      const suggestions = completionItems(raw).map((item) => {
        const mapped = mapCompletionItem(item, fallback) as unknown as Monaco.languages.CompletionItem & { _lsp?: LspCompletionItem; _context?: LspModelContext | null }
        mapped._lsp = item
        mapped._context = owner
        return mapped
      })
      return { suggestions, incomplete: !Array.isArray(raw) && (raw as { isIncomplete?: boolean }).isIncomplete === true }
    },
    async resolveCompletionItem(item, token) {
      const carried = item as Monaco.languages.CompletionItem & { _lsp?: LspCompletionItem; _context?: LspModelContext | null }
      if (!carried._lsp || !carried._context) return item
      const resolved = await client.request<LspCompletionItem>(carried._context, 'completionItem/resolve', carried._lsp, token)
      if (!resolved) return item
      const mapped = mapCompletionItem(resolved, { startLineNumber: 1, startColumn: 1, endLineNumber: 1, endColumn: 1 })
      return {
        ...item,
        ...(mapped.detail ? { detail: mapped.detail } : {}),
        ...(mapped.documentation ? { documentation: mapped.documentation } : {}),
        ...(mapped.additionalTextEdits ? { additionalTextEdits: mapped.additionalTextEdits } : {})
      }
    }
  })

  monaco.languages.registerHoverProvider(languages, {
    async provideHover(model, position, token) {
      const hover = await ask<{ contents?: unknown; range?: Parameters<typeof fromLspRange>[0] }>(model, 'textDocument/hover', at(position), token)
      const text = markupText(hover?.contents as never)
      if (!hover || !text) return null
      return { contents: [{ value: text }], ...(hover.range ? { range: fromLspRange(hover.range) } : {}) }
    }
  })

  monaco.languages.registerSignatureHelpProvider(languages, {
    signatureHelpTriggerCharacters: ['(', ','],
    signatureHelpRetriggerCharacters: [')'],
    async provideSignatureHelp(model, position, token) {
      const help = mapSignatureHelp(await ask(model, 'textDocument/signatureHelp', at(position), token))
      return help ? { value: help as unknown as Monaco.languages.SignatureHelp, dispose() {} } : null
    }
  })

  monaco.languages.registerDefinitionProvider(languages, {
    async provideDefinition(model, position, token) { return links(mapLocations(await ask(model, 'textDocument/definition', at(position), token))) }
  })
  monaco.languages.registerTypeDefinitionProvider(languages, {
    async provideTypeDefinition(model, position, token) { return links(mapLocations(await ask(model, 'textDocument/typeDefinition', at(position), token))) }
  })
  monaco.languages.registerImplementationProvider(languages, {
    async provideImplementation(model, position, token) { return links(mapLocations(await ask(model, 'textDocument/implementation', at(position), token))) }
  })
  monaco.languages.registerReferenceProvider(languages, {
    async provideReferences(model, position, context, token) {
      return targets(mapLocations(await ask(model, 'textDocument/references', { ...at(position), context: { includeDeclaration: context.includeDeclaration } }, token)))
    }
  })

  monaco.languages.registerDocumentHighlightProvider(languages, {
    async provideDocumentHighlights(model, position, token) {
      const raw = await ask<Array<{ range: Parameters<typeof fromLspRange>[0]; kind?: number }>>(model, 'textDocument/documentHighlight', at(position), token)
      return (raw ?? []).map((item) => ({ range: fromLspRange(item.range), kind: documentHighlightKind(item.kind) as Monaco.languages.DocumentHighlightKind }))
    }
  })

  monaco.languages.registerDocumentSymbolProvider(languages, {
    displayName: 'Language server',
    async provideDocumentSymbols(model, token) {
      return mapSymbols(await ask(model, 'textDocument/documentSymbol', {}, token)) as unknown as Monaco.languages.DocumentSymbol[]
    }
  })

  const toWorkspaceEdit = (files: FileEdits[], resourceOf: (uri: string) => Monaco.Uri): Monaco.languages.WorkspaceEdit => ({
    edits: files.flatMap((file) => file.edits.map((edit) => ({ resource: resourceOf(file.uri), versionId: undefined, textEdit: { range: fromLspRange(edit.range), text: edit.newText } })))
  })
  const openModelFor = (value: string): Model | undefined => {
    const wanted = resolveLspFile(uriOf(value).fsPath)
    if (!wanted) return monaco.editor.getModel(uriOf(value)) ?? undefined
    return monaco.editor.getModels().find((model) => {
      const found = resolveLspFile(model.uri.fsPath)
      return found !== null && MODEL_KEY(found) === MODEL_KEY(wanted)
    })
  }
  const splitEdit = (edit: LspWorkspaceEdit | null | undefined): { here: FileEdits[]; elsewhere: FileEdits[] } => {
    const files = workspaceEditFiles(edit)
    return { here: files.filter((file) => openModelFor(file.uri)), elsewhere: files.filter((file) => !openModelFor(file.uri)) }
  }
  const forOpenModels = (files: FileEdits[]): Monaco.languages.WorkspaceEdit => toWorkspaceEdit(files, (value) => openModelFor(value)?.uri ?? uriOf(value))
  const applyable = async (edit: LspWorkspaceEdit | null | undefined, folder?: string): Promise<Monaco.languages.WorkspaceEdit> => {
    const { here, elsewhere } = splitEdit(edit)
    if (elsewhere.length && options.applyExternalEdits && folder) await options.applyExternalEdits(elsewhere, folder)
    return forOpenModels(here)
  }
  const actionEdit = (action: Monaco.languages.CodeAction, edit: LspWorkspaceEdit, owner: LspModelContext | null, command?: { command: string; arguments?: unknown[]; title: string }): void => {
    const { here, elsewhere } = splitEdit(edit)
    if (here.length) action.edit = forOpenModels(here)
    if (!owner || (!elsewhere.length && !command)) return
    action.command = { id: APPLY_EDIT_COMMAND_ID, title: command?.title ?? action.title, arguments: [owner.folder, owner.path, elsewhere, command ? { command: command.command, arguments: command.arguments ?? [] } : null] }
  }

  monaco.languages.registerRenameProvider(languages, {
    async resolveRenameLocation(model, position, token) {
      const raw = await ask<{ start?: unknown; range?: Parameters<typeof fromLspRange>[0]; placeholder?: string } | null>(model, 'textDocument/prepareRename', at(position), token)
      const word = model.getWordAtPosition(position)
      const fallback = word ? { range: { startLineNumber: position.lineNumber, startColumn: word.startColumn, endLineNumber: position.lineNumber, endColumn: word.endColumn }, text: word.word } : null
      const reject = { range: { startLineNumber: 1, startColumn: 1, endLineNumber: 1, endColumn: 1 }, text: '', rejectReason: 'This symbol cannot be renamed.' }
      if (!raw) return fallback ?? reject
      const range = raw.range ? fromLspRange(raw.range) : raw.start ? fromLspRange(raw as unknown as Parameters<typeof fromLspRange>[0]) : fallback?.range
      return range ? { range, text: raw.placeholder ?? model.getValueInRange(range) } : reject
    },
    async provideRenameEdits(model, position, newName, token) {
      const edit = await ask<LspWorkspaceEdit>(model, 'textDocument/rename', { ...at(position), newName }, token)
      if (!edit) return { edits: [], rejectReason: 'The language server could not rename this symbol.' }
      return applyable(edit, contextOf(model)?.folder)
    }
  })

  monaco.editor.registerCommand(EXECUTE_COMMAND_ID, async (_accessor, folder: string, path: string, command: string, args: unknown[]) => {
    await client.request({ folder, path }, 'workspace/executeCommand', { command, arguments: args ?? [] })
  })

  monaco.editor.registerCommand(APPLY_EDIT_COMMAND_ID, async (_accessor, folder: string, path: string, files: FileEdits[], command: { command: string; arguments: unknown[] } | null) => {
    if (files.length && options.applyExternalEdits) {
      const applied = await options.applyExternalEdits(files, folder)
      if (applied === false) return
    }
    if (command) await client.request({ folder, path }, 'workspace/executeCommand', { command: command.command, arguments: command.arguments })
  })

  monaco.languages.registerCodeActionProvider(languages, {
    async provideCodeActions(model, range, context, token) {
      const owner = contextOf(model)
      const raw = await ask<Array<Record<string, unknown>>>(model, 'textDocument/codeAction', {
        range: toLspRange(range),
        context: {
          diagnostics: context.markers.map((marker) => markerToDiagnostic(marker as never)),
          ...(context.only ? { only: [context.only] } : {}),
          triggerKind: context.trigger === 2 ? 2 : 1
        }
      }, token)
      const actions = await Promise.all((raw ?? []).map(async (entry): Promise<Monaco.languages.CodeAction> => {
        const isCommand = typeof entry.command === 'string'
        const command = (isCommand ? entry : entry.command) as { title: string; command: string; arguments?: unknown[] } | undefined
        const action: Monaco.languages.CodeAction & { _lsp?: unknown; _context?: LspModelContext | null } = {
          title: String(entry.title ?? command?.title ?? ''),
          ...(typeof entry.kind === 'string' ? { kind: entry.kind } : {}),
          ...(entry.isPreferred ? { isPreferred: true } : {}),
          ...(entry.disabled ? { disabled: String((entry.disabled as { reason?: string }).reason ?? 'Not available here') } : {})
        }
        if (entry.edit) actionEdit(action, entry.edit as LspWorkspaceEdit, owner, command)
        else if (command && owner) action.command = { id: EXECUTE_COMMAND_ID, title: command.title, arguments: [owner.folder, owner.path, command.command, command.arguments ?? []] }
        action._lsp = entry
        action._context = owner
        return action
      }))
      return { actions, dispose() {} }
    },
    async resolveCodeAction(action, token) {
      const carried = action as Monaco.languages.CodeAction & { _lsp?: Record<string, unknown>; _context?: LspModelContext | null }
      if (action.edit || carried._lsp?.edit || !carried._lsp?.data || !carried._context) return action
      const resolved = await client.request<Record<string, unknown>>(carried._context, 'codeAction/resolve', carried._lsp, token)
      if (!resolved?.edit) return action
      const next: Monaco.languages.CodeAction = { ...action }
      actionEdit(next, resolved.edit as LspWorkspaceEdit, carried._context, undefined)
      return next
    }
  })

  const rules = async (context: LspModelContext): Promise<ReturnType<typeof formattingOptions>> => {
    const gridApi = (window as unknown as { gridApi: GridApi }).gridApi
    return gridApi.editorConfig(context.folder, context.path).then((found) => found, () => null) as never
  }
  const edits = (raw: Array<{ range: Parameters<typeof fromLspRange>[0]; newText: string }> | null): Monaco.languages.TextEdit[] =>
    (raw ?? []).map((edit) => ({ range: fromLspRange(edit.range), text: edit.newText }))

  monaco.languages.registerDocumentFormattingEditProvider(languages, {
    displayName: 'Language server',
    async provideDocumentFormattingEdits(model, formatting, token) {
      const context = contextOf(model)
      if (!context) return null
      const options = formattingOptions(await rules(context) as never, formatting)
      return edits(await client.request(context, 'textDocument/formatting', { options }, token))
    }
  })
  monaco.languages.registerDocumentRangeFormattingEditProvider(languages, {
    displayName: 'Language server',
    async provideDocumentRangeFormattingEdits(model, range, formatting, token) {
      const context = contextOf(model)
      if (!context) return null
      const options = formattingOptions(await rules(context) as never, formatting)
      return edits(await client.request(context, 'textDocument/rangeFormatting', { range: toLspRange(range), options }, token))
    }
  })
}
