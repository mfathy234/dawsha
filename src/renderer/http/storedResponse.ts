import type { HttpResponse, StoredResponse } from '../../shared/http/types'
import { h } from '../dom'
import { formatBytes } from './format'
import { http } from './httpClient'
import { httpUi } from './httpState'
import { jsonView } from './responseBody'

const cache = new Map<string, StoredResponse | null>()
const loading = new Set<string>()

export const cachedResponse = (historyId: string): StoredResponse | null | undefined => cache.get(historyId)

/** Reads a call's stored response from the project it was saved under (a session's calls live under the session's folder, not the HTTP view's project). */
export function loadStoredResponse(historyId: string, done: () => void, projectDir: string | null = httpUi.state.projectDir): void {
  if (cache.has(historyId) || loading.has(historyId)) return
  loading.add(historyId)
  void http().historyResponse(projectDir, historyId).catch(() => null).then((stored) => {
    loading.delete(historyId)
    cache.set(historyId, stored)
    done()
  })
}

export function storedResponseView(stored: StoredResponse | null | undefined, status: number | null = 0): HTMLElement {
  const note = (text: string): HTMLElement => h('div', { class: 'hx-muted', style: 'font-size:12px' }, text)
  if (stored === undefined) return note('Loading the response…')
  if (stored === null) return note(status === null ? 'The call failed before a response arrived.' : 'The response body is not kept for this call.')
  if (stored.bodyText === null) return note(`The body is ${formatBytes(stored.bodyBytes)}, larger than the body cap, so it is not kept here.`)
  if (stored.bodyText === '') return note('The response had no body.')
  return h('div', { style: 'max-height:210px;overflow:auto;user-select:text' }, jsonView(stored.bodyText, ''), stored.truncated ? note(`Showing the first part of ${formatBytes(stored.bodyBytes)}.`) : null)
}

const NO_TIMING = { socketMs: 0, dnsMs: 0, tcpMs: 0, tlsMs: 0, ttfbMs: 0, downloadMs: 0, totalMs: 0 }

export const asResponse = (stored: StoredResponse): HttpResponse => ({
  status: stored.status, statusText: stored.statusText, httpVersion: stored.httpVersion ?? '', headers: stored.headers, bodyText: stored.bodyText, bodyFile: null, bodyBytes: stored.bodyBytes, contentType: stored.contentType,
  timing: stored.timing ?? NO_TIMING, cookies: [], tests: stored.tests ?? [], logs: stored.logs ?? [], sent: stored.sent ?? { method: '', url: '', headers: [], bodyPreview: '' }
})
