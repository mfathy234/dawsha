import { describe, expect, it } from 'vitest'
import { parsePermissionDetail } from '../../src/shared/permissionPrompt'
import { PEEK_ORIGIN_LABEL, peekRequest, quickAnswers } from '../../src/shared/peek'

describe('peek state', () => {
  it('opens a drawer from the sidebar, the board and Waiting on you', () => {
    for (const origin of ['sidebar', 'board', 'waiting'] as const) {
      expect(peekRequest('p1', origin, true)).toEqual({ paneId: 'p1', mode: 'drawer', from: PEEK_ORIGIN_LABEL[origin] })
    }
  })

  it('opens a centered sheet only from a Needs you notification', () => {
    expect(peekRequest('p1', 'notification', true)).toEqual({ paneId: 'p1', mode: 'sheet', from: 'a notification' })
  })

  it('does not peek when the setting is off', () => {
    expect(peekRequest('p1', 'sidebar', false)).toBeNull()
    expect(peekRequest('p1', 'notification', false)).toBeNull()
  })
})

describe('quick answers', () => {
  const tail = [
    'Bash command', '  dotnet ef database update --project Billing.Api', '',
    'Do you want to proceed?', '❯ 1. Yes', "  2. Yes, and don't ask again for dotnet commands", '  3. No, and tell Claude what to do differently (esc)'
  ].join('\n')

  it('turns the parsed options into numbered buttons with their kind', () => {
    const answers = quickAnswers(parsePermissionDetail(tail))
    expect(answers.map(a => [a.number, a.kind])).toEqual([[1, 'once'], [2, 'always'], [3, 'deny']])
    expect(answers[0].label).toBe('1 Yes')
    expect(answers[1].label.startsWith('2 Yes, and')).toBe(true)
  })

  it('keeps the whole option text so the button can wrap instead of cutting it off', () => {
    const [, always] = quickAnswers(parsePermissionDetail(tail))
    expect(always.label).toBe("2 Yes, and don't ask again for dotnet commands")
    expect(always.label).not.toContain('…')
    expect(always.title).toContain("don't ask again")
  })

  it('offers nothing when the prompt shows no numbered options', () => {
    expect(quickAnswers(parsePermissionDetail('Allow this? (y/n)'))).toEqual([])
  })
})
