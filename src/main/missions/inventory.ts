import { realpath } from 'node:fs/promises'
import { git, repoRoot } from '../gitCommit'
import { allowedPath } from '../../shared/missions'
import type { Inventory } from '../../shared/missionPlanning'

export async function readInventory(projects: readonly {id:string;folder:string}[], id: string): Promise<Inventory> {
  const project = projects.find(p => p.id === id)
  if (!project) throw new Error('Choose a registered project.')
  const root = await realpath(project.folder)
  const top = await repoRoot(root)
  if (!top || await realpath(top) !== root) throw new Error('Choose the repository root.')
  const commit = await git(root,['rev-parse','--verify','HEAD^{commit}'])
  const head = commit.stdout.trim()
  if (!commit.ok || !/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(head)) throw new Error('Commit a base revision first.')
  const tree = await git(root,['ls-tree','-rz',head])
  if (!tree.ok) throw new Error('Could not inspect the committed files.')
  const files = tree.stdout.split('\0').filter(row => /^100(?:644|755) blob /.test(row))
    .map(row => row.slice(row.indexOf('\t')+1)).filter(allowedPath)
  if (files.length > 30000) throw new Error('Repository exceeds the planning limit.')
  return {root,head,files}
}
