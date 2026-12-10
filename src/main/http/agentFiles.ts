import { realpath } from 'node:fs/promises'
import { isAbsolute, relative, resolve } from 'node:path'
import type { HttpRequest } from '../../shared/http/types'

/** Resolves symlinks first, so a link that leaves the project folder is rejected like a plain escape. */
export async function confineToProject(projectDir: string | null, path: string): Promise<string> {
  if (!projectDir) throw new Error('Agents can only read files inside a project folder')
  const root = await realpath(projectDir)
  const target = await realpath(resolve(projectDir, path)).catch(() => { throw new Error('That file does not exist inside the project folder') })
  const inside = relative(root, target)
  if (!inside || inside.startsWith('..') || isAbsolute(inside)) throw new Error('Agents can only read files inside the project folder')
  return target
}

export async function confineRequestFiles(request: HttpRequest, projectDir: string | null): Promise<HttpRequest> {
  const body = request.body
  if (body.type === 'binary') return { ...request, body: { ...body, file: await confineToProject(projectDir, body.file) } }
  if (body.type !== 'form') return request
  const fields = await Promise.all(body.fields.map(async field => field.enabled && field.type === 'file' ? { ...field, value: await confineToProject(projectDir, field.value) } : field))
  return { ...request, body: { ...body, fields } }
}
