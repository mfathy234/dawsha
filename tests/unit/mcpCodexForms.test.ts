import { describe, expect, it } from 'vitest'
import type { McpDraft } from '../../src/shared/mcpDraft'
import { listCodexServers, setCodexEnabled } from '../../src/shared/mcpCodex'
import { addCodexServer, removeCodexServer, replaceCodexServer } from '../../src/shared/mcpCodexEdit'
import { tomlProblems } from '../../src/shared/mcpToml'

const draft = (over: Partial<McpDraft> = {}): McpDraft => ({ name: 'foo', agents: ['codex'], scope: 'user', projectId: null, transport: 'stdio', command: 'npx', args: [], env: [], url: '', headers: [], ...over })

const INLINE = '[mcp_servers]\nfoo = { command = "npx", args = ["-y", "x"] }\n'
const DOTTED = 'mcp_servers.foo.command = "npx"\nmcp_servers.foo.args = ["a"]\n'
const ROOT_INLINE = 'mcp_servers = { foo = { command = "npx" } }\n'
const KEY_DOTTED = '[mcp_servers.foo]\ncommand = "npx"\nenv.TOKEN = "t"\n'
const FORMS = { inline: INLINE, dotted: DOTTED, rootInline: ROOT_INLINE, keyDotted: KEY_DOTTED }

describe('codex servers written as inline tables or dotted keys', () => {
  for (const [label, text] of Object.entries(FORMS)) {
    it(`refuses to add a server that already exists as ${label}`, () => {
      const result = addCodexServer(text, 'foo', draft())
      expect(result.ok).toBe(false)
    })
    it(`refuses to edit or remove ${label}`, () => {
      expect(replaceCodexServer(text, 'foo', 'foo', draft()).ok).toBe(false)
      expect(removeCodexServer(text, 'foo').ok).toBe(false)
    })
    it(`lists ${label} as read-only with a note`, () => {
      const found = listCodexServers(text, 'c.toml').find((server) => server.name === 'foo')
      expect(found).toMatchObject({ name: 'foo', toggle: 'readonly', transport: { kind: 'stdio', command: 'npx' } })
      expect(found?.note).toMatch(/inline|dotted/i)
      expect(setCodexEnabled(text, 'foo', false)).toBeNull()
    })
  }

  it('still adds a different name next to an inline server', () => {
    const result = addCodexServer(INLINE, 'bar', draft({ name: 'bar' }))
    expect(result.ok).toBe(true)
  })

  it('lists a normal table as switchable with no note', () => {
    const found = listCodexServers('[mcp_servers.foo]\ncommand = "npx"\n', 'c.toml')[0]
    expect(found.toggle).toBe('file')
    expect(found.note).toBeNull()
  })
})

describe('tomlProblems', () => {
  it('counts lines it cannot read and repeated tables or keys', () => {
    expect(tomlProblems('[a]\nb = 1\n')).toBe(0)
    expect(tomlProblems('[a]\nb = = 1\n')).toBeGreaterThan(0)
    expect(tomlProblems('[a]\n[a]\n')).toBeGreaterThan(0)
    expect(tomlProblems('[a]\nb = 1\nb = 2\n')).toBeGreaterThan(0)
  })
})
