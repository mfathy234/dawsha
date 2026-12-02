import { describe, expect, it } from 'vitest'
import { OUTCOME_LABEL, diffStats, fileOutcome, outcomeText } from '../../src/shared/changeOutcome'

const STARTED = Date.UTC(2026, 11, 2, 9, 30)
const clock = (at: number): string => new Date(at).toISOString().slice(11, 16)
const edited = 'diff --git a/src/a.ts b/src/a.ts\nindex 1..2 100644\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1 +1,2 @@\n-one\n+uno\n+dos\n'
const created = 'diff --git a/n.ts b/n.ts\nnew file mode 100644\n--- /dev/null\n+++ b/n.ts\n@@ -0,0 +1 @@\n+fresh\n'
const deleted = 'diff --git a/old.ts b/old.ts\ndeleted file mode 100644\n--- a/old.ts\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-one\n-two\n'

describe('fileOutcome', () => {
  it('reads a committed change, a creation and a deletion from the diff since the start', () => {
    expect(fileOutcome({ path: 'src/a.ts', diff: edited, exists: true, startedAt: STARTED })).toMatchObject({ state: 'committed', added: 2, removed: 1 })
    expect(fileOutcome({ path: 'n.ts', diff: created, exists: true, startedAt: STARTED })).toMatchObject({ state: 'created', added: 1, removed: 0 })
    expect(fileOutcome({ path: 'old.ts', diff: deleted, exists: false, startedAt: STARTED })).toMatchObject({ state: 'deleted', added: 0, removed: 2 })
  })

  it('tells a file put back from one that is gone', () => {
    expect(fileOutcome({ path: 'a.md', diff: '', exists: true, startedAt: STARTED }).state).toBe('same')
    expect(fileOutcome({ path: 'tmp.txt', diff: '', exists: false, startedAt: STARTED }).state).toBe('gone')
  })

  it('says the change came before this tab opened when the chat last touched the file earlier', () => {
    const earlier = fileOutcome({ path: 'src/a.ts', diff: '', exists: true, startedAt: STARTED, editedAt: STARTED - 3_600_000 })
    expect(earlier.state).toBe('earlier')
    expect(outcomeText(earlier, clock)).toBe('The chat changed a.ts before this tab opened at 09:30. Nothing in it changed since and nothing is left uncommitted, so that work is committed or was undone.')
    // Touched after the tab opened: an empty diff really means it is back as it was.
    expect(fileOutcome({ path: 'src/a.ts', diff: '', exists: true, startedAt: STARTED, editedAt: STARTED + 1000 }).state).toBe('same')
  })

  it('claims nothing about the start when there is none to compare with', () => {
    const same = fileOutcome({ path: 'a.md', diff: null, exists: true, startedAt: null, editedAt: 1 })
    expect(same.state).toBe('same')
    expect(outcomeText(same, clock)).toBe('a.md has no uncommitted changes.')
    expect(outcomeText(fileOutcome({ path: 'x/t.txt', diff: null, exists: false, startedAt: null }), clock)).toBe('t.txt no longer exists and has no uncommitted changes.')
  })

  it('words every state with the start time', () => {
    const text = (path: string, diff: string, exists: boolean): string => outcomeText(fileOutcome({ path, diff, exists, startedAt: STARTED }), clock)
    expect(text('src/a.ts', edited, true)).toBe('Nothing in a.ts is left uncommitted. This is everything that changed in it since 09:30, committed work included.')
    expect(text('n.ts', created, true)).toBe('n.ts was created and committed since 09:30.')
    expect(text('old.ts', deleted, false)).toBe('old.ts was deleted and the deletion is committed. This is what it held at 09:30.')
    expect(text('a.md', '', true)).toBe('a.md is back as it was at 09:30.')
    expect(text('tmp.txt', '', false)).toBe('tmp.txt no longer exists, and git did not hold it at 09:30.')
    expect(Object.keys(OUTCOME_LABEL).sort()).toEqual(['committed', 'created', 'deleted', 'earlier', 'gone', 'same'])
  })
})

describe('diffStats', () => {
  it('counts lines, not the file headers', () => {
    expect(diffStats(edited)).toEqual({ added: 2, removed: 1 })
    expect(diffStats('')).toEqual({ added: 0, removed: 0 })
  })
})
