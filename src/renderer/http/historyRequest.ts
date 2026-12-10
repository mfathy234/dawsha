import type { HistoryEntry, HttpMethod, HttpRequest, StoredResponse } from '../../shared/http/types'
import { HTTP_METHODS } from '../../shared/http/types'
import { httpUi } from './httpState'
import { blankRequest, splitQuery } from './requestModel'

export function requestFromHistory(entry: HistoryEntry, stored?: StoredResponse | null): HttpRequest {
  const saved = entry.collectionId && entry.requestId ? httpUi.state.workspace?.collections.find((collection) => collection.id === entry.collectionId)?.requests[entry.requestId] : undefined
  if (saved) return { ...saved, id: blankRequest().id }
  const sent = stored?.sent
  const split = splitQuery(sent?.url ?? entry.url)
  const named = sent?.method ?? entry.method
  const method = (HTTP_METHODS.includes(named as HttpMethod) ? named : 'GET') as HttpMethod
  const body = sent && sent.bodyPreview !== '' ? ({ type: 'raw', language: 'text', text: sent.bodyPreview } as const) : ({ type: 'none' } as const)
  return { ...blankRequest(split.url), method, url: split.url, params: split.params, headers: sent?.headers.map((row) => ({ ...row, enabled: row.enabled !== false })) ?? [], body }
}
