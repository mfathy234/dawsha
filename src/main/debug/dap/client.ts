import { encodeMessage, FrameParser } from './framing'

export interface Transport {
  send(data: Buffer): void
  onData(listener: (chunk: Buffer) => void): void
  onClose(listener: (error?: Error) => void): void
  close(): void | Promise<void>
}

export interface DapEvent { event: string; body: Record<string, any> }

type ReverseHandler = (args: Record<string, any>) => Promise<Record<string, unknown> | void> | Record<string, unknown> | void

interface Pending { resolve(body: any): void; reject(error: Error): void; timer: ReturnType<typeof setTimeout>; command: string }

export const REQUEST_TIMEOUT_MS = 30_000

/** One DAP connection: numbers requests, matches responses, and hands events and reverse requests to the session. */
export class DapClient {
  private seq = 1
  private closed = false
  private readonly pending = new Map<number, Pending>()
  private readonly events: Array<(event: DapEvent) => void> = []
  private readonly closers: Array<(error?: Error) => void> = []
  private readonly reverse = new Map<string, ReverseHandler>()

  constructor(private readonly transport: Transport, private readonly timeoutMs = REQUEST_TIMEOUT_MS) {
    const parser = new FrameParser((message) => this.receive(message as Record<string, any>), (error) => this.shut(error))
    transport.onData((chunk) => parser.push(chunk))
    transport.onClose((error) => this.shut(error))
  }

  get isClosed(): boolean { return this.closed }

  onEvent(listener: (event: DapEvent) => void): void { this.events.push(listener) }
  onClose(listener: (error?: Error) => void): void { this.closers.push(listener) }
  onReverse(command: string, handler: ReverseHandler): void { this.reverse.set(command, handler) }

  request<T = Record<string, any>>(command: string, args?: unknown, timeoutMs = this.timeoutMs): Promise<T> {
    if (this.closed) return Promise.reject(new Error('The debug adapter is not running.'))
    const seq = this.seq++
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(seq)
        reject(new Error(`The debug adapter did not answer ${command} in ${Math.round(timeoutMs / 1000)} seconds.`))
      }, timeoutMs)
      timer.unref?.()
      this.pending.set(seq, { resolve, reject, timer, command })
      this.transport.send(encodeMessage({ seq, type: 'request', command, ...(args === undefined ? {} : { arguments: args }) }))
    })
  }

  close(): Promise<void> {
    this.shut()
    return Promise.resolve(this.transport.close())
  }

  private shut(error?: Error): void {
    if (this.closed) return
    this.closed = true
    for (const [seq, entry] of this.pending) {
      clearTimeout(entry.timer)
      entry.reject(error ?? new Error('The debug adapter stopped.'))
      this.pending.delete(seq)
    }
    for (const listener of this.closers) listener(error)
  }

  private receive(message: Record<string, any>): void {
    if (message.type === 'response') {
      const entry = this.pending.get(message.request_seq)
      if (!entry) return
      this.pending.delete(message.request_seq)
      clearTimeout(entry.timer)
      if (message.success) entry.resolve(message.body ?? {})
      else entry.reject(new Error(String(message.message ?? `${entry.command} failed.`)))
    } else if (message.type === 'event') {
      for (const listener of this.events) listener({ event: String(message.event), body: message.body ?? {} })
    } else if (message.type === 'request') void this.answer(message)
  }

  private async answer(request: Record<string, any>): Promise<void> {
    const reply = (success: boolean, body: unknown, text?: string): void => {
      if (this.closed) return
      this.transport.send(encodeMessage({ seq: this.seq++, type: 'response', request_seq: request.seq, command: request.command, success, ...(text ? { message: text } : {}), body }))
    }
    const handler = this.reverse.get(request.command)
    if (!handler) return reply(false, {}, `${request.command} is not supported.`)
    try { reply(true, (await handler(request.arguments ?? {})) ?? {}) } catch (error) { reply(false, {}, (error as Error).message) }
  }
}
