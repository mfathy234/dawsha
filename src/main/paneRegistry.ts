import { createHash, randomBytes, timingSafeEqual } from 'node:crypto'
import type { TabAgent } from '../shared/types'

export interface PaneIdentity {
  paneId: string
  ptyId: string
  agent: TabAgent
  cwd: string
}

interface PaneRecord extends PaneIdentity {
  token: string
}

const digest = (value: string): Buffer => createHash('sha256').update(value).digest()

/** Compares two secrets in constant time, whatever their lengths. */
export function sameSecret(expected: string, given: string): boolean {
  return timingSafeEqual(digest(expected), digest(given))
}

const UNKNOWN = randomBytes(32).toString('hex')

/** The secret each live terminal was started with. It stays in main; the terminal's program only sees its own. */
export class PaneRegistry {
  private readonly records = new Map<string, PaneRecord>()

  constructor(private readonly cliPath: string | null = null) {}

  /** Registers a terminal once; a restart of the same terminal keeps its secret. */
  register(identity: PaneIdentity): PaneRecord {
    const known = this.records.get(identity.ptyId)
    const record: PaneRecord = { ...identity, token: known?.token ?? randomBytes(32).toString('hex') }
    this.records.set(identity.ptyId, record)
    return record
  }

  private readonly releaseListeners: Array<(identity: PaneIdentity) => void> = []

  /** Calls `listener` when the last terminal of a pane is released. */
  onRelease(listener: (identity: PaneIdentity) => void): void {
    this.releaseListeners.push(listener)
  }

  release(ptyId: string): void {
    const record = this.records.get(ptyId)
    if (!record) return
    this.records.delete(ptyId)
    if ([...this.records.values()].some((other) => other.paneId === record.paneId)) return
    const { token: _secret, ...identity } = record
    for (const listener of this.releaseListeners) listener(identity)
  }

  /** The variables a terminal starts with so its program can tell it runs in Dawsha. */
  environment(identity: PaneIdentity): Record<string, string> {
    const record = this.register(identity)
    return {
      DAWSHA_ENV: '1',
      DAWSHA_PANE_ID: record.paneId,
      DAWSHA_PANE_TOKEN: record.token,
      ...(this.cliPath ? { DAWSHA_CLI: this.cliPath } : {})
    }
  }

  /** The live terminal this pane id and secret belong to, or null. Every candidate is compared, so timing does not reveal which id exists. */
  authenticate(paneId: unknown, token: unknown): PaneIdentity | null {
    if (typeof paneId !== 'string' || typeof token !== 'string' || paneId === '' || token === '') return null
    let match: PaneRecord | null = null
    for (const record of this.records.values()) {
      const idMatches = record.paneId === paneId
      const tokenMatches = sameSecret(idMatches ? record.token : UNKNOWN, token)
      if (idMatches && tokenMatches) match = record
    }
    if (!match) return null
    const { token: _secret, ...identity } = match
    return identity
  }

  paneIds(): string[] {
    return [...new Set([...this.records.values()].map((record) => record.paneId))]
  }
}
