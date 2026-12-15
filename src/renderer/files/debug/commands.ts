import { registerCommands, type Command } from '../../commands/registry'
import type { KeyBinding } from '../../../shared/shortcuts'
import { formatShortcut } from '../../../shared/shortcuts'
import type { AppState } from '../../state'
import { controlSession, restartLatest, runSelected, stopLatest } from './runApi'
import { runtime } from './runtime'
import { debugStore } from './store'

const filesOnly = (state: AppState): boolean => state.view === 'files'
const paused = (): boolean => debugStore.session?.state === 'paused'

const keys = (key: string, ctrl = false, shift = false): Pick<Command, 'keys' | 'shortcut'> => {
  const binding: KeyBinding = { key, ctrl, shift, alt: false }
  return { keys: [binding], shortcut: formatShortcut(binding) }
}

const openDialog = async (edit: boolean): Promise<void> => (await import('./configDialog')).openConfigDialog(edit)

function toggleBreakpointHere(): void {
  const active = runtime.host?.active()
  if (active) runtime.bridge?.toggleAt(active.path, active.line)
}

/** Run, Debug and stepping commands; they work only while Files shows. */
export function installDebugCommands(): void {
  const base = { group: 'Actions', enabled: filesOnly }
  registerCommands(
    { ...base, id: 'debug.run', title: 'Run', keywords: 'run start app without debugging', ...keys('F5', true), run: () => void runSelected('run') },
    { ...base, id: 'debug.start', title: 'Start debugging', keywords: 'debug run attach f5', ...keys('F5'), keyWhen: () => !paused(), run: () => void runSelected('debug') },
    { ...base, id: 'debug.hot', title: 'Run with Hot Reload', keywords: 'hot reload watch dotnet', run: () => void runSelected('hot') },
    { ...base, id: 'debug.stop', title: 'Stop', keywords: 'stop run debug end', ...keys('F5', false, true), run: () => void stopLatest() },
    { ...base, id: 'debug.restart', title: 'Restart', keywords: 'restart run debug', ...keys('F5', true, true), run: () => void restartLatest() },
    { ...base, id: 'debug.add-config', title: 'Add configuration...', keywords: 'run configuration custom command', run: () => void openDialog(false) },
    { ...base, id: 'debug.edit-config', title: 'Edit configurations...', keywords: 'run configuration edit override', run: () => void openDialog(true) },
    { ...base, id: 'debug.breakpoint', title: 'Toggle breakpoint', keywords: 'debug breakpoint line f9', ...keys('F9'), run: toggleBreakpointHere },
    { ...base, id: 'debug.continue', title: 'Continue', keywords: 'debug continue resume', ...keys('F5'), keyWhen: paused, enabled: (state: AppState) => filesOnly(state) && paused(), run: () => void controlSession('continue') },
    { ...base, id: 'debug.pause', title: 'Pause', keywords: 'debug pause break', ...keys('F6'), enabled: (state: AppState) => filesOnly(state) && debugStore.session?.state === 'running', run: () => void controlSession('pause') },
    { ...base, id: 'debug.step-over', title: 'Step over', keywords: 'debug step next line', ...keys('F10'), keyWhen: paused, enabled: (state: AppState) => filesOnly(state) && paused(), run: () => void controlSession('stepOver') },
    { ...base, id: 'debug.step-into', title: 'Step into', keywords: 'debug step into call', ...keys('F11'), keyWhen: paused, enabled: (state: AppState) => filesOnly(state) && paused(), run: () => void controlSession('stepInto') },
    { ...base, id: 'debug.step-out', title: 'Step out', keywords: 'debug step out return', ...keys('F11', false, true), keyWhen: paused, enabled: (state: AppState) => filesOnly(state) && paused(), run: () => void controlSession('stepOut') }
  )
}
