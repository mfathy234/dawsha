import type { RequestRisk } from '../../shared/http/policy'
import type { HttpRequest, SendRequest, Workspace } from '../../shared/http/types'
import { resolveRequest } from '../../shared/http/variables'
import { requestFiles } from './exchange'

const MIN_SECRET_LENGTH = 4

function hostOf(url: string): string | null {
  try { return new URL(url).hostname.replace(/^\[|\]$/g, '').toLowerCase() } catch { return null }
}

function savedHosts(workspace: Workspace, environmentId: string | null): Set<string> {
  const hosts = new Set<string>()
  for (const collection of workspace.collections) {
    for (const saved of Object.values(collection.requests)) {
      const host = hostOf(resolveRequest(saved, workspace, collection.id, environmentId).request.url)
      if (host) hosts.add(host)
    }
  }
  return hosts
}

/** What an agent's request could leak, judged on the final resolved request that would be sent. */
export function approvalRisk(workspace: Workspace, input: SendRequest, request: HttpRequest, usesSecret: boolean, secrets: string[]): RequestRisk {
  const saved = Boolean(input.collectionId && workspace.collections.find(c => c.id === input.collectionId)?.requests[request.id])
  const text = JSON.stringify(request)
  const secret = usesSecret || secrets.some(value => value.length >= MIN_SECRET_LENGTH && text.includes(value))
  const host = hostOf(request.url)
  const newHost = !saved && (!host || !savedHosts(workspace, input.environmentId).has(host))
  return { saved, secret, file: requestFiles(request).length > 0, newHost }
}
