import type { CustomConfigInput, RunConfig } from '../../../shared/debug'
import { api } from '../../api'
import { confirmDialog, nextDialogId, present } from '../../components/dialogs'
import { toast } from '../../components/toast'
import { h } from '../../dom'
import { envText, parseEnv } from './model'
import { debugStore } from './store'

function field(label: string, control: HTMLElement, full = false): HTMLElement {
  return h('label', { class: `run-field${full ? ' full' : ''}` }, label, control)
}

/** Add configuration... (a blank custom one) or Edit configurations... (the chosen one; a detected one is saved as a local override). */
export function openConfigDialog(edit: boolean): void {
  const folder = debugStore.folder
  const current: RunConfig | null = edit ? debugStore.config : null
  if (!folder || (edit && !current)) return
  const detected = !!current && !current.custom
  const id = nextDialogId()
  const name = h('input', { class: 'text-input', id: `cfg-name-${id}`, value: current?.name ?? '', placeholder: 'Seed demo data', autocomplete: 'off' })
  const command = h('input', { class: 'text-input', id: `cfg-command-${id}`, value: current?.command ?? '', placeholder: 'dotnet run --project tools/Seed', autocomplete: 'off', spellcheck: 'false' })
  const cwd = h('input', { class: 'text-input', id: `cfg-cwd-${id}`, value: current?.cwd ?? '.', autocomplete: 'off' })
  const args = h('input', { class: 'text-input', id: `cfg-args-${id}`, value: current?.args ?? '', placeholder: '--count 50', autocomplete: 'off', spellcheck: 'false' })
  const url = h('input', { class: 'text-input', id: `cfg-url-${id}`, value: current?.url ?? '', placeholder: 'http://localhost:5000', autocomplete: 'off', spellcheck: 'false' })
  const env = h('textarea', { class: 'text-input run-env', id: `cfg-env-${id}`, spellcheck: 'false', rows: 4 }, envText(current?.env ?? {}))
  const error = h('p', { class: 'field-error', role: 'alert', hidden: true })
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, 'Cancel')
  const save = h('button', { class: 'btn primary', type: 'button', id: 'cfg-save' }, edit ? 'Save changes' : 'Add configuration')
  const remove = current?.custom ? h('button', { class: 'btn danger', type: 'button', id: 'cfg-remove' }, `Delete ${current.name}`) : null
  const dialog = h('div', { class: 'dialog run-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': edit ? 'Edit configuration' : 'Add configuration' },
    h('h2', {}, edit ? 'Edit configuration' : 'Add configuration'),
    h('p', { class: 'dialog-hint' }, detected ? `This one comes from ${current!.source}. Changes here are saved as a local override in .dawsha/run.json.` : 'A custom configuration runs any command in a folder. It is saved in .dawsha/run.json so it can be committed.'),
    h('div', { class: 'run-form' }, field('Name', name), field('Command', command), field('Working folder', cwd), field('Arguments', args), field('Address it listens on', url, true), field('Environment variables, one per line', env, true)),
    error,
    h('div', { class: 'dialog-actions' }, remove, cancel, save))
  const shown = present<boolean>(dialog, false, name)
  cancel.addEventListener('click', () => shown.finish(false))
  save.addEventListener('click', () => {
    const input: CustomConfigInput = { ...(current ? { id: current.id } : {}), name: name.value.trim(), command: command.value.trim(), args: args.value.trim(), cwd: cwd.value.trim() || '.', env: parseEnv(env.value), ...(url.value.trim() ? { url: url.value.trim() } : {}) }
    if (!input.name || !input.command) {
      error.textContent = 'Give it a name and a command.'
      error.hidden = false
      return
    }
    void api.debug.saveConfig(folder, input).then((list) => {
      debugStore.setList(list.configs, list.warnings, list.selected)
      const saved = list.configs.find((config) => config.name === input.name)
      if (saved) debugStore.select(saved.id)
      shown.finish(true)
    }).catch((failure: Error) => {
      error.textContent = failure.message
      error.hidden = false
    })
  })
  remove?.addEventListener('click', () => {
    if (!current) return
    void confirmDialog({ title: `Delete ${current.name}?`, body: `${current.name} is removed from .dawsha/run.json. The command it ran is not touched.`, confirmLabel: `Delete ${current.name}` }).then(async (sure) => {
      if (!sure) return
      const list = await api.debug.removeConfig(folder, current.id).catch((failure: Error) => { toast(failure.message); return null })
      if (list) debugStore.setList(list.configs, list.warnings, list.selected)
      shown.finish(true)
    })
  })
}
