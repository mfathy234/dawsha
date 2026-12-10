import type { Auth, HttpApproval } from '../../shared/http/types'
import { httpUi } from './httpState'
import { parentOf } from './treeModel'

const variableNames = (text: string): string[] => [...text.matchAll(/\{\{\s*([^{}\s]+)\s*\}\}/g)].map((match) => match[1])

export function usesKeychain(approval: HttpApproval): boolean {
  const workspace = httpUi.state.workspace
  if (!workspace || !approval.requestName) return false
  const collection = workspace.collections.find((entry) => Object.values(entry.requests).some((request) => request.name === approval.requestName))
  const request = collection && Object.values(collection.requests).find((entry) => entry.name === approval.requestName)
  if (!collection || !request) return false
  const chain: Auth[] = [request.auth]
  for (let parent = parentOf(collection, request.id); parent; parent = parentOf(collection, parent)) chain.push(collection.folders[parent].auth)
  chain.push(collection.auth)
  const auth = chain.find((entry) => entry.type !== 'inherit')
  if (!auth || auth.type === 'none') return false
  const environment = workspace.environments.find((entry) => entry.id === workspace.activeEnvironmentId)
  const secrets = new Set([...(environment?.variables ?? []), ...workspace.globals].filter((entry) => entry.type === 'secret').map((entry) => entry.key))
  return variableNames(JSON.stringify(auth)).some((name) => secrets.has(name)) || (auth.type === 'oauth2' && secrets.has(auth.tokenVariable))
}
