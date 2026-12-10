import type { HistoryEntry, HttpMethod, HttpRequest } from '../../shared/http/types'
import { HTTP_METHODS } from '../../shared/http/types'
import { httpUi } from './httpState'
import { blankRequest, splitQuery } from './requestModel'

export function requestFromHistory(entry: HistoryEntry): HttpRequest {
  const saved = entry.collectionId && entry.requestId ? httpUi.state.workspace?.collections.find((collection) => collection.id === entry.collectionId)?.requests[entry.requestId] : undefined
  if (saved) return { ...saved, id: blankRequest().id }
  const split = splitQuery(entry.url)
  const method = (HTTP_METHODS.includes(entry.method as HttpMethod) ? entry.method : 'GET') as HttpMethod
  return { ...blankRequest(split.url), method, url: split.url, params: split.params }
}
