/**
 * Pure steps for the Artifacts card of the In this chat tab. Claude Code's Artifact tool publishes a page to
 * claude.ai; its result names the page's link ("Published <file> at <url> (Version 1 ...)", "Updated the Artifact
 * at <url> ..."), and a failed update of a deleted page says `<artifact-deleted url="..."/>`. Sessions with the
 * claude-artifacts connector publish through its tools instead (publish_version, publish_files, edit_version,
 * create_from_type, delete_artifact): those name a page by its slug, and the first text block of the result is JSON
 * with the page's url, slug and, for a new page, its title.
 */
import type { ArtifactEntry } from './chatInventory'
import { isRecord, type Json } from './transcript'

const SAFE_URL = /^https:\/\/claude\.ai\/(?:code\/)?artifact\/[\w-]+$/
const URL_IN_TEXT = /https:\/\/claude\.ai\/(?:code\/)?artifact\/[\w-]+/
const DELETED_URL = /<artifact-deleted\s+url="([^"]+)"/
const str = (value: unknown): string => (typeof value === 'string' ? value.trim() : '')

/** Only a claude.ai artifact link is ever opened from the tab. */
export const isArtifactUrl = (url: string): boolean => SAFE_URL.test(url)

/** `slug` names the page a connector call updates or deletes; empty for the Artifact tool and for a new page. */
export type ArtifactCall =
  | { kind: 'publish'; url: string; slug: string; file: string; title: string; at: number }
  | { kind: 'delete'; url: string; slug: string; at: number }

/** What a call to the Artifact tool does to the list, or null for reading, listing, opening and uploading assets. */
export function artifactCall(input: Json, at: number): ArtifactCall | null {
  const action = str(input.action) || 'publish'
  const url = isArtifactUrl(str(input.url)) ? str(input.url) : ''
  if (action === 'delete') return url === '' ? null : { kind: 'delete', url, slug: '', at }
  if (action !== 'publish' || input.asset === true) return null
  return { kind: 'publish', url, slug: '', file: str(input.file_path), title: str(input.title), at }
}

/** The artifact connector's server, however the session's MCP config spells it. */
export const isArtifactServer = (server: string): boolean => /^(?:claude[_-]?)?artifacts$/i.test(server)

const MCP_PUBLISH: ReadonlySet<string> = new Set(['publish_version', 'publish_files', 'edit_version', 'create_from_type'])

/** What a call to the artifact connector does to the list, or null for reading, listing, guides and assets. */
export function mcpArtifactCall(tool: string, input: Json, at: number): ArtifactCall | null {
  // create_from_type's slug names the type, not the page it makes.
  const slug = tool === 'create_from_type' ? '' : str(input.slug)
  if (tool === 'delete_artifact') return slug === '' ? null : { kind: 'delete', url: '', slug, at }
  if (!MCP_PUBLISH.has(tool)) return null
  const files = Array.isArray(input.files) ? input.files.filter(isRecord) : []
  const page = files.find((file) => str(file.as) === 'index.html') ?? files[0]
  return { kind: 'publish', url: '', slug, file: str(page?.path), title: str(input.title), at }
}

export interface PublishedPage {
  url: string
  slug: string
  title: string
}

/** The page a connector result names, from the first of its text blocks that is JSON with a url or slug. */
export function mcpPublished(value: unknown, text: string): PublishedPage {
  const blocks = Array.isArray(value) ? value.filter(isRecord).map((block) => str(block.text)) : [text]
  for (const block of blocks) {
    if (!block.startsWith('{')) continue
    let parsed: unknown
    try {
      parsed = JSON.parse(block)
    } catch {
      continue
    }
    if (!isRecord(parsed) || (str(parsed.url) === '' && str(parsed.slug) === '')) continue
    return { url: isArtifactUrl(str(parsed.url)) ? str(parsed.url) : '', slug: str(parsed.slug), title: str(parsed.title) }
  }
  return { url: '', slug: '', title: '' }
}

/** The link a successful publish result names: the structured result first, then the first link in its text. */
export function publishedUrl(structured: unknown, text: string, called: string): string {
  const fromResult = isRecord(structured) ? str(structured.url) : ''
  if (isArtifactUrl(fromResult)) return fromResult
  return URL_IN_TEXT.exec(text)?.[0] ?? called
}

export const publishedTitle = (structured: unknown): string => (isRecord(structured) ? str(structured.title) : '')

/** The link a failed result says is gone, or ''. */
export const deletedUrl = (text: string): string => {
  const url = DELETED_URL.exec(text)?.[1] ?? ''
  return isArtifactUrl(url) ? url : ''
}

const blank = (key: string, url: string): ArtifactEntry => ({ key, url, title: '', file: '', publishes: 0, lastAt: 0, failed: false, deleted: false })

/** The entry after a successful publish or update. */
export function publishArtifact(entry: ArtifactEntry | undefined, key: string, url: string, call: Extract<ArtifactCall, { kind: 'publish' }>, title: string): ArtifactEntry {
  const old = entry ?? blank(key, url)
  return {
    ...old,
    url,
    title: title || call.title || old.title,
    file: call.file || old.file,
    publishes: old.publishes + 1,
    lastAt: Math.max(old.lastAt, call.at),
    failed: false,
    deleted: false
  }
}

/** The entry after a publish that failed. */
export function failArtifact(entry: ArtifactEntry | undefined, key: string, url: string, call: Extract<ArtifactCall, { kind: 'publish' }>): ArtifactEntry {
  const old = entry ?? blank(key, url)
  return { ...old, file: call.file || old.file, title: old.title || call.title, lastAt: Math.max(old.lastAt, call.at), failed: true }
}

export const deleteArtifact = (entry: ArtifactEntry): ArtifactEntry => ({ ...entry, deleted: true, failed: false })
