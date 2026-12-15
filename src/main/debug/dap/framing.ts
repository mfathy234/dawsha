const HEADER_END = Buffer.from('\r\n\r\n')

export function encodeMessage(message: unknown): Buffer {
  const body = Buffer.from(JSON.stringify(message), 'utf8')
  return Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'ascii'), body])
}

/** Splits a byte stream into DAP messages: `Content-Length: n`, a blank line, then n bytes of JSON. */
export class FrameParser {
  private buffer: Buffer = Buffer.alloc(0)
  constructor(private readonly onMessage: (message: unknown) => void, private readonly onError: (error: Error) => void, private readonly maxBytes = 64 * 1024 * 1024) {}

  push(chunk: Buffer): void {
    this.buffer = this.buffer.length ? Buffer.concat([this.buffer, chunk]) : chunk
    for (;;) {
      const end = this.buffer.indexOf(HEADER_END)
      if (end < 0) return
      const header = this.buffer.subarray(0, end).toString('ascii')
      const length = /content-length:\s*(\d+)/i.exec(header)?.[1]
      if (!length || Number(length) > this.maxBytes) {
        this.buffer = Buffer.alloc(0)
        this.onError(new Error('The debug adapter sent a malformed message.'))
        return
      }
      const size = Number(length)
      const start = end + HEADER_END.length
      if (this.buffer.length < start + size) return
      const body = this.buffer.subarray(start, start + size).toString('utf8')
      this.buffer = this.buffer.subarray(start + size)
      try { this.onMessage(JSON.parse(body)) } catch { this.onError(new Error('The debug adapter sent a message that is not JSON.')) }
    }
  }
}
