import { describe, expect, it } from 'vitest'
import { groupWorkItems, workStage, workTypeLabel } from '../../src/shared/workBoard'

const item = (id: number, state: string) => ({ id, title: `#${id}`, state, description: '', criteria: '' })

describe('workStage', () => {
  it('maps Azure DevOps and GitHub states onto three stages', () => {
    expect(workStage('Active')).toBe('doing')
    expect(workStage('In Progress')).toBe('doing')
    expect(workStage('Committed')).toBe('doing')
    expect(workStage('New')).toBe('todo')
    expect(workStage('To Do')).toBe('todo')
    expect(workStage('Open')).toBe('todo')
    expect(workStage('Resolved')).toBe('review')
    expect(workStage('Something custom')).toBe('todo')
  })
})

describe('groupWorkItems', () => {
  it('keeps the order within each stage', () => {
    const groups = groupWorkItems([item(1, 'New'), item(2, 'Active'), item(3, 'New'), item(4, 'Resolved')])
    expect(groups.todo.map(entry => entry.id)).toEqual([1, 3])
    expect(groups.doing.map(entry => entry.id)).toEqual([2])
    expect(groups.review.map(entry => entry.id)).toEqual([4])
  })
})

describe('workTypeLabel', () => {
  it('names the type', () => {
    expect(workTypeLabel('User Story')).toBe('User Story')
    expect(workTypeLabel('Task')).toBe('Task')
    expect(workTypeLabel('Issue')).toBe('Issue')
    expect(workTypeLabel(undefined)).toBe('Item')
  })
})
