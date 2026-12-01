/**
 * Friendly names for MCP servers. Claude logs a connector's tool as mcp__<server>__<tool>, where the server
 * can carry a plugin or claude.ai prefix (plugin_github_github, claude_ai_Gmail). The same connector gets the
 * same name and key however it was installed.
 */

/** Readable names for servers whose plain id does not title-case well, keyed in lower case. */
const NAMED: Readonly<Record<string, string>> = {
  github: 'GitHub',
  gitlab: 'GitLab',
  gmail: 'Gmail',
  'google-calendar': 'Google Calendar',
  google_calendar: 'Google Calendar',
  'google-drive': 'Google Drive',
  google_drive: 'Google Drive',
  'google-workspace': 'Google Workspace',
  'claude-in-chrome': 'Chrome',
  claude_browser: 'Browser',
  context7: 'Context7',
  posthog: 'PostHog',
  hubspot: 'HubSpot',
  pandadoc: 'PandaDoc',
  vidiq: 'vidIQ',
  youtube: 'YouTube',
  n8n: 'n8n',
  'n8n-mcp': 'n8n',
  'claude-terminal': 'Claude Terminal',
  'helper-desk': 'Helper Desk'
}

const PREFIXES = [/^plugin_[^_]+_/i, /^claude_ai_/i]

/** The server id without the plugin or claude.ai prefix, as logged otherwise. */
export function bareServer(server: string): string {
  let bare = server.trim()
  for (const prefix of PREFIXES) bare = bare.replace(prefix, '')
  return bare === '' ? server.trim() : bare
}

const titleCase = (text: string): string =>
  text
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join(' ')

/** The name shown for a server: Gmail for claude_ai_Gmail, GitHub for plugin_github_github, Linear Tools for linear-tools. */
export function connectorName(server: string): string {
  const bare = bareServer(server)
  return NAMED[bare.toLowerCase()] ?? (titleCase(bare) || 'Connector')
}

/** The key calls are grouped by: the same for every spelling of one server. */
export const connectorKey = (server: string): string => bareServer(server).toLowerCase().replace(/[^a-z0-9]/g, '') || 'connector'

/** "search_threads" or "get-file" as words, without a leading copy of the connector's own name: "fireflies_get_transcripts" becomes "get transcripts". */
export function humanTool(tool: string, server: string): string {
  const words = tool.split(/[-_.\s]+/).filter(Boolean).map((word) => word.toLowerCase())
  const own = new Set([connectorKey(server), ...bareServer(server).toLowerCase().split(/[-_\s]+/)])
  while (words.length > 1 && own.has(words[0])) words.shift()
  return words.join(' ') || tool
}
