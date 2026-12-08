import { describe, expect, it } from 'vitest'
import { cleanSessionEnv } from '../../src/main/sessionEnv'

describe('cleanSessionEnv', () => {
  it('drops the markers a parent Claude Code session sets, so a new session saves its transcript', () => {
    const env = cleanSessionEnv({
      PATH: 'C:\\bin',
      CLAUDE_CODE_CHILD_SESSION: '1',
      CLAUDE_CODE_SESSION_ID: 'ee0f',
      CLAUDE_CODE_MESSAGING_SOCKET: '\\\\.\\pipe\\x',
      CLAUDE_CODE_MESSAGING_TOKEN: 'secret',
      CLAUDE_CODE_CHILD_NOTES_DIR: 'C:\\tmp',
      CLAUDE_CODE_SESSION_ATTENDED: '1',
      CLAUDE_CODE_ENTRYPOINT: 'cli',
      CLAUDE_CODE_EXECPATH: 'C:\\claude.exe',
      CLAUDECODE: '1',
      CLAUDE_PID: '4242',
      ELECTRON_RUN_AS_NODE: '1'
    })
    expect(env).toEqual({ PATH: 'C:\\bin' })
  })

  it('never passes one pane\'s Dawsha secret on to a terminal Dawsha starts', () => {
    const env = cleanSessionEnv({ DAWSHA_ENV: '1', DAWSHA_PANE_ID: 'p', DAWSHA_PANE_TOKEN: 'secret', DAWSHA_CLI: 'x', DAWSHA_PIPE: 'keep' })
    expect(env).toEqual({ DAWSHA_PIPE: 'keep' })
  })

  it('keeps the feature switches a person sets on purpose, and skips unset values', () => {
    const env = cleanSessionEnv({ CLAUDE_CODE_ENABLE_TASKS: '1', CLAUDE_CODE_ENABLE_TODO_TOOLS: '1', ANTHROPIC_MODEL: 'x', EMPTY: undefined })
    expect(env).toEqual({ CLAUDE_CODE_ENABLE_TASKS: '1', CLAUDE_CODE_ENABLE_TODO_TOOLS: '1', ANTHROPIC_MODEL: 'x' })
  })

  it('matches names without regard to case, as Windows does', () => {
    expect(cleanSessionEnv({ claude_code_child_session: '1', Path: 'p' })).toEqual({ Path: 'p' })
  })
})
