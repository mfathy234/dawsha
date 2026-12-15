import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

const DIRS = 100
const FILES_PER_DIR = 20
const WORDS = ['Orders', 'Controller', 'Service', 'Cache', 'Invoice', 'Total', 'Handler', 'Store']

test('typing in Go to Everything over about 2,000 files stays within a frame', async () => {
  test.setTimeout(300_000)
  const sandbox = createSandbox()
  for (let d = 0; d < DIRS; d++) {
    const dir = join(sandbox.projectFolder, 'src', `module${String(d).padStart(3, '0')}`)
    mkdirSync(dir, { recursive: true })
    for (let f = 0; f < FILES_PER_DIR; f++) writeFileSync(join(dir, `${WORDS[(d + f) % 8]}${WORDS[(d * 3 + f) % 8]}${f}.ts`), `export const value${d}_${f} = ${f}\n`)
  }
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.keyboard.press('Control+t')
    await expect(page.locator('#goto-input')).toBeFocused()
    await expect(page.locator('.goto-row').first()).toBeVisible()
    await page.keyboard.type('/')
    const costs = await page.evaluate(async () => {
      const input = document.getElementById('goto-input') as HTMLInputElement
      const out: number[] = []
      for (const text of ['/o', '/oc', '/OC', '/oCtr', '/ordc', '/invtot', '/zz', '/hand']) {
        input.value = text
        const start = performance.now()
        input.dispatchEvent(new Event('input', { bubbles: true }))
        out.push(performance.now() - start)
        await new Promise((resolve) => setTimeout(resolve, 30))
      }
      return out
    })
    const sorted = [...costs].sort((a, b) => a - b)
    const typical = sorted[Math.floor(sorted.length / 2)]
    console.info(`goto palette keystroke over about 2,000 files: median ${typical.toFixed(1)} ms, worst ${Math.max(...costs).toFixed(1)} ms`)
    expect(typical).toBeLessThan(16)
  } finally {
    await closeApp(app)
  }
})
