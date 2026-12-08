import { hasErrors, validateDraft, type McpDraftErrors } from '../../shared/mcpDraft'
import type { McpReport, McpWriteResult } from '../../shared/mcp'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { nextDialogId, present } from './dialogs'
import { buildForm, initialState, toDraft, type FormOptions } from './mcpForm'

const HINT = 'Dawsha saves a copy of each file before it writes.'

function banner(errors: McpDraftErrors, message: string | null): HTMLElement | null {
  const count = Object.values(errors).filter(Boolean).length
  const text = message && count === 0 ? message : count > 0 ? `${count} thing${count === 1 ? '' : 's'} need${count === 1 ? 's' : ''} fixing before this can be saved.` : null
  return text ? h('div', { class: 'mcp-notice err', role: 'alert' }, icon(ICONS.circleAlert), h('span', { class: 'mcp-grow' }, text)) : null
}

/** The Add and Edit form in a dialog. Resolves with the new report once saved, or null when the user cancels or removes. A save that fails keeps the form open with the errors under their fields. */
export function openMcpForm(options: FormOptions): Promise<McpReport | null> {
  const state = initialState(options)
  const id = nextDialogId()
  const titleId = `mcp-form-title-${id}`
  const edit = options.mode === 'edit' ? options.server : undefined
  const body = h('div', {})
  const actions = h('div', { class: 'mcp-form-actions' })
  const dialog = h('div', { class: 'dialog mcp-form', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': titleId }, h('h2', { id: titleId }, edit ? `Edit ${edit.name}` : 'Add MCP server'), body, actions)
  let errors: McpDraftErrors = {}
  let message: string | null = null
  let saving = false
  const cancel = h('button', { class: 'btn', type: 'button' }, 'Cancel')
  const save = h('button', { class: 'btn primary', type: 'button' }, edit ? 'Save changes' : 'Add server')
  const remove = edit && options.onRemove ? h('button', { class: 'btn mcp-txt-danger mcp-push', type: 'button' }, `Remove ${edit.name}`) : null
  const draw = (): void => {
    body.replaceChildren(...[banner(errors, message), buildForm(state, options, errors, draw), h('p', { class: 'mcp-hint' }, HINT)].filter((node): node is HTMLElement => node !== null))
    save.disabled = saving
    save.textContent = saving ? 'Saving…' : edit ? 'Save changes' : 'Add server'
  }
  actions.append(...[remove, cancel, save].filter((node): node is HTMLButtonElement => node !== null))
  draw()
  const shown = present<McpReport | null>(dialog, null, cancel)
  cancel.addEventListener('click', () => shown.finish(null))
  remove?.addEventListener('click', () => {
    shown.finish(null)
    if (edit) options.onRemove?.(edit)
  })
  save.addEventListener('click', async () => {
    const draft = toDraft(state)
    errors = validateDraft({ ...draft, projectId: draft.scope === 'user' ? null : (draft.projectId ?? 'none') })
    if (hasErrors(errors)) return draw()
    saving = true
    message = null
    draw()
    const result: McpWriteResult = await (edit ? api.mcp.edit({ id: edit.id, draft }) : api.mcp.add({ draft })).catch(() => ({ ok: false as const, error: 'The server could not be saved.' }))
    saving = false
    if (result.ok) return shown.finish(result.report)
    errors = result.errors ?? {}
    message = result.error
    draw()
  })
  return shown.result
}
