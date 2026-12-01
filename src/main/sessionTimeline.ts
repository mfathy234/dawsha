import { writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { BrowserWindow, app, dialog } from 'electron'
import {
  TIMELINE_EXPORT_MAX,
  type TimelineEvent,
  type TimelineExportRequest,
  type TimelineExportResult,
  type TimelineRequest,
  type TimelineResult
} from '../shared/timeline'
import { createLineParser, parseGeminiTimeline } from '../shared/timelineParse'
import { LOG_MAX_BYTES, createSessionLogTail, readLines, readWhole, startOffset, type LogParser } from './sessionLogTail'
import { locateSession } from './transcriptExport'

export const TIMELINE_MAX_BYTES = LOG_MAX_BYTES

function timelineParser(agent: 'claude' | 'codex'): LogParser<TimelineEvent[]> {
  const parser = createLineParser(agent)
  return { feed: (text) => parser.feed(text), snapshot: () => parser.events() }
}

const timelineTail = createSessionLogTail<TimelineEvent[]>({
  lines: timelineParser,
  whole: parseGeminiTimeline,
  empty: [],
  locate: (request) => locateSession({ agent: request.agent, sessionId: request.sessionId, folder: request.folder })
})

/**
 * The session log's events. Claude and Codex logs only grow, so each call parses just the bytes added since
 * the last one; a log that shrank is read again from the start. Calls for one session run one at a time.
 */
export async function sessionTimeline(request: TimelineRequest): Promise<TimelineResult> {
  if (request.agent === 'shell') return { status: 'no-session' }
  const result = await timelineTail({ agent: request.agent, sessionId: request.sessionId, folder: request.folder, version: request.version })
  if (result.status !== 'ok') return result
  return { status: 'ok', events: result.value, version: result.version, truncated: result.truncated }
}

async function choosePath(window: BrowserWindow | null, name: string): Promise<string | null> {
  const override = process.env.DAWSHA_SAVE_PATH
  if (override) return override
  const options = {
    title: 'Export timeline',
    defaultPath: join(app.getPath('documents'), name),
    filters: [{ name: 'Markdown', extensions: ['md'] }]
  }
  const result = window ? await dialog.showSaveDialog(window, options) : await dialog.showSaveDialog(options)
  return result.canceled || !result.filePath ? null : result.filePath
}

export async function exportTimeline(window: BrowserWindow | null, request: TimelineExportRequest): Promise<TimelineExportResult> {
  try {
    if (typeof request?.name !== 'string' || typeof request.text !== 'string') return { status: 'error', message: 'The timeline export request was not valid.' }
    if (Buffer.byteLength(request.text, 'utf8') > TIMELINE_EXPORT_MAX) return { status: 'error', message: 'The timeline is too large to export.' }
    const name = basename(request.name.replace(/\\/g, '/')).replace(/[<>:"|?*\u0000-\u001f]/g, '-') || 'timeline.md'
    const path = await choosePath(window, name)
    if (!path) return { status: 'cancelled' }
    await writeFile(path, request.text, 'utf8')
    return { status: 'saved', path }
  } catch (error) {
    return { status: 'error', message: error instanceof Error ? error.message : 'Could not write the timeline.' }
  }
}

/** Parses a whole log file in one go (the last TIMELINE_MAX_BYTES of a big one), for searching past sessions. */
export async function parseLogFile(agent: 'claude' | 'codex' | 'gemini', path: string, size: number): Promise<TimelineEvent[]> {
  if (agent === 'gemini') return size > TIMELINE_MAX_BYTES ? [] : parseGeminiTimeline(await readWhole(path, size))
  const parser = createLineParser(agent)
  const { offset } = await startOffset(path, size)
  const { text } = await readLines(path, offset, size)
  parser.feed(text)
  return parser.events()
}
