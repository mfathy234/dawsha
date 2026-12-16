import {
  AAD_USE, ALGS, CryptoError, DEFAULT_ITERATIONS, IV_USE, KEYED, MAX_INPUT_BYTES, NO_FORMAT, ONE_WAY, PASS, algLabel, formatBytes, keyBytes, keyInfo, ivLength, needBytes, pemCheck, runEncoding, toB64, toB64u, toHex, ENCODING_KINDS,
  type CryptoAlg, type CryptoRequest, type CryptoResult, type CryptoToolApi, type SavedKeyInfo
} from '../../shared/cryptoTool'
import { confirmDialog, promptDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import { h, icon } from '../dom'
import { HX } from './httpIcons'
import { openMenu, type MenuEntry } from './menus'
import { hxCheck, segment } from './ui'
import { debounced } from './toolPage'

interface State {
  decrypt: boolean
  alg: string
  keyFormat: 0 | 1
  key: string
  passphrase: string
  salt: string
  iterations: string
  ivMode: 0 | 1
  iv: string
  aad: string
  input: string
  outputFormat: 0 | 1
  combine: boolean
  publicKey: string
  privateKey: string
  loaded: string
}

interface Outcome {
  output: string
  error: string
  soft: boolean
  iv: string
}

const randomHex = (bytes: number): string => toHex(crypto.getRandomValues(new Uint8Array(bytes)))
const api = (): CryptoToolApi | undefined => (window.gridApi as unknown as { cryptoTool?: CryptoToolApi }).cryptoTool
const SAMPLE_INPUT = 'Order 10482 paid by Maya Chen · 84.00'

function initialState(): State {
  return { decrypt: false, alg: 'aes-256-gcm', keyFormat: 0, key: randomHex(32), passphrase: '', salt: randomHex(16), iterations: DEFAULT_ITERATIONS.pbkdf2, ivMode: 0, iv: '', aad: '', input: SAMPLE_INPUT, outputFormat: 0, combine: true, publicKey: '', privateKey: '', loaded: '' }
}

const algOf = (state: State): CryptoAlg => ALGS.find((alg) => alg.id === state.alg) ?? ALGS[0]

function request(state: State): CryptoRequest {
  return { alg: state.alg, decrypt: state.decrypt, input: state.input, outputFormat: state.outputFormat, keyFormat: state.keyFormat, key: state.key, passphrase: state.passphrase, salt: state.salt, iterations: state.iterations, ivMode: state.ivMode, iv: state.iv, aad: state.aad, combine: state.combine, publicKey: state.publicKey, privateKey: state.privateKey }
}

async function compute(state: State): Promise<Outcome> {
  const none = { output: '', error: '', soft: false, iv: '' }
  if (!state.input) return none
  const alg = algOf(state)
  if (new TextEncoder().encode(state.input).length > MAX_INPUT_BYTES) return { ...none, error: 'The input is larger than 5 MB.' }
  try {
    if (ENCODING_KINDS.includes(alg.kind)) return { ...none, output: runEncoding(alg, state.decrypt, state.input) }
  } catch (error) {
    return { ...none, error: error instanceof CryptoError ? error.message : 'Something went wrong.' }
  }
  const tool = api()
  if (!tool) return { ...none, error: 'Encryption is not available in this window.' }
  let result: CryptoResult
  try {
    result = await tool.run(request(state))
  } catch {
    return { ...none, error: 'Something went wrong. Try again.' }
  }
  return result.ok ? { ...none, output: result.output, iv: result.iv ?? '' } : { ...none, error: result.error, soft: result.soft }
}

function buildEncryptPage(): HTMLElement {
  let state = initialState()
  let outcome: Outcome = { output: '', error: '', soft: false, iv: '' }
  let ticket = 0
  let saved: SavedKeyInfo[] = []

  const body = h('div', { class: 'hx-page-body hx-tool-body hx-enc' })
  const output = h('textarea', { class: 'hx-tool-area', id: 'hx-enc-out', readonly: true, spellcheck: 'false', 'aria-label': 'Output' }) as HTMLTextAreaElement
  const status = h('div', { id: 'hx-enc-status', 'aria-live': 'polite' })
  let keyNote = h('div', { id: 'hx-enc-keyinfo' })

  const set = (patch: Partial<State>, redraw = true): void => {
    state = { ...state, ...patch }
    output.dataset.busy = 'true'
    if (redraw) draw()
    else paintKeyInfo()
    later()
  }
  const edit = (patch: Partial<State>): void => set({ ...patch, loaded: '' }, false)

  function paintKeyInfo(): void {
    const info = keyInfo(algOf(state), state)
    keyNote.replaceChildren(
      h('p', { class: 'hx-tool-note hx-enc-hint' }, info.hint),
      ...(info.error ? [h('p', { class: 'hx-tool-bad hx-enc-hint', role: 'alert' }, info.error)] : info.ok ? [h('p', { class: 'hx-tool-ok hx-enc-hint' }, info.ok)] : []))
  }

  function paintOutput(): void {
    output.value = outcome.output
    status.replaceChildren(...(outcome.error
      ? [h('p', { class: `hx-enc-msg ${outcome.soft ? 'hx-tool-warn' : 'hx-tool-bad'}`, role: 'alert' }, outcome.error)]
      : outcome.iv ? [h('p', { class: 'hx-tool-note hx-enc-hint' }, 'IV ', h('span', { class: 'hx-enc-mono', id: 'hx-enc-iv-shown' }, outcome.iv), h('br'), 'Keep it. You need it to decrypt.')] : []))
    paintKeyInfo()
  }

  async function recompute(): Promise<void> {
    const mine = ++ticket
    const next = await compute(state)
    if (mine !== ticket) return
    outcome = next
    paintOutput()
    output.dataset.busy = 'false'
  }
  const later = debounced(() => void recompute())

  const field = (id: string, label: string, value: string, onInput: (value: string) => void, attrs: Record<string, string> = {}): HTMLElement => {
    const input = h('input', { class: 'hx-cell hx-enc-input', id, type: 'text', value, spellcheck: 'false', autocomplete: 'off', ...attrs }) as HTMLInputElement
    input.addEventListener('input', () => onInput(input.value))
    return h('label', { class: 'hx-enc-field' }, h('span', {}, label), input)
  }

  const area = (id: string, label: string, value: string, placeholder: string, onInput: (value: string) => void, extra = ''): HTMLElement => {
    const input = h('textarea', { class: `hx-tool-area ${extra}`, id, spellcheck: 'false', placeholder, 'aria-label': label }) as HTMLTextAreaElement
    input.value = value
    input.addEventListener('input', () => onInput(input.value))
    return input
  }

  const textInput = (id: string, label: string, value: string, onInput: (value: string) => void): HTMLInputElement => {
    const input = h('input', { class: 'hx-cell hx-enc-input hx-enc-mono', id, type: 'text', spellcheck: 'false', autocomplete: 'off', 'aria-label': label }) as HTMLInputElement
    input.value = value
    input.addEventListener('input', () => onInput(input.value))
    return input
  }

  function algMenu(anchor: Element): void {
    const entries: MenuEntry[] = []
    let last = ''
    for (const alg of ALGS) {
      if (alg.group !== last) {
        entries.push({ title: alg.group })
        last = alg.group
      }
      entries.push({ label: alg.name, hint: alg.tag, tick: alg.id === state.alg, id: `hx-enc-alg-${alg.id}`, onSelect: () => set({ alg: alg.id, loaded: '', iterations: alg.kind === 'scrypt' && state.iterations === DEFAULT_ITERATIONS.pbkdf2 ? DEFAULT_ITERATIONS.scrypt : alg.kind === 'pbkdf2' && state.iterations === DEFAULT_ITERATIONS.scrypt ? DEFAULT_ITERATIONS.pbkdf2 : state.iterations }) })
    }
    openMenu(anchor, entries, 270)
  }

  async function savedMenu(anchor: Element): Promise<void> {
    const tool = api()
    saved = tool ? await tool.listKeys().catch(() => []) : []
    const entries: MenuEntry[] = saved.length === 0
      ? [{ title: 'No saved keys yet' }]
      : [...saved.map((item): MenuEntry => ({ label: item.name, tick: state.loaded === item.name, id: `hx-enc-saved-${item.name}`, onSelect: () => void loadSaved(item.name) })), { separator: true }, ...saved.map((item): MenuEntry => ({ label: `Delete ${item.name}…`, tone: 'danger', id: `hx-enc-delete-${item.name}`, onSelect: () => void deleteSaved(item.name) }))]
    openMenu(anchor, entries, 240)
  }

  async function loadSaved(name: string): Promise<void> {
    const data = await api()?.loadKey(name)
    if (!data) return toast(`Couldn't open ${name}. It can only be read on the computer that saved it.`)
    const { alg, ...rest } = data
    set({ ...rest, alg, loaded: name })
    toast(`Loaded ${name}`, 'info')
  }

  async function deleteSaved(name: string): Promise<void> {
    const sure = await confirmDialog({ title: `Delete ${name}?`, body: `The saved key ${name} will be removed from this computer. Anything encrypted with it can only be read if you still have the key somewhere else.`, confirmLabel: `Delete ${name}`, danger: true })
    if (!sure) return
    await api()?.deleteKey(name)
    if (state.loaded === name) set({ loaded: '' })
    toast(`Deleted ${name}`, 'info')
  }

  async function saveKey(): Promise<void> {
    const alg = algOf(state)
    try {
      if (alg.kind === 'rsa') {
        if (!state.publicKey.trim() && !state.privateKey.trim()) throw new CryptoError('Paste or generate a key pair first.')
      } else if (PASS.includes(alg.kind)) {
        if (!state.passphrase) throw new CryptoError('Enter a passphrase first.')
      } else keyBytes(alg, state.key, state.keyFormat)
    } catch (error) {
      return toast(error instanceof Error ? error.message : 'This key cannot be saved.', 'info')
    }
    const tool = api()
    if (!tool) return toast('Saving keys is not available in this window.')
    const names = (await tool.listKeys().catch(() => [])).map((item) => item.name.toLowerCase())
    const name = await promptDialog({ title: 'Save key', label: 'Name', hint: 'The key is encrypted on this machine. It is never sent anywhere or logged.', confirmLabel: 'Save key', validate: (value) => (!value.trim() ? 'Give the key a name.' : value.trim().length > 44 ? 'Use 44 characters or fewer.' : names.includes(value.trim().toLowerCase()) ? 'Use a unique name.' : null) })
    if (!name) return
    const result = await tool.saveKey(name, state.alg, { keyFormat: state.keyFormat, key: state.key, passphrase: state.passphrase, salt: state.salt, iterations: state.iterations, publicKey: state.publicKey, privateKey: state.privateKey })
    if (!result.ok) return toast(result.error)
    set({ loaded: name })
    toast(`Saved ${name}`, 'info')
  }

  async function generate(): Promise<void> {
    const alg = algOf(state)
    if (alg.kind === 'rsa') {
      const pair = await api()?.keyPair()
      if (!pair || !pair.ok) return toast(pair && !pair.ok ? pair.error : 'Key generation is not available in this window.')
      set({ publicKey: pair.publicKey, privateKey: pair.privateKey, loaded: '' })
      return toast('Generated a 2048-bit key pair', 'info')
    }
    const size = alg.kind === 'hmac' || alg.kind === 'fernet' ? 32 : alg.kind === '3des' ? 24 : alg.bits / 8
    const bytes = crypto.getRandomValues(new Uint8Array(size))
    set({ key: alg.kind === 'fernet' ? toB64u(bytes) : state.keyFormat ? toB64(bytes) : toHex(bytes), loaded: '' })
  }

  function switchKeyFormat(format: 0 | 1): void {
    let key = state.key
    try {
      const bytes = keyBytes({ ...algOf(state), kind: 'hmac' }, state.key, state.keyFormat)
      key = format ? toB64(bytes) : toHex(bytes)
    } catch { /* an invalid key stays as typed */ }
    set({ keyFormat: format, key })
  }

  function swap(): void {
    if (!outcome.output || outcome.error) return toast('Nothing to swap yet. Fix the message under the output first.', 'info')
    const keepIv = !state.decrypt && outcome.iv && algOf(state).kind !== 'fernet'
    set({ input: outcome.output, decrypt: !state.decrypt, ...(keepIv ? { ivMode: 1 as const, iv: outcome.iv } : {}) })
  }

  async function copy(): Promise<void> {
    if (!outcome.output) return toast('Nothing to copy yet.', 'info')
    try {
      await navigator.clipboard.writeText(outcome.output)
      toast('Copied the output', 'info')
    } catch {
      toast('Copying was blocked. Select the output and press Ctrl+C.')
    }
  }

  const savedButton = (): HTMLElement[] => [
    h('button', { class: 'hx-drop', type: 'button', id: 'hx-enc-saved', 'aria-haspopup': 'menu', 'aria-expanded': 'false', onClick: (event: Event) => void savedMenu(event.currentTarget as Element) }, h('span', { class: 'hx-drop-label' }, state.loaded || 'Saved keys'), icon(HX.chev)),
    h('button', { class: 'btn', type: 'button', id: 'hx-enc-save', onClick: () => void saveKey() }, icon(HX.key), 'Save key')
  ]

  const heading = (title: string, ...actions: (Node | null)[]): HTMLElement => h('div', { class: 'hx-enc-head' }, h('h3', {}, title), h('span', { class: 'hx-grow' }), ...actions.filter((node): node is Node => node !== null))

  const actions = (...buttons: HTMLElement[]): HTMLElement => h('div', { class: 'hx-enc-actions' }, ...buttons)

  function keySection(alg: CryptoAlg): HTMLElement | null {
    const kind = alg.kind
    keyNote = h('div', { id: 'hx-enc-keyinfo' })
    if (kind === 'rsa') {
      const section = h('div', { class: 'hx-enc-section' },
        heading('Keys'),
        h('div', { class: 'hx-tool-two' },
          h('label', { class: 'hx-enc-field' }, h('span', {}, 'Public key'), area('hx-enc-pub', 'Public key', state.publicKey, '-----BEGIN PUBLIC KEY-----', (value) => edit({ publicKey: value }), 'hx-enc-pem')),
          h('label', { class: 'hx-enc-field' }, h('span', {}, 'Private key'), area('hx-enc-priv', 'Private key', state.privateKey, '-----BEGIN PRIVATE KEY-----', (value) => edit({ privateKey: value }), 'hx-enc-pem'))),
        keyNote,
        actions(h('button', { class: 'btn', type: 'button', id: 'hx-enc-gen', onClick: () => void generate() }, icon(HX.refresh), 'Generate key pair'), ...savedButton()))
      return section
    }
    if (PASS.includes(kind)) {
      const pass = h('input', { class: 'hx-cell hx-enc-input', id: 'hx-enc-pass', type: 'password', autocomplete: 'off', 'aria-label': 'Passphrase' }) as HTMLInputElement
      pass.value = state.passphrase
      pass.addEventListener('input', () => edit({ passphrase: pass.value }))
      return h('div', { class: 'hx-enc-section' },
        heading('Passphrase'),
        pass, keyNote,
        h('div', { class: 'hx-enc-pair hx-enc-derive' },
          field('hx-enc-salt', 'Salt (hex)', state.salt, (value) => edit({ salt: value }), { class: 'hx-cell hx-enc-input hx-enc-mono' }),
          field('hx-enc-iter', kind === 'scrypt' ? 'Cost (N)' : 'Iterations', state.iterations, (value) => edit({ iterations: value }), { type: 'number', min: '1' })),
        actions(h('button', { class: 'btn', type: 'button', id: 'hx-enc-salt-new', onClick: () => set({ salt: randomHex(16), loaded: '' }) }, icon(HX.refresh), 'New salt'), ...savedButton()))
    }
    if (!KEYED.includes(kind)) return null
    const format = kind === 'fernet' ? h('span', { class: 'hx-muted' }, 'Base64url') : h('div', { class: 'hx-enc-format', id: 'hx-enc-keyfmt' },segment([{ id: 'hex', label: 'Hex' }, { id: 'b64', label: 'Base64' }], state.keyFormat ? 'b64' : 'hex', (id) => switchKeyFormat(id === 'b64' ? 1 : 0)))
    return h('div', { class: 'hx-enc-section' },
      heading('Key', format),
      textInput('hx-enc-key', 'Key', state.key, (value) => edit({ key: value })), keyNote,
      actions(h('button', { class: 'btn', type: 'button', id: 'hx-enc-gen', onClick: () => void generate() }, icon(HX.refresh), 'Generate key'), ...savedButton()))
  }

  function ivSection(alg: CryptoAlg): HTMLElement | null {
    const kind = alg.kind
    if (!IV_USE.includes(kind)) return null
    const size = ivLength(kind)
    const hint = state.ivMode ? `${size} bytes · ${size * 2} hex characters` : state.decrypt ? 'Read from the front of the data. Tick Combine below.' : `A fresh random ${size}-byte value for every message.`
    const cell = h('div', { class: 'hx-enc-field' },
      h('div', { class: 'hx-enc-line', id: 'hx-enc-ivmode' }, h('span', {}, 'IV / nonce'), h('span', { class: 'hx-grow' }), segment([{ id: 'auto', label: 'Auto' }, { id: 'custom', label: 'Custom' }], state.ivMode ? 'custom' : 'auto', (id) => set({ ivMode: id === 'custom' ? 1 : 0 }))),
      ...(state.ivMode ? [h('input', { class: 'hx-cell hx-enc-input hx-enc-mono', id: 'hx-enc-iv', type: 'text', spellcheck: 'false', placeholder: `${size * 2} hex characters`, value: state.iv }) as HTMLInputElement] : []),
      h('p', { class: 'hx-tool-note hx-enc-hint' }, hint))
    const ivInput = cell.querySelector<HTMLInputElement>('#hx-enc-iv')
    ivInput?.addEventListener('input', () => set({ iv: ivInput.value }, false))
    return h('div', { class: 'hx-enc-section' },
      cell,
      ...(AAD_USE.includes(kind) ? [field('hx-enc-aad', 'AAD (optional)', state.aad, (value) => set({ aad: value }, false), { placeholder: 'Extra text that must match when decrypting' })] : []),
      h('label', { class: 'hx-enc-line hx-enc-combine', id: 'hx-enc-combine' },hxCheck(state.combine, 'Combine IV + ciphertext + tag', (value) => set({ combine: value })), h('span', {}, 'Combine IV + ciphertext + tag')))
  }

  function formatTabs(): HTMLElement {
    return h('div', { class: 'hx-enc-format', id: 'hx-enc-format' }, segment([{ id: 'b64', label: 'Base64' }, { id: 'hex', label: 'Hex' }], state.outputFormat ? 'hex' : 'b64', (id) => set({ outputFormat: id === 'hex' ? 1 : 0 })))
  }

  function draw(): void {
    const alg = algOf(state)
    const onInput = state.decrypt && !ONE_WAY.includes(alg.kind)
    const showFormat = !NO_FORMAT.includes(alg.kind)
    const input = area('hx-enc-in', 'Input', state.input, state.decrypt ? 'Paste the text to decrypt' : 'Type or paste text', (value) => set({ input: value }, false))
    const pick = h('button', { class: 'hx-drop hx-enc-alg', type: 'button', id: 'hx-enc-alg', 'aria-haspopup': 'menu', 'aria-expanded': 'false', 'aria-label': `Algorithm: ${algLabel(alg)}`, onClick: (event: Event) => algMenu(event.currentTarget as Element) }, h('span', { class: 'hx-drop-label' }, algLabel(alg)), icon(HX.chev))
    const focused = focusMark()
    modeTabs.replaceChildren(segment([{ id: 'encrypt', label: 'Encrypt' }, { id: 'decrypt', label: 'Decrypt' }], state.decrypt ? 'decrypt' : 'encrypt', (id) => set({ decrypt: id === 'decrypt' })))
    const setup = h('div', { class: 'hx-enc-setup' },
      h('div', { class: 'hx-enc-section' }, modeTabs,
        h('div', { class: 'hx-enc-row' }, pick),
        h('span', { class: 'hx-muted hx-enc-use', id: 'hx-enc-use' }, alg.use)),
      ...[keySection(alg), ivSection(alg)].filter((node): node is HTMLElement => node !== null),
      h('p', { class: 'hx-tool-note hx-enc-foot' }, 'Runs locally. Keys are never sent anywhere or logged.'))
    const main = h('div', { class: 'hx-enc-main' },
      h('div', { class: 'hx-enc-io' },
        h('div', { class: 'hx-enc-col' }, heading('Input', onInput && showFormat ? formatTabs() : null), input, h('div')),
        h('div', { class: 'hx-enc-col' }, heading('Output', !onInput && showFormat ? formatTabs() : null,
          h('button', { class: 'btn', type: 'button', id: 'hx-enc-copy', onClick: () => void copy() }, icon(HX.copy), 'Copy'),
          h('button', { class: 'btn', type: 'button', id: 'hx-enc-swap', onClick: swap }, icon(HX.swap), 'Swap')), output, status)))
    body.replaceChildren(h('div', { class: 'hx-enc-work' }, setup, main))
    restoreFocus(focused)
    paintOutput()
  }

  /** draw() rebuilds the controls, so keyboard focus is put back on the matching new one. */
  function focusMark(): { id: string; text: string } | null {
    const active = document.activeElement
    if (!active || !body.contains(active)) return null
    const id = active.closest('[id]')?.id
    return id ? { id, text: active.id ? '' : active.textContent ?? '' } : null
  }

  function restoreFocus(mark: { id: string; text: string } | null): void {
    if (!mark) return
    const owner = body.querySelector<HTMLElement>(`#${CSS.escape(mark.id)}`)
    const target = mark.text ? [...(owner?.querySelectorAll('button') ?? [])].find((node) => node.textContent === mark.text) : owner
    target?.focus()
  }

  const modeTabs = h('div', { class: 'hx-enc-mode', id: 'hx-enc-mode' })
  const page = h('div', { class: 'hx-tool hx-page hx-enc-tool' },
    h('div', { class: 'hx-page-head hx-tool-head' }, h('h2', {}, 'Encrypt & decrypt'), h('span', { class: 'hx-muted hx-tool-sub-note' }, 'Encrypt, decrypt, hash and encode text. Everything runs on this computer.')),
    body)
  draw()
  void recompute()
  return page
}

export const encryptPage = (): HTMLElement => h('div', { class: 'hx-encrypt-page hx-sectioned' }, buildEncryptPage())
