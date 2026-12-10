import type { HttpRequest } from '../../shared/http/types'
import type { WsEvent } from '../../shared/http/api'
import { h } from '../dom'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { httpUi } from './httpState'
import { hxPrimary } from './ui'
import { appendWsLog } from './wsLog'

interface Socket {
  connectionId: string | null
  open: boolean
  log: WsEvent[]
}

const sockets = new Map<string, Socket>()
let logEl: HTMLElement | null = null
let logFor: string | null = null
let subscribed = false

const socketOf = (requestId: string): Socket => sockets.get(requestId) ?? { connectionId: null, open: false, log: [] }

function lineFor(event: WsEvent): HTMLElement {
  const arrow = event.kind === 'message-out' ? '↑' : event.kind === 'message-in' ? '↓' : '•'
  const color = event.kind === 'message-out' ? 'var(--hx-blue)' : event.kind === 'error' ? 'var(--danger)' : 'var(--hx-green)'
  const time = new Date(event.at).toLocaleTimeString([], { hour12: false })
  return h('div', {}, h('span', { style: `color:${color}` }, arrow), ' ', h('span', { class: 'hx-muted' }, time), ' ', event.text)
}

function drawLog(): void {
  if (!logEl || !logFor) return
  logEl.replaceChildren(...socketOf(logFor).log.map(lineFor))
  logEl.scrollTop = logEl.scrollHeight
}

function listen(): void {
  if (subscribed) return
  subscribed = true
  http().onWsEvent((event) => {
    for (const [requestId, socket] of sockets) {
      if (socket.connectionId !== event.connectionId) continue
      const open = event.kind === 'open' ? true : event.kind === 'close' || event.kind === 'error' ? false : socket.open
      sockets.set(requestId, { ...socket, open, log: appendWsLog(socket.log, event) })
      if (open !== socket.open) httpUi.set({}, 'request')
      else drawLog()
    }
  })
}

async function toggle(request: HttpRequest): Promise<void> {
  const socket = socketOf(request.id)
  try {
    if (socket.connectionId && socket.open) return void (await http().wsClose(socket.connectionId))
    const connectionId = await http().wsConnect(httpUi.state.projectDir, request, httpUi.state.workspace?.activeEnvironmentId ?? null)
    sockets.set(request.id, { connectionId, open: false, log: [] })
    drawLog()
  } catch (error) {
    toast(`${socket.open ? 'Disconnect' : 'Connect'} failed: ${error instanceof Error ? error.message : String(error)}`, 'error')
  }
}

export async function closeSocket(requestId: string): Promise<void> {
  const socket = sockets.get(requestId)
  sockets.delete(requestId)
  if (socket?.connectionId) await http().wsClose(socket.connectionId).catch(() => undefined)
}

export function websocketPane(request: HttpRequest): HTMLElement {
  listen()
  const socket = socketOf(request.id)
  const input = h('input', { class: 'hx-cell hx-mono', type: 'text', placeholder: 'Message to send', 'aria-label': 'Message', spellcheck: 'false', disabled: !socket.open })
  const send = (): void => {
    if (!socket.connectionId || input.value === '') return
    void http().wsSend(socket.connectionId, input.value)
    input.value = ''
  }
  input.addEventListener('keydown', (event) => { if (event.key === 'Enter') send() })
  logEl = h('div', { class: 'hx-ws-log', 'aria-label': 'Messages', role: 'log' })
  logFor = request.id
  drawLog()
  return h(
    'div',
    { style: 'display:flex;flex-direction:column;flex:1;min-height:0' },
    h('div', { class: 'hx-tabs', style: 'padding-bottom:6px' }, h('span', { class: 'hx-tab on' }, 'Messages'), h('span', { class: 'hx-grow' }), h('span', { style: `color:${socket.open ? 'var(--hx-green)' : 'var(--text-3)'};font-size:12px` }, socket.open ? 'Connected' : 'Disconnected'), h('button', { class: 'hx-btn small', type: 'button', style: 'margin-inline-start:8px', onClick: () => void toggle(request) }, socket.open ? 'Disconnect' : 'Connect')),
    logEl,
    h('div', { class: 'hx-ws-send' }, h('div', { class: 'hx-url' }, input), hxPrimary(['Send'], send, { disabled: !socket.open }))
  )
}
