import { h } from '../../dom'
import { installDebugCommands } from '../debug/commands'
import { createConsole, createRunSlot } from '../debug/runPanel'
import { CONSOLE_ID, RUN_SLOTS, slotId } from '../debug/slots'
import { configsForPath, runConfiguration } from '../debug/runApi'
import { setDebugTestHandler } from '../testing/debugTest'
import { registerPanel } from '../panelRegistry'
import { registerTreeAction } from '../treeActionRegistry'
import { registerSideView } from '../sideViewRegistry'

installDebugCommands()

const configFor = (path: string, prefix: string) => configsForPath(path, prefix)[0]
registerTreeAction({
  id: 'debug.run', order: 40,
  appliesTo: (target, ctx) => target.kind === 'file' && configsForPath(target.path, ctx.prefix).length > 0,
  label: () => 'Run',
  run: (target, ctx) => void runConfiguration(configFor(target.path, ctx.prefix).id, 'run')
})
registerTreeAction({
  id: 'debug.debug', order: 41,
  appliesTo: (target, ctx) => target.kind === 'file' && configsForPath(target.path, ctx.prefix).length > 0,
  label: () => 'Debug',
  run: (target, ctx) => void runConfiguration(configFor(target.path, ctx.prefix).id, 'debug')
})

for (let index = 0; index < RUN_SLOTS; index++) registerPanel({ id: slotId(index), order: 10 + index, create: (host) => createRunSlot(index, host) })
registerPanel({ id: CONSOLE_ID, order: 30, create: (host) => createConsole(host) })

registerSideView({
  id: 'debug',
  order: 10,
  create(host) {
    const el = h('div', { class: 'files-debug-view', hidden: true })
    let view: { setActive(on: boolean): void } | null = null
    let loading = false
    let wanted = false
    return {
      id: 'debug',
      label: 'Debug',
      el,
      activate(active) {
        wanted = active
        view?.setActive(active)
        if (!active || view || loading) return
        loading = true
        void import('../debug/debugView').then((module) => {
          view = module.mountDebugView(el, host)
          view.setActive(wanted)
        })
      }
    }
  }
})

setDebugTestHandler(async ({ tests, framework }) => {
  const test = tests[0]
  if (framework === 'vitest' || framework === 'jest') {
    if (!test?.file) return 'This test has no file to debug.'
    if (tests.length !== 1) return 'Debugging runs one test at a time. Pick a single test.'
    return (await runConfiguration('test', 'debug', { test: { framework, file: test.file, name: test.name } })) !== null
  }
  if (framework === 'dotnet') return 'Debugging a .NET test is not supported yet: the test host has to be attached by process id. Run the test project from the Run menu with Debug to step through its code, or use Run to run the test.'
  return 'Debugging a test is supported for vitest and jest files. Other test runners cannot be debugged from here yet.'
})
