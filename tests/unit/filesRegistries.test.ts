import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { createPanels, registerPanel, registeredPanelIds, type PanelHost } from '../../src/renderer/files/panelRegistry'
import { createSideViews, registerSideView, type SideViewHost } from '../../src/renderer/files/sideViewRegistry'

const root = join(__dirname, '..', '..', 'src', 'renderer')
const read = (path: string): string => readFileSync(join(root, path), 'utf8')

const panelHost: PanelHost = { folder: () => null, open: () => undefined, send: () => undefined, sessions: () => [], sendElement: () => false, editor: () => null, activePath: () => null }
const sideHost: SideViewHost = { folder: () => null, prefix: () => '', activePath: () => null, openAt: () => undefined, say: () => undefined, editor: () => null, activeDoc: () => null }

describe('panel registry', () => {
  it('creates tabs in order and lets a feature replace its own registration', () => {
    const made: string[] = []
    const extra = (id: string) => ({ id, label: id, el: {} as HTMLElement, activate: () => undefined })
    registerPanel({ id: 'zz-late', order: 900, create: () => (made.push('late'), extra('zz-late')) })
    registerPanel({ id: 'zz-early', order: 800, create: () => (made.push('early'), extra('zz-early')) })
    registerPanel({ id: 'zz-early', order: 801, create: () => (made.push('early2'), extra('zz-early')) })
    const panels = createPanels(panelHost).filter((panel) => panel.id.startsWith('zz-'))
    expect(panels.map((panel) => panel.id)).toEqual(['zz-early', 'zz-late'])
    expect(made).toEqual(['early2', 'late'])
    expect(registeredPanelIds().filter((id) => id.startsWith('zz-'))).toEqual(['zz-early', 'zz-late'])
  })
})

describe('side view registry', () => {
  it('creates views in order', () => {
    const view = (id: string) => ({ id, label: id, el: {} as HTMLElement, activate: () => undefined })
    registerSideView({ id: 'zz-b', order: 20, create: () => view('zz-b') })
    registerSideView({ id: 'zz-a', order: 10, create: () => view('zz-a') })
    expect(createSideViews(sideHost).map((entry) => entry.id)).toEqual(['zz-a', 'zz-b'])
  })
})

describe('the sealed editor interface', () => {
  it('names no editor library and exposes neither a view nor an extension', () => {
    const api = read('files/editorApi.ts')
    expect(api).not.toMatch(/@codemirror|monaco/i)
    expect(api).not.toMatch(/\bview\s*:/)
    expect(api).not.toMatch(/\bExtension\b/)
  })

  it('keeps the Files shell and its controllers under 800 lines', () => {
    const files = ['components/filesView.ts', 'files/filesTabs.ts', 'files/filesReview.ts', 'files/filesMenus.ts', 'files/filesFileActions.ts', 'files/filesStatus.ts', 'files/filesStage.ts', 'files/filesInspector.ts', 'files/filesTreeHost.ts', 'files/editor.ts', 'files/fileDoc.ts']
    for (const file of files) expect(read(file).split('\n').length, file).toBeLessThan(800)
  })

  it('keeps callers of the editor off the editor library', () => {
    for (const file of ['files/navigation.ts', 'files/codeTools.ts', 'files/askFlow.ts', 'files/fileDoc.ts', 'components/filesView.ts', 'files/filesReview.ts', 'files/filesTabs.ts']) {
      expect(read(file), file).not.toMatch(/@codemirror|editor\.view\./)
    }
  })
})
