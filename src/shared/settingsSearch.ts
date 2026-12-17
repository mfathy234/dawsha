export type SearchSectionId = string

export interface SearchSection {
  id: SearchSectionId
  label: string
  lede: string
}

/** What each section holds, so "Find in Settings" can name a section from a row's label or description without drawing it. */
export const SETTINGS_INDEX: Readonly<Record<string, readonly string[]>> = {
  'agent-status': [
    "Use the agent's title spinner to tell when it is working",
    'Recognise more approval prompts MCP workflows Codex trust update blocked rules',
    "Don't send text to an agent that is waiting for approval",
    "Tell me when a sent prompt doesn't start the agent five seconds",
    'Keep panes whose folder is gone with a warning Choose folder Close',
    'Keep layout snapshots restore earlier layout 15 minutes 48',
    'Peek at agents instead of switching layout drawer sidebar Board Waiting on you',
    'Show why a state was detected reason popover this is wrong',
    'Let agents control Dawsha dawsha agent command custom detection rules agent-rules.json'
  ],
  http: [
    'Agent access HTTP requests Off Ask for writes Ask for every request Never ask dawsha-http MCP',
    'Trusted environments agents never ask before writing',
    'History size sent requests kept',
    'Body cap megabytes large responses saved to a file',
    'Clear history Clear cookies cookie jar'
  ],
  general: [
    'Shell drawer height Ctrl+` terminal',
    'PlantUML jar path Java local diagrams MIT download',
    'When I close the window Quit Dawsha Keep running in the tray',
    'Start at sign-in Start Dawsha when you sign in Start hidden in the tray installed app',
    'Command palette shortcut Ctrl or Alt plus a key',
    'Sessions dim sessions you are not working in',
    'Live activity animate In this chat files connectors skills reads edits motion',
    'In this chat density compact comfortable rows',
    'Open sessions as Terminal or Chat',
    'Relay chat New session menu one chat several agents switch',
    'Saved prompts slash save',
    'Tag colours colour sessions by their tag',
    'Recap one-line summary below the title',
    'Terminal rendering sleep hidden terminals WebGL',
    'Show images in the terminal inline sixel iTerm IIP',
    'Font ligatures programming symbols contextual font',
    'Limit line length in full screen cap the terminal width columns',
    'Reading view open when I scroll far back in a terminal fold blocks',
    'Sidebar start with the sidebar collapsed',
    'Getting started setup guide',
    'Recordings'
  ],
  appearance: [
    'Companion puppy pet mascot dog colour accessory outfit size reactions turn off',
    'Desktop app style Quiet panes Sidebar frame Warm tone',
    'Panes Classic Quiet rounded panes',
    'Frame Top bar Sidebar',
    'Tone Cool Warm neutral greys',
    'Layout when Dawsha opens Grid Board Side panel',
    'Theme choose a theme and terminal background colours',
    'Sessions grid Calm focus Mission control tiles',
    'Large session move the session I pick to the large spot'
  ],
  notifications: [
    'Long shell commands notify when a command finishes after 30 seconds',
    'To-do list done notify when every step of a to-do list is done',
    'To-do step looks stuck notify when a step runs 10 minutes with no activity',
    'Session info live status line',
    'Mini window show when minimized',
    'Notifications notify when a session is done or needs you',
    'Usage limits Warn me before a usage limit 80% 95% Claude Codex 5-hour weekly',
    'Catch-up card while you were away what happened after 20 minutes',
    'Sound play a sound with notifications',
    'Highlight lines matching rules regex colour error warning notify me when a line matches watch for words'
  ],
  agents: [
    'Claude Codex full access runs without approval prompts',
    'Installs manage the command-line agents',
    'Session presets saved from New session'
  ],
  accounts: [
    'Claude accounts switch account login sign in add account save current login rename colour remove',
    'Near a limit suggest a switch automatically threshold 5-hour weekly most room next in list',
    'Open Claude tabs on a switch ask resume leave running limits pill badge'
  ],
  mcp: ['MCP servers each agent is set up with'],
  features: ['Claude Code features to-do tools CLAUDE_CODE_ENABLE_TODO_TOOLS', 'Task tools CLAUDE_CODE_ENABLE_TASKS settings.json env switch new sessions'],
  import: ['Import settings file preview projects preferences', 'Export settings Browse'],
  remote: ['Remote access phone pairing link QR code Cloudflare tunnel', 'Phones devices paired', 'Phone alerts and limits'],
  updates: ['Current version', 'Automatic checks for updates', 'Status check now download install'],
  about: ['Version GitHub repository releases license', 'Data folder settings file usage history', 'Changelog what is new release notes']
}

const tokens = (query: string): string[] => query.toLocaleLowerCase().split(/\s+/).filter((word) => word !== '')

/** True when every word of the query is found in the text, in any order, ignoring case. An empty query matches everything. */
export function matchesQuery(query: string, ...texts: readonly string[]): boolean {
  const words = tokens(query)
  if (words.length === 0) return true
  const haystack = texts.join(' ').toLocaleLowerCase()
  return words.every((word) => haystack.includes(word))
}

/** The sections whose name, intro or rows match the query, in their order. */
export function sectionsMatching<T extends SearchSection>(sections: readonly T[], query: string): T[] {
  if (tokens(query).length === 0) return [...sections]
  return sections.filter((section) => matchesQuery(query, section.label, section.lede, ...(SETTINGS_INDEX[section.id] ?? [])))
}

/** Whether the section's own name or intro matches, which shows all of its rows instead of only the matching ones. */
export function sectionTitleMatches(section: SearchSection, query: string): boolean {
  return tokens(query).length > 0 && matchesQuery(query, section.label, section.lede)
}
