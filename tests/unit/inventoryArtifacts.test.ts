import { describe, expect, it } from 'vitest'
import { inventorySectionKeys } from '../../src/shared/inventoryKeys'
import { isArtifactUrl } from '../../src/shared/inventoryArtifacts'
import { parseInventory } from '../../src/shared/inventoryParse'

// Shapes copied from real Claude Code logs of the Artifact tool, with paths, ids and titles replaced.
const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const T = (second: number): string => new Date(Date.UTC(2026, 10, 30, 9, 0, second)).toISOString()
const MS = (second: number): number => Date.parse(T(second))
const A = 'https://claude.ai/artifact/AAAAAAAAAAAAAAAAAAAAAA'
const B = 'https://claude.ai/code/artifact/11111111-2222-3333-4444-555555555555'

const call = (second: number, id: string, input: object) => ({
  type: 'assistant',
  timestamp: T(second),
  message: { content: [{ type: 'tool_use', id, name: 'Artifact', input }] }
})
const reply = (second: number, id: string, text: string, extra: object = {}, isError = false) => ({
  type: 'user',
  timestamp: T(second),
  message: { content: [{ type: 'tool_result', tool_use_id: id, content: text, ...(isError ? { is_error: true } : {}) }] },
  ...extra
})
const published = (url: string, file = 'C:\\scratch\\page.html') => `Published ${file} at ${url} (Version 1, version id 1795468174-5531) Icon: "wifi".\n\nLive subscription: arming`
const updated = (url: string) => `Updated the Artifact at ${url} (Version 2, version id 1794051398-5882) with C:\\scratch\\page.html (served at index.html).`

describe('artifacts in the inventory', () => {
  it('lists a published page with its title, link and file', () => {
    const log = lines(
      call(1, 'a1', { file_path: 'C:\\scratch\\page.html', icon: 'wifi', description: 'Directions' }),
      reply(2, 'a1', published(A), { toolUseResult: { url: A, path: 'C:\\scratch\\page.html', title: 'Router Directions', updated: false } })
    )
    expect(parseInventory('claude', log).artifacts).toEqual([
      { key: A, url: A, title: 'Router Directions', file: 'C:\\scratch\\page.html', publishes: 1, lastAt: MS(1), failed: false, deleted: false }
    ])
  })

  it('counts updates of the same link and keeps the title, newest page first', () => {
    const log = lines(
      call(1, 'a1', { file_path: 'C:\\scratch\\page.html' }),
      reply(2, 'a1', published(A), { toolUseResult: { url: A, title: 'Router Directions' } }),
      call(3, 'b1', { type_url: 'https://claude.ai/artifact/TYPE', title: 'Deck' }),
      reply(4, 'b1', `Created a new Artifact at ${B} (version 1794051291-6e71) from the Artifact type https://claude.ai/artifact/TYPE (release 1)`),
      call(5, 'a2', { action: 'publish', url: A, file_path: 'C:\\scratch\\page.html', label: 'v2' }),
      reply(6, 'a2', updated(A))
    )
    const artifacts = parseInventory('claude', log).artifacts
    expect(artifacts.map((a) => [a.url, a.title, a.publishes])).toEqual([[A, 'Router Directions', 2], [B, 'Deck', 1]])
    expect(artifacts[0].lastAt).toBe(MS(5))
  })

  it('ignores reading, listing, opening, quickstarts and asset uploads', () => {
    const log = lines(
      call(1, 'r', { action: 'read', url: A }),
      reply(2, 'r', '[Artifact x]'),
      call(3, 'l', { action: 'list', scope: 'all' }),
      reply(4, 'l', '60 artifacts'),
      call(5, 'q', { action: 'quickstart', intent: 'design' }),
      reply(6, 'q', 'Quickstart'),
      call(7, 'u', { action: 'publish', url: A, file_path: 'C:\\x.png', asset: true }),
      reply(8, 'u', 'Asset uploaded: "x.png"')
    )
    expect(parseInventory('claude', log).artifacts).toEqual([])
  })

  it('marks a failed publish, and a page that was deleted', () => {
    const log = lines(
      call(1, 'a1', { file_path: 'C:\\scratch\\page.html' }),
      reply(2, 'a1', published(A), { toolUseResult: { url: A, title: 'Directions' } }),
      call(3, 'a2', { url: A, file_path: 'C:\\scratch\\page.html' }),
      reply(4, 'a2', 'The file could not be read.', {}, true),
      call(5, 'b1', { file_path: 'C:\\scratch\\other.html' }),
      reply(6, 'b1', 'Could not publish.', {}, true)
    )
    const artifacts = parseInventory('claude', log).artifacts
    expect(artifacts.map((a) => [a.key, a.failed, a.publishes])).toEqual([['file:C:/scratch/other.html', true, 0], [A, true, 1]])
    const gone = lines(
      call(1, 'a1', { file_path: 'C:\\scratch\\page.html' }),
      reply(2, 'a1', published(A), { toolUseResult: { url: A, title: 'Directions' } }),
      call(3, 'a2', { url: A, file_path: 'C:\\scratch\\page.html' }),
      reply(4, 'a2', `<artifact-deleted url="${A}"/> the artifact you're updating was deleted, or you no longer have write access to it.`, {}, true)
    )
    expect(parseInventory('claude', gone).artifacts[0]).toMatchObject({ url: A, deleted: true, failed: false })
  })

  it('marks a deleted page only when the delete went through', () => {
    const base = [call(1, 'a1', { file_path: 'C:\\p.html' }), reply(2, 'a1', published(A), { toolUseResult: { url: A } })]
    const refused = lines(...base, call(3, 'd', { action: 'delete', url: A }), reply(4, 'd', "Deleting an Artifact needs the user's confirmation", {}, true))
    expect(parseInventory('claude', refused).artifacts[0].deleted).toBe(false)
    const done = lines(...base, call(3, 'd', { action: 'delete', url: A }), reply(4, 'd', 'Deleted.'))
    expect(parseInventory('claude', done).artifacts[0].deleted).toBe(true)
  })

  it('opens only claude.ai artifact links', () => {
    expect(isArtifactUrl(A)).toBe(true)
    expect(isArtifactUrl(B)).toBe(true)
    for (const url of ['http://claude.ai/artifact/x', 'https://claude.ai.evil.com/artifact/x', 'https://claude.ai/artifact/x?next=https://evil', 'javascript:alert(1)', '']) expect(isArtifactUrl(url)).toBe(false)
  })

  it('moves the artifacts key on a new publish', () => {
    const one = parseInventory('claude', lines(call(1, 'a1', { file_path: 'C:\\p.html' }), reply(2, 'a1', published(A), { toolUseResult: { url: A } })))
    const two = parseInventory('claude', lines(call(1, 'a1', { file_path: 'C:\\p.html' }), reply(2, 'a1', published(A), { toolUseResult: { url: A } }), call(3, 'a2', { url: A, file_path: 'C:\\p.html' }), reply(4, 'a2', updated(A))))
    expect(inventorySectionKeys(two).artifacts).not.toBe(inventorySectionKeys(one).artifacts)
  })
})

// Shapes copied from real Claude Code logs of the claude-artifacts connector, with paths, ids and titles replaced.
describe('artifacts published through the claude-artifacts connector', () => {
  const PAGE = 'https://claude.ai/artifact/LHvdoAt4kCNXiTiqsu4QRt'
  const SLUG = '9c3a9697-094d-4a4c-94a7-03aa1e9e7157'
  const mcp = (second: number, id: string, tool: string, input: object) => ({
    type: 'assistant',
    timestamp: T(second),
    message: { content: [{ type: 'tool_use', id, name: `mcp__claude-artifacts__${tool}`, input }] }
  })
  const blocks = (...texts: string[]) => texts.map((text) => ({ type: 'text', text }))
  const answer = (second: number, id: string, result: object, isError = false, extra = 'Once this session\'s watch connects...') => {
    const content = isError ? [{ type: 'text', text: String((result as { error: string }).error) }] : blocks(JSON.stringify(result), extra)
    return { ...reply(second, id, '', { toolUseResult: content }, isError), message: { content: [{ type: 'tool_result', tool_use_id: id, content, ...(isError ? { is_error: true } : {}) }] } }
  }

  it('lists a page made from a type, then counts its updates by slug', () => {
    const log = lines(
      mcp(1, 'c', 'create_from_type', { slug: 'type-slug', title: 'Early Issue Detection' }),
      answer(2, 'c', { slug: SLUG, title: 'Early Issue Detection', url: PAGE, type: { slug: 'type-slug', title: 'Design' } }, false, '---\ntitle: "Spring Menu Poster"\nurl: https://claude.ai/artifact/OTHER'),
      mcp(3, 'p', 'publish_files', { slug: SLUG, base_version: '1', files: [{ as: 'project/canvas.json', path: 'C:\scratch\canvas.json' }] }),
      answer(4, 'p', { appliedOver: '1', slug: SLUG, url: PAGE, version: '2' })
    )
    const inventory = parseInventory('claude', log)
    expect(inventory.artifacts).toEqual([
      { key: PAGE, url: PAGE, title: 'Early Issue Detection', file: 'C:\scratch\canvas.json', publishes: 2, lastAt: MS(3), failed: false, deleted: false }
    ])
    expect(inventory.connectors.map((entry) => entry.count)).toEqual([2])
  })

  it('lists a new page from publish_version and publish_files with its index.html, and ignores reads and guides', () => {
    const log = lines(
      mcp(1, 'g', 'guide', { topic: 'pages' }),
      answer(2, 'g', { note: 'rules' }),
      mcp(3, 'n', 'publish_files', { title: 'Explainer', files: [{ as: 'img/a.png', path: 'C:\s\a.png' }, { as: 'index.html', path: 'C:\s\index.html' }] }),
      answer(4, 'n', { slug: SLUG, url: PAGE, version: '1' }),
      mcp(5, 'r', 'read_artifact', { slug: SLUG }),
      answer(6, 'r', { slug: SLUG, url: PAGE, title: 'Explainer' }),
      mcp(7, 'v', 'publish_version', { title: 'Notes', content: '<!DOCTYPE html>' }),
      answer(8, 'v', { slug: 'other', url: B, version: '1' })
    )
    expect(parseInventory('claude', log).artifacts.map((a) => [a.url, a.title, a.file, a.publishes])).toEqual([
      [B, 'Notes', '', 1],
      [PAGE, 'Explainer', 'C:\s\index.html', 1]
    ])
  })

  it('marks a failed update on its page and a deleted page by slug', () => {
    const log = lines(
      mcp(1, 'n', 'publish_version', { title: 'Explainer', content: 'x' }),
      answer(2, 'n', { slug: SLUG, url: PAGE }),
      mcp(3, 'e', 'edit_version', { slug: SLUG, base_version: '1', edits: [] }),
      answer(4, 'e', { error: 'conflict' }, true),
      mcp(5, 'd', 'delete_artifact', { slug: SLUG }),
      answer(6, 'd', { deleted: true })
    )
    expect(parseInventory('claude', log).artifacts).toEqual([
      { key: PAGE, url: PAGE, title: 'Explainer', file: '', publishes: 1, lastAt: MS(3), failed: false, deleted: true }
    ])
  })
})
