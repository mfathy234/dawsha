import { bind, formatShortcut } from '../../shared/shortcuts'
import { toggleClipboardHistory } from '../components/clipboardPanel'
import { registerCommands } from './registry'

export function installClipboardCommands(): void {
  registerCommands({
    id: 'clipboard.open',
    title: 'Clipboard history',
    group: 'Actions',
    keywords: 'copy paste clips pinned recent',
    keys: [bind('Ctrl+Alt+V')],
    shortcut: formatShortcut(bind('Ctrl+Alt+V')),
    run: () => toggleClipboardHistory()
  })
}
