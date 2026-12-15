import type { CodeNavKind, LanguageServerState } from '../../shared/codeNav'
import type { ServerLocation } from './locations'
import type { ExtrasPosition, ServerCall, ServerFileEdits, ServerHover } from './protocolExtras'

export interface QueryPosition { kind: CodeNavKind; line: number; column: number }

export interface NavigationClient {
  state: LanguageServerState
  query(file: string, text: string, position: QueryPosition): Promise<ServerLocation[]>
  /** False while a first project load is still running; answers would time out until then. Absent when the server needs no warm-up. */
  warmed?: boolean
  /** Loads the project containing the file, with a long limit. Resolves when the load ended, whatever its outcome. */
  warmUp?(file: string, text: string): Promise<void>
  hover?(file: string, text: string, position: ExtrasPosition): Promise<ServerHover>
  rename?(file: string, text: string, position: ExtrasPosition, newName: string): Promise<ServerFileEdits[]>
  calls?(file: string, text: string, position: ExtrasPosition, direction: 'incoming' | 'outgoing'): Promise<ServerCall[]>
  /** Asks the language host to restart the server; the host keeps the open documents. */
  restart?(path: string): Promise<void>
  /** Detaches this client; the host process keeps serving the editor. */
  stop(): void
}
