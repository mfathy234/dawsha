import { bind, formatShortcut } from '../../shared/shortcuts'
import { paneById, store, type AppState } from '../state'
import { agentTerminalHasFocus, canJumpBlock, jumpBlock, terminalHasFocus, toggleOutline, toggleReading } from '../terminalActions'
import { toggleSessionSummary } from '../chat/sessionSummaryRegistry'
import { registerCommands, type Command } from './registry'

const hasPane = (state: AppState): boolean => paneById(state, state.focusedId) !== undefined

const keys = (text: string): Pick<Command, 'keys' | 'shortcut'> => ({ keys: [bind(text)], shortcut: formatShortcut(bind(text)) })

const focusedPane = (run: (paneId: string) => void) => (): void => {
  const paneId = store.state.focusedId
  if (paneId) run(paneId)
}

/**
 * Registered ahead of the built-in commands: Ctrl+Alt+R is the session summary in an agent's terminal, and Ctrl+Shift+O is the block outline
 * while a terminal has the keyboard, and keeps filtering the sidebar everywhere else.
 */
export function installBlockCommands(): void {
  registerCommands(
    {
      id: 'terminal.reading',
      title: 'Session summary: prompts, files changed, commands run',
      group: 'Actions',
      keywords: 'summary session recap turns prompts files changed commands reading view',
      ...keys('Ctrl+Alt+R'),
      keyWhen: agentTerminalHasFocus,
      scope: 'grid',
      enabled: hasPane,
      run: focusedPane(toggleSessionSummary)
    },
    {
      id: 'terminal.reading-fold',
      title: 'Reading view: fold long output',
      group: 'Actions',
      keywords: 'scrollback blocks fold unfold read back long output commands',
      ...keys('Ctrl+Alt+Shift+R'),
      keyWhen: agentTerminalHasFocus,
      scope: 'grid',
      enabled: hasPane,
      run: focusedPane(toggleReading)
    },
    {
      id: 'terminal.outline',
      title: 'Block outline: jump to a command or error',
      group: 'Actions',
      keywords: 'blocks list prompts commands errors find jump',
      ...keys('Ctrl+Shift+O'),
      keyWhen: terminalHasFocus,
      scope: 'grid',
      enabled: hasPane,
      run: focusedPane(toggleOutline)
    },
    {
      id: 'terminal.previous-block',
      title: 'Go to the previous block',
      group: 'Actions',
      keywords: 'jump scroll command output tool',
      ...keys('Alt+ArrowUp'),
      keyWhen: terminalHasFocus,
      scope: 'grid',
      enabled: (state) => hasPane(state) && canJumpBlock(-1),
      run: () => jumpBlock(-1)
    },
    {
      id: 'terminal.next-block',
      title: 'Go to the next block',
      group: 'Actions',
      keywords: 'jump scroll command output tool',
      ...keys('Alt+ArrowDown'),
      keyWhen: terminalHasFocus,
      scope: 'grid',
      enabled: (state) => hasPane(state) && canJumpBlock(1),
      run: () => jumpBlock(1)
    }
  )
}
