import type { ChatReadResult } from '../../shared/chatLog'
import type { TabAgent } from '../../shared/types'
import { CHAT_TEXT } from '../../shared/chatStrings'
import { AgyChatReader } from './agyReader'
import { CodexChatReader } from './codexReader'
import { ClaudeChatReader } from './claudeReader'
import { unrecognised, type ChatLineReader } from './reader'
import type { ImageEntry } from './imageTable'
import { LogTail } from './tail'

function createReader(agent: TabAgent, folder?: string): ChatLineReader {
  if (agent === 'agy') return new AgyChatReader(folder)
  return agent === 'codex' ? new CodexChatReader(folder) : new ClaudeChatReader(folder)
}

/** The state of one session's log: the file position and what has been read from it. */
export class ChatSession {
  private reader: ChatLineReader
  private readonly tail: LogTail
  private counter = 0

  constructor(private readonly agent: TabAgent, maxBytes?: number, private readonly folder?: string) {
    this.reader = createReader(agent, folder)
    this.tail = new LogTail(maxBytes)
  }

  get version(): string {
    return `${this.counter}`
  }

  /** Reads what the file gained; true when the thread changed. */
  async refresh(path: string): Promise<boolean> {
    const read = await this.tail.read(path)
    if (read.reset) this.reader = createReader(this.agent, this.folder)
    if (read.text !== '') this.reader.feed(read.text)
    const changed = read.reset || read.text !== ''
    if (changed) this.counter += 1
    return changed
  }

  /** A picture this session's reader produced, or undefined when the id is not one of its own. */
  image(id: string): ImageEntry | undefined {
    return this.reader.image(id)
  }

  result(): ChatReadResult {
    if (unrecognised(this.reader.stats)) {
      return { status: 'failed', reason: CHAT_TEXT.failedFormat }
    }
    return { status: 'ok', items: this.reader.items(), version: this.version, earlier: this.reader.earlier, background: this.reader.background() }
  }
}
