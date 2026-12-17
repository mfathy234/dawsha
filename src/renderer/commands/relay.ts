import { AGENTS, AGENT_NAMES } from '../../shared/agents'
import { RELAY_SHORTCUT } from '../../shared/relay'
import { bind, formatShortcut } from '../../shared/shortcuts'
import { openRelayDialog, relayOfPane, switchRelay } from '../relayActions'
import { paneById, type AppState } from '../state'
import { registerCommands, registerProvider, type Command } from './registry'

function switchCommands(state: AppState): Command[] {
  const pane = paneById(state, state.focusedId)
  const found = pane ? relayOfPane(pane.id) : null
  if (!pane || !found) return []
  return AGENTS.filter((agent) => agent !== found.record.activeAgent).map((agent) => ({
    id: `relay.switch:${agent}`,
    title: `Switch to ${AGENT_NAMES[agent]}`,
    group: 'Actions',
    keywords: 'relay chat agent switch active baton',
    mark: agent,
    run: () => void switchRelay(pane.id, agent)
  }))
}

export function installRelayCommands(): void {
  const keys = bind(RELAY_SHORTCUT)
  registerCommands({
    id: 'relay.open',
    title: 'Relay chat',
    group: 'Actions',
    keywords: 'relay chat switch agent claude codex baton one chat',
    keys: [keys],
    shortcut: formatShortcut(keys),
    enabled: (state) => state.settings.projects.length > 0,
    run: () => openRelayDialog()
  })
  registerProvider(switchCommands)
}
