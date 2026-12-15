import {
  AUTH_LABELS, CONNECTION_STRING_EXAMPLES, DB_ENGINES, DEFAULT_PORTS, ENGINE_LABELS, MAX_NAME_LENGTH,
  type DbAuth, type DbCandidate, type DbConnectionInfo, type DbEngine, type DbMode
} from '../../shared/dbConnections'
import { api } from '../api'
import { confirmDialog, nextDialogId, present } from '../components/dialogs'
import { selectMenu, syncSelectMenu } from '../components/selectMenu'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { SERVICE_ICONS } from './serviceIcons'
import { dbState } from './dbState'

type Pick = DbCandidate | 'manual' | null
type Outcome = DbConnectionInfo | 'discover' | null

const button = (label: string, kind: string, onClick: () => void, svg?: string) =>
  h('button', { type: 'button', class: `btn ${kind}`.trim(), onClick }, svg ? icon(svg) : null, label)

function head(title: string, titleId: string, close: () => void): HTMLElement {
  return h('div', { class: 'db-cap' }, icon(SERVICE_ICONS.database), h('h2', { id: titleId }, title),
    h('button', { type: 'button', class: 'icon-btn small', 'aria-label': 'Close dialog', title: 'Close dialog', onClick: close }, icon(ICONS.close)))
}

/** Lists what is already known about this computer: listening default ports and running database containers. Nothing is probed or signed in to. */
function discoverDialog(): Promise<Pick> {
  const titleId = `dlg-title-${nextDialogId()}`
  const list = h('div', { class: 'db-found', 'aria-live': 'polite' })
  const label = h('div', { class: 'db-label' }, 'Local services')
  let finish: (value: Pick) => void = () => undefined
  const scan = async (): Promise<void> => {
    list.replaceChildren(h('p', { class: 'db-note', role: 'status' }, 'Looking for local databases…'))
    const found = await api.db.discover().catch(() => [])
    label.textContent = `Local services · ${found.length}`
    list.replaceChildren(...(found.length
      ? found.map((c) => h('button', { type: 'button', class: 'db-found-row', onClick: () => finish(c) },
        h('span', { class: 'db-found-text' }, h('b', {}, ENGINE_LABELS[c.engine]), h('small', {}, `${c.host}:${c.port}${c.name && c.name !== ENGINE_LABELS[c.engine] ? `   ·   ${c.name}` : ''}`)),
        h('span', { class: 'db-found-state' }, c.source === 'docker' ? 'Container' : 'Listening'), icon(ICONS.chevronRight)))
      : [h('p', { class: 'db-note', role: 'status' }, 'No local databases found. Start a server or a container, then scan again, or enter the details yourself.')]))
  }
  const dialog = h('div', { class: 'dialog db-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': titleId, 'data-own-dismiss': '' },
    head('Discover local databases', titleId, () => finish(null)),
    h('div', { class: 'db-inside' },
      h('p', {}, 'Choose a local service to prefill its connection details. Dawsha only reads the ports that are already open and the containers that are running. It never signs in.'),
      label, list),
    h('div', { class: 'db-base' }, button('Enter manually', '', () => finish('manual'), ICONS.plus), h('span', { class: 'db-grow' }),
      button('Scan again', 'plain', () => void scan()), button('Cancel', 'plain', () => finish(null))))
  const shown = present<Pick>(dialog, null, dialog.querySelector<HTMLElement>('button.btn')!)
  finish = shown.finish
  void scan()
  return shown.result
}

function connectionDialog(prefill?: DbCandidate): Promise<Outcome> {
  const titleId = `dlg-title-${nextDialogId()}`
  let engine: DbEngine = prefill?.engine ?? 'postgres'
  let auth: DbAuth = 'password'
  let mode: DbMode = 'details'
  let busy = false
  const field = (text: string, input: HTMLElement, id: string) => h('label', { class: 'db-field', for: id }, text, input)
  const text = (id: string, extra: Record<string, string | boolean> = {}) => h('input', { id, autocomplete: 'off', spellcheck: 'false', ...extra })
  const nameInput = text('db-name', { maxlength: String(MAX_NAME_LENGTH), placeholder: 'e.g. Store · Development', value: prefill ? `${prefill.name} · ${ENGINE_LABELS[prefill.engine]}` : '' })
  const type = h('select', { id: 'db-type', 'aria-label': 'Database type', onChange: () => { engine = type.value as DbEngine; auth = 'password'; port.value = String(DEFAULT_PORTS[engine] || ''); sync() } },
    ...DB_ENGINES.map((e) => h('option', { value: e }, ENGINE_LABELS[e])))
  type.value = engine
  const authSelect = h('select', { id: 'db-auth', 'aria-label': 'Authentication', onChange: () => { auth = authSelect.value as DbAuth; sync() } },
    ...(['password', 'windows'] as const).map((a) => h('option', { value: a }, AUTH_LABELS[a])))
  const host = text('db-host', { value: prefill?.host ?? 'localhost' })
  const port = text('db-port', { type: 'number', min: '1', max: '65535', value: String(prefill?.port ?? DEFAULT_PORTS[engine]) })
  const database = text('db-database', { value: prefill?.engine === 'postgres' ? 'postgres' : '' })
  const user = text('db-user', { placeholder: 'dev' })
  const password = text('db-password', { type: 'password', autocomplete: 'new-password', placeholder: 'Optional' })
  const file = text('db-file', { placeholder: 'C:\\Data\\store.db' })
  const string = h('textarea', { id: 'db-string', spellcheck: 'false', autocomplete: 'off', rows: '3' })
  const ssl = h('input', { type: 'checkbox', id: 'db-ssl' })
  const readOnly = h('input', { type: 'checkbox', id: 'db-read', checked: true })
  const status = h('div', { class: 'db-status', role: 'status' })
  const addressRow = h('div', { class: 'db-row address' }, field('Host', host, 'db-host'), field('Port', port, 'db-port'))
  const authBox = h('div', { class: 'db-field' }, 'Authentication', selectMenu(authSelect))
  const databaseRow = h('div', { class: 'db-row' }, field('Database name', database, 'db-database'), authBox)
  const userLabel = h('span', {}, 'Username')
  const credentials = h('div', { class: 'db-row' }, h('label', { class: 'db-field', for: 'db-user' }, userLabel, user), field('Password', password, 'db-password'))
  const fileRow = field('Database file', file, 'db-file')
  const stringRow = field('Connection string', string, 'db-string')
  const windowsNote = h('p', { class: 'db-note' }, 'Windows authentication signs in with the Windows account and password you enter (NTLM). Single sign-on with your current Windows session needs a native module that Dawsha does not ship.')
  const detail = h('div', {}, addressRow, databaseRow, credentials, windowsNote, fileRow)
  const tabs = h('div', { class: 'db-tabs layout-switch' },
    ...(['Details', 'Connection string'] as const).map((label, index) => h('button', { type: 'button', class: 'btn small', 'aria-pressed': String(index === 0), onClick: () => { mode = index ? 'string' : 'details'; sync() } }, label)))
  let finish: (value: Outcome) => void = () => undefined

  function sync(): void {
    const sqlite = engine === 'sqlite'
    type.value = engine
    authSelect.value = auth
    syncSelectMenu(type)
    syncSelectMenu(authSelect)
    detail.hidden = mode === 'string'
    stringRow.hidden = mode !== 'string'
    addressRow.hidden = sqlite
    databaseRow.hidden = sqlite
    fileRow.hidden = !sqlite || mode === 'string'
    authBox.hidden = engine !== 'sqlserver'
    credentials.hidden = sqlite
    windowsNote.hidden = !(engine === 'sqlserver' && auth === 'windows')
    userLabel.textContent = engine === 'sqlserver' && auth === 'windows' ? 'Windows account (DOMAIN\\user)' : 'Username'
    ssl.closest('label')!.hidden = sqlite || mode === 'string'
    string.placeholder = CONNECTION_STRING_EXAMPLES[engine]
    ;[...tabs.children].forEach((tab, index) => tab.setAttribute('aria-pressed', String(index === (mode === 'string' ? 1 : 0))))
    for (const el of [host, port, database, user, password, file, string]) el.toggleAttribute('disabled', !!el.closest('[hidden]'))
    status.textContent = ''
    status.className = 'db-status'
  }

  const say = (message: string, good = false): void => { status.textContent = message; status.className = `db-status ${good ? 'good' : 'bad'}` }

  const input = () => ({
    name: nameInput.value.trim(), engine, mode, host: host.value.trim(), port: Number(port.value), database: database.value.trim(), file: file.value.trim(),
    auth, user: user.value, password: password.value, connectionString: string.value.trim(), ssl: ssl.checked, readOnly: readOnly.checked
  })

  const test = h('button', { type: 'button', class: 'btn' }, icon(ICONS.plug), 'Test connection')
  const save = h('button', { type: 'button', class: 'btn primary' }, icon(ICONS.check), 'Save & Connect')
  const run = async (saving: boolean): Promise<void> => {
    if (busy) return
    const data = input()
    if (!data.name) return say('Give the connection a name.')
    if (dbState.connections.some((c) => c.name.toLowerCase() === data.name.toLowerCase())) return say('Use a unique connection name.')
    busy = true
    test.disabled = save.disabled = true
    say('Connecting…', true)
    try {
      const tested = await api.db.test(data)
      if (!tested.ok) return say(tested.error)
      if (!saving) return say(`Connection works · ${ENGINE_LABELS[engine]}`, true)
      const saved = await api.db.save(data)
      if (!saved.ok) return say(saved.error)
      finish(saved.info)
    } catch { say('Dawsha could not reach the database service. Try again.') } finally {
      busy = false
      test.disabled = save.disabled = false
    }
  }
  test.addEventListener('click', () => void run(false))
  save.addEventListener('click', () => void run(true))

  const form = h('form', { autocomplete: 'off', onSubmit: (event: Event) => { event.preventDefault(); void run(true) } },
    h('div', { class: 'db-inside' },
      h('div', { class: 'db-row db-top' }, h('span', { class: 'svc-mut' }, 'Passwords and connection strings are encrypted on this computer.'), h('span', { class: 'db-grow' }),
        button('Discover local databases', 'good', () => finish('discover'), ICONS.search)),
      h('div', { class: 'db-row' }, field('Connection name', nameInput, 'db-name'), h('div', { class: 'db-field' }, 'Database type', selectMenu(type))),
      tabs, detail, stringRow,
      h('div', { class: 'db-choices' },
        h('label', { class: 'db-check' }, ssl, 'Use SSL'),
        h('label', { class: 'db-check' }, readOnly, 'Read only')),
      status,
      h('p', { class: 'db-note' }, 'Read only refuses statements that change data. Turn it off to run writes, each of which asks you to confirm first.'),
      h('p', { class: 'db-note', id: 'db-read-note' }, 'Read only reads the statement, so it is a best effort, most of all on SQL Server, where a stored procedure can change data. A login that can only read is the real protection.')),
    h('div', { class: 'db-base' }, test, h('span', { class: 'db-grow' }), button('Cancel', 'plain', () => finish(null)), save))
  const dialog = h('div', { class: 'dialog db-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': titleId, 'data-own-dismiss': '' },
    head('New connection', titleId, () => finish(null)), form)
  sync()
  const shown = present<Outcome>(dialog, null, nameInput)
  finish = shown.finish
  return shown.result
}

/** New connection and Discover local databases are one flow: discovery prefills the form, and the form can go back to discovery. */
export async function addConnection(start: 'new' | 'discover' = 'new'): Promise<DbConnectionInfo | null> {
  let step: 'new' | 'discover' = start
  let prefill: DbCandidate | undefined
  for (;;) {
    if (step === 'discover') {
      const picked = await discoverDialog()
      if (!picked) return null
      prefill = picked === 'manual' ? undefined : picked
      step = 'new'
    }
    const result = await connectionDialog(prefill)
    if (result === 'discover') { step = 'discover'; continue }
    if (result) dbState.added(result)
    return result
  }
}

export async function removeConnection(info: DbConnectionInfo): Promise<boolean> {
  const confirmed = await confirmDialog({
    title: `Remove ${info.name}?`,
    body: `This removes the saved connection "${info.name}" and its saved password or connection string from this computer. The database itself is not changed.`,
    confirmLabel: `Remove ${info.name}`
  })
  if (!confirmed) return false
  await dbState.remove(info.id)
  return true
}
