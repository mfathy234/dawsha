/**
 * A short key per section of the In this chat tab. A live session writes to its log every few seconds, but most
 * writes change one section or none; the tab redraws only the sections whose key moved.
 */
import type { ChatInventory } from './chatInventory'

/** Dev ports is not read from the chat log, so it has no key here. */
export type InventorySectionKeys = Record<'todo' | 'connectors' | 'files' | 'commands' | 'skills' | 'artifacts' | 'pulls' | 'helpers', string>

export function inventorySectionKeys(inventory: ChatInventory): InventorySectionKeys {
  const { plan, connectors, files, skills, failedServers, artifacts, pulls, helpers: helperList, commands } = inventory
  let reads = 0
  let edits = 0
  let lines = 0
  let created = 0
  let helpers = 0
  let shell = 0
  let git = 0
  for (const file of files) {
    reads += file.reads
    edits += file.edits
    lines += file.added + file.removed
    created += file.created ? 1 : 0
    helpers += file.byHelper ? 1 : 0
    shell += file.viaShell ? 1 : 0
    git += file.seenByGit ? 1 : 0
  }
  return {
    todo: `${plan.title}\u0000${plan.steps.map((step) => `${step.status}:${step.active ?? ''}:${step.text}`).join('\u0000')}`,
    connectors: `${connectors.map((entry) => `${entry.key}:${entry.count}:${entry.failed}`).join('|')}#${failedServers.map((server) => `${server.key}:${server.error}`).join('|')}`,
    files: `${files.length}:${reads}:${edits}:${lines}:${created}:${helpers}:${shell}:${git}`,
    commands: `${commands.count}:${commands.failed}:${commands.recent[0]?.id ?? ''}`,
    skills: skills.map((skill) => `${skill.name}:${skill.uses}:${skill.via}:${skill.path ?? ''}`).join('|'),
    artifacts: artifacts.map((artifact) => `${artifact.key}:${artifact.title}:${artifact.publishes}:${artifact.failed}:${artifact.deleted}`).join('|'),
    pulls: pulls.map((pull) => `${pull.key}:${pull.state}:${pull.title}`).join('|'),
    helpers: helperList.map((helper) => `${helper.id}:${helper.status}:${helper.activity}:${helper.tokens}`).join('|')
  }
}
