import { LSP_MAX_COMPLETION_ITEMS, LSP_MAX_MESSAGE_BYTES } from '../../shared/lsp'

export interface CappedResult { result: unknown; truncated: boolean }

const size = (value: unknown): number => {
  try { return Buffer.byteLength(JSON.stringify(value) ?? '', 'utf8') } catch { return Infinity }
}

function capCompletion(result: unknown): CappedResult {
  if (Array.isArray(result)) {
    return result.length > LSP_MAX_COMPLETION_ITEMS ? { result: { isIncomplete: true, items: result.slice(0, LSP_MAX_COMPLETION_ITEMS) }, truncated: true } : { result, truncated: false }
  }
  const list = result as { items?: unknown[]; isIncomplete?: boolean } | null
  if (list && Array.isArray(list.items) && list.items.length > LSP_MAX_COMPLETION_ITEMS) {
    return { result: { ...list, isIncomplete: true, items: list.items.slice(0, LSP_MAX_COMPLETION_ITEMS) }, truncated: true }
  }
  return { result, truncated: false }
}

/** Keeps a reply under the IPC message limit: completion lists first, then any array by halving it. */
export function capReply(method: string, result: unknown, maxBytes = LSP_MAX_MESSAGE_BYTES): CappedResult {
  let capped = method === 'textDocument/completion' ? capCompletion(result) : { result, truncated: false }
  if (size(capped.result) <= maxBytes) return capped
  const list = Array.isArray(capped.result) ? capped.result : null
  const completion = !list && capped.result && typeof capped.result === 'object' && Array.isArray((capped.result as { items?: unknown[] }).items) ? capped.result as { items: unknown[] } : null
  const items = list ?? completion?.items
  if (!items) return { result: null, truncated: true }
  let count = items.length
  while (count > 0 && size(list ? items.slice(0, count) : { ...completion, items: items.slice(0, count) }) > maxBytes) count = Math.floor(count / 2)
  capped = { result: list ? items.slice(0, count) : { ...completion, isIncomplete: true, items: items.slice(0, count) }, truncated: true }
  return capped
}
