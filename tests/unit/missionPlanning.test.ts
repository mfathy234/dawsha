import { expect, it } from 'vitest'
import { analyze, sourceText, planImpact } from '../../src/shared/missionPlanning'

const repo = { root: '/work', head: 'a'.repeat(40), files: ['src/upload.ts','tests/upload.test.ts','README.md'] }

it('matches repository files, keeps milestones and surfaces questions', () => {
  const draft = analyze('# Storage\n- [ ] Update src/upload.ts\n- [x] Done\n# Docs\n- Document README.md\nWhich format?', [repo])
  expect(draft.questions).toContain('Which format?')
  expect(draft.tasks.map(t => t.milestone)).toEqual(['Storage','Docs'])
  expect(draft.tasks[0].paths).toEqual(['src/upload.ts'])
  expect(draft.tasks[0].tests).toContain('tests/upload.test.ts')
  expect(draft.tasks[1].needs).toEqual(['t1'])
})

it('leaves ambiguous ownership open and treats commands as text', () => {
  const goal = 'Update README.md && echo hello'
  const draft = analyze(goal,[repo,{...repo,root:'/other'}])
  expect(draft.tasks[0].title).toBe(goal)
  expect(draft.tasks[0].paths).toEqual([])
  expect(draft.questions.length).toBeGreaterThan(0)
  expect(draft.tasks[0].tests).not.toContain(goal)
})

it('rejects binary, oversized and likely credential input', () => {
  for (const source of ['a\0b','x'.repeat(100001),'API_KEY=example','-----BEGIN PRIVATE KEY-----','Bearer example-token']) {
    expect(() => sourceText(source)).toThrow()
  }
})

it('ignores lists in code fences and matches filenames with punctuation', () => {
  const draft = analyze('Update `src/upload.ts`.\n~~~\n- echo test\n~~~',[repo])
  expect(draft.tasks).toHaveLength(1)
  expect(draft.tasks[0].paths).toEqual(['src/upload.ts'])
})

it('shows the affected dependency chain and removed tasks on edit', () => {
  const tasks = analyze('# Build\n- Update src/upload.ts\n- Edit README.md\n# Ship\n- Test upload',[repo]).tasks
  const next = structuredClone(tasks)
  next[0].minutes++
  const base = {tasks,constraints:'A',bases:{'/work':'a'}}
  expect(planImpact(base,{...base,tasks:next})).toEqual(['t1','t3'])
  expect(planImpact(base,{...base,tasks:next.slice(1)})).toEqual(['t1','t3'])
  expect(planImpact(base,base)).toEqual([])
  expect(planImpact(base,{...base,constraints:'B'})).toEqual(['t1','t2','t3'])
  expect(planImpact(base,{...base,bases:{'/work':'b'}})).toEqual(['t1','t2','t3'])
})

it('does not suggest broad file ownership when a reference is ambiguous', () => {
  const task = analyze('Update upload',[repo]).tasks[0]
  expect(task.paths).toEqual(['src/upload.ts'])
  expect(task.tests).toEqual(['tests/upload.test.ts'])
})
