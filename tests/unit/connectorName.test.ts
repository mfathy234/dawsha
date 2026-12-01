import { describe, expect, it } from 'vitest'
import { mcpParts } from '../../src/shared/chatKind'
import { bareServer, connectorKey, connectorName, humanTool } from '../../src/shared/connectorName'

describe('mcpParts', () => {
  it('splits a logged MCP tool name into server and tool', () => {
    expect(mcpParts('mcp__claude_ai_Gmail__search_threads')).toEqual({ server: 'claude_ai_Gmail', tool: 'search_threads' })
    expect(mcpParts('mcp__plugin_github_github__get_me')).toEqual({ server: 'plugin_github_github', tool: 'get_me' })
  })

  it('is null for a built-in tool', () => {
    expect(mcpParts('Read')).toBeNull()
  })
})

describe('connectorName', () => {
  it('drops the plugin and claude.ai prefixes', () => {
    expect(bareServer('plugin_github_github')).toBe('github')
    expect(bareServer('claude_ai_Google_Drive')).toBe('Google_Drive')
    expect(connectorName('claude_ai_Gmail')).toBe('Gmail')
    expect(connectorName('plugin_github_github')).toBe('GitHub')
  })

  it('title-cases a server it does not know', () => {
    expect(connectorName('linear-tools')).toBe('Linear Tools')
    expect(connectorName('claude_ai_Google_Drive')).toBe('Google Drive')
  })

  it('groups every spelling of one server under one key', () => {
    expect(connectorKey('plugin_github_github')).toBe(connectorKey('github'))
    expect(connectorKey('claude_ai_Google_Drive')).toBe('googledrive')
  })

  it('keeps a server id that is only a prefix', () => {
    expect(bareServer('claude_ai_')).toBe('claude_ai_')
  })
})

describe('humanTool', () => {
  it('turns a tool id into words and drops a leading copy of the connector name', () => {
    expect(humanTool('search_threads', 'claude_ai_Gmail')).toBe('search threads')
    expect(humanTool('fireflies_get_transcripts', 'fireflies')).toBe('get transcripts')
    expect(humanTool('notion-search', 'notion')).toBe('search')
  })

  it('keeps a tool that is only the connector name', () => {
    expect(humanTool('github', 'github')).toBe('github')
  })
})
