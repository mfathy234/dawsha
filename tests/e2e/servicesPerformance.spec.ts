import { spawn, type ChildProcess } from 'node:child_process'
import { createServer } from 'node:net'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

async function freePort(): Promise<number> {
  for (let attempt = 0; attempt < 50; attempt++) {
    const port = 20000 + Math.floor(Math.random() * 20000)
    const free = await new Promise<boolean>((resolve) => {
      const server = createServer()
      server.once('error', () => resolve(false))
      server.listen(port, '127.0.0.1', () => server.close(() => resolve(true)))
    })
    if (free) return port
  }
  throw new Error('No free port found')
}

test('Performance draws live CPU and memory graphs for a running service and stops with the tab', async () => {
  const port = await freePort()
  const server: ChildProcess = spawn(process.execPath, ['-e', `require('http').createServer((q,s)=>s.end('ok')).listen(${port},'127.0.0.1');setInterval(()=>{let x=0;for(let i=0;i<3e6;i++)x+=i},50)`], { stdio: 'ignore', windowsHide: true })
  const { app, page } = await launchApp(createSandbox())
  try {
    await page.locator('#services-button').click()
    await page.locator('.services-view .svc-tabs').getByRole('button', { name: 'Performance', exact: true }).click()
    const item = page.locator('.svc-mon-item', { hasText: `:${port}` })
    await expect(item).toBeVisible({ timeout: 20_000 })
    await item.click()
    await expect(page.locator('.svc-mon-head h3')).toContainText(`:${port}`)

    const memory = page.locator('.svc-graph[data-graph=memory]')
    const cpu = page.locator('.svc-graph[data-graph=cpu]')
    const points = (graph: typeof memory) => graph.locator('polyline').getAttribute('points').then((value) => (value ?? '').split(' ').filter(Boolean).length)
    await expect.poll(() => points(memory), { timeout: 30_000 }).toBeGreaterThan(2)
    await expect.poll(() => points(cpu), { timeout: 30_000 }).toBeGreaterThan(2)
    await expect(memory.locator('strong')).toContainText(/\d+\s*MB/)
    await expect(page.locator('.svc-mon-live')).toContainText('Live · 2s interval')

    await expect(async () => {
      await page.getByRole('button', { name: 'Time range' }).click()
      await page.getByRole('option', { name: 'Last 5 minutes' }).click({ timeout: 2000 })
    }).toPass({ timeout: 20_000 })
    await expect(memory.locator('.svc-axis')).toContainText('5m')

    await page.getByRole('button', { name: 'Pause' }).click()
    await expect(page.locator('.svc-mon-live')).toContainText('Paused')
    const frozen = await points(memory)
    await page.waitForTimeout(4500)
    expect(await points(memory)).toBe(frozen)
    await page.getByRole('button', { name: 'Resume' }).click()
    await expect.poll(() => points(memory), { timeout: 15_000 }).toBeGreaterThan(frozen)

    await page.getByLabel('Filter services').fill('no-such-service')
    await expect(page.getByText('No services found.')).toBeVisible()
  } finally {
    server.kill()
    await closeApp(app)
  }
})

test('the Performance tab fits a 1024 by 728 window', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#services-button').click()
    await page.locator('.services-view .svc-tabs').getByRole('button', { name: 'Performance', exact: true }).click()
    const overflow = await page.locator('.services-view').evaluate((el) => el.scrollWidth - el.clientWidth)
    expect(overflow).toBeLessThanOrEqual(1)
  } finally { await closeApp(app) }
})
