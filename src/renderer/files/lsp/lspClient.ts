import type { LspApi } from '../../../shared/lspIpc'
import type { LspModelContext } from './lspWorkspace'

export interface CancelToken {
  isCancellationRequested?: boolean
  onCancellationRequested(listener: () => void): { dispose(): void }
}

let nextRequestId = 1

/** Sends language requests for a file; a cancelled token cancels the request in the host and the answer is dropped. */
export class LspClient {
  constructor(private readonly api: () => LspApi) {}

  async request<T = unknown>(context: LspModelContext, method: string, params: unknown, token?: CancelToken): Promise<T | null> {
    if (token?.isCancellationRequested) return null
    const api = this.api()
    const requestId = nextRequestId++
    const watch = token?.onCancellationRequested(() => api.cancel(requestId))
    try {
      const reply = await api.request({ folder: context.folder, path: context.path, method, params, requestId })
      if (!reply.ok || token?.isCancellationRequested) return null
      return reply.result as T
    } catch {
      return null
    } finally {
      watch?.dispose()
    }
  }
}
