import { beforeEach, describe, expect, it, vi } from 'vitest'
import { chatDiagramKind, diagramCacheKey, drawableDiagram } from '../../src/shared/chatDiagram'
import { parseMarkdown } from '../../src/shared/chatMarkdown'
import { CHAT_TEXT } from '../../src/shared/chatStrings'
import { describeFailure, drawDiagram, drawnAlready, forgetDrawnDiagrams } from '../../src/renderer/chat/diagramCache'

const codeBlocks = (source: string) => parseMarkdown(source).filter((block) => block.type === 'code')

describe('diagram fence detection', () => {
  it('knows the tags that mean a diagram, whole and without regard to case', () => {
    expect(chatDiagramKind('mermaid')).toBe('mermaid')
    expect(chatDiagramKind('Mermaid')).toBe('mermaid')
    for (const tag of ['plantuml', 'puml', 'uml', 'PlantUML']) expect(chatDiagramKind(tag)).toBe('plantuml')
    for (const tag of ['', 'ts', 'mermaid2', 'mermaidjs', 'text']) expect(chatDiagramKind(tag)).toBeNull()
  })

  it('draws a complete block and shows the code of an unclosed one', () => {
    const [done] = codeBlocks('```mermaid\nflowchart TD\n  A --> B\n```')
    expect(done).toMatchObject({ type: 'code', lang: 'mermaid' })
    expect(drawableDiagram(done as never)).toBe('mermaid')
    const [open] = codeBlocks('Here:\n\n```mermaid\nflowchart TD\n  A --> B')
    expect(drawableDiagram(open as never)).toBeNull()
  })

  it('does not draw an empty block or ordinary code', () => {
    expect(drawableDiagram({ lang: 'mermaid', text: '  \n' })).toBeNull()
    expect(drawableDiagram({ lang: 'ts', text: 'const a = 1' })).toBeNull()
  })

  it('finds a block that sits after a list item and each of several blocks', () => {
    const blocks = codeBlocks('1. Draw it\n\n   ```puml\n   @startuml\n   A -> B\n   @enduml\n   ```\n2. Then this\n\n```mermaid\nsequenceDiagram\n  A->>B: hi\n```')
    expect(blocks.map((block) => block.type === 'code' && drawableDiagram(block))).toEqual(['plantuml', 'mermaid'])
  })
})

describe('the drawing cache', () => {
  beforeEach(forgetDrawnDiagrams)

  it('draws one diagram once however often it is asked for, even at the same time', async () => {
    const paint = vi.fn(async () => ({ ok: true as const, svg: '<svg/>' }))
    const [first, second] = await Promise.all([drawDiagram('mermaid', true, 'graph TD; A-->B', paint), drawDiagram('mermaid', true, 'graph TD; A-->B', paint)])
    await drawDiagram('mermaid', true, 'graph TD; A-->B', paint)
    expect(paint).toHaveBeenCalledTimes(1)
    expect(first).toEqual({ ok: true, svg: '<svg/>' })
    expect(second).toEqual(first)
    expect(drawnAlready('mermaid', true, 'graph TD; A-->B')).toEqual(first)
  })

  it('keeps the theme and the kind apart', async () => {
    const paint = vi.fn(async () => ({ ok: true as const, svg: '<svg/>' }))
    await drawDiagram('mermaid', true, 'x', paint)
    await drawDiagram('mermaid', false, 'x', paint)
    await drawDiagram('plantuml', true, 'x', paint)
    expect(paint).toHaveBeenCalledTimes(3)
    expect(new Set([diagramCacheKey('mermaid', true, 'x'), diagramCacheKey('mermaid', false, 'x'), diagramCacheKey('plantuml', true, 'x')]).size).toBe(3)
  })

  it('turns a throw into an error result and does not retry a broken block on every update', async () => {
    const paint = vi.fn(async () => { throw new Error('Parse error on line 2') })
    const result = await drawDiagram('mermaid', true, 'bad', paint)
    expect(result).toEqual({ ok: false, error: 'Parse error on line 2' })
    await drawDiagram('mermaid', true, 'bad', paint)
    expect(paint).toHaveBeenCalledTimes(1)
    expect(describeFailure(result as never)).toBe(CHAT_TEXT.diagramFailed('Parse error on line 2'))
  })

  it('keeps one line of a long error and gives PlantUML its Java and jar hints', async () => {
    expect(describeFailure({ ok: false, error: 'first\nsecond' })).toBe(CHAT_TEXT.diagramFailed('first'))
    expect(describeFailure({ ok: false, error: 'x', reason: 'java' })).toBe(CHAT_TEXT.diagramNoJava)
    expect(describeFailure({ ok: false, error: 'x', reason: 'jar' })).toBe(CHAT_TEXT.diagramNoJar)
    const paint = vi.fn(async () => ({ ok: false as const, error: 'Install Java to see this diagram', reason: 'java' as const }))
    expect(await drawDiagram('plantuml', false, '@startuml', paint)).toMatchObject({ ok: false, reason: 'java' })
  })

  it('does not remember a drawing that a newer one replaced', async () => {
    const paint = vi.fn(async () => ({ ok: false as const, error: 'A newer diagram is waiting', reason: 'superseded' as const }))
    await drawDiagram('plantuml', false, 'a', paint)
    expect(drawnAlready('plantuml', false, 'a')).toBeUndefined()
  })
})
