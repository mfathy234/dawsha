import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp, openSettings } from './helpers'

test('the companion dresses up from Settings, watches the cursor without walking after it and turns off from its own menu', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    const pet = page.locator('#companion')
    await expect(pet).toBeHidden()

    await openSettings(page, 'appearance')
    await page.locator('#companion-toggle').check()
    await expect(pet).toBeVisible()
    await expect(pet).toHaveAttribute('data-mood', /idle|sleeping/)
    await page.locator('#companion-accessory [data-value="cap"]').click()
    await expect(page.locator('.companion-acc svg')).toHaveAttribute('aria-label', /cap/)
    await page.locator('#companion-palette [data-value="lilac"]').click()
    await expect(page.locator('#companion-layer')).toHaveAttribute('style', /--pet-body: #c4b5fd/)

    const beforeDrag = await pet.boundingBox()
    if (!beforeDrag) throw new Error('Companion has no visible bounds')
    const layer = page.locator('#companion-layer')
    await page.mouse.move(100, 100)
    await expect.poll(() => layer.evaluate((el) => el.style.getPropertyValue('--lx'))).toMatch(/^-?\d/)
    const looksUpLeft = await layer.evaluate((el) => [parseFloat(el.style.getPropertyValue('--lx')), parseFloat(el.style.getPropertyValue('--ly'))])
    expect(looksUpLeft[0]).toBeLessThan(0)
    expect(looksUpLeft[1]).toBeLessThan(0)
    await page.mouse.move(beforeDrag.x - 300, beforeDrag.y - 200, { steps: 6 })
    await page.waitForTimeout(500)
    expect(await pet.boundingBox()).toEqual(beforeDrag)
    await page.mouse.move(beforeDrag.x + beforeDrag.width / 2, beforeDrag.y + beforeDrag.height / 2)
    await page.mouse.down()
    await page.mouse.move(beforeDrag.x + beforeDrag.width / 2 - 240, beforeDrag.y + beforeDrag.height / 2 - 170, { steps: 5 })
    await page.mouse.up()
    await page.waitForTimeout(1500)
    const afterDrag = await pet.boundingBox()
    expect(afterDrag?.x).toBeLessThan(beforeDrag.x)
    expect(afterDrag?.y).toBeLessThan(beforeDrag.y)
    await page.reload()
    const afterReload = await page.locator('#companion').boundingBox()
    expect(afterReload?.x).toBeCloseTo(afterDrag!.x, 0)
    expect(afterReload?.y).toBeCloseTo(afterDrag!.y, 0)

    await page.emulateMedia({ reducedMotion: 'reduce' })
    await expect.poll(() => pet.locator('.pet-tail').evaluate((el) => getComputedStyle(el).animationName)).toBe('none')
    await page.emulateMedia({ reducedMotion: 'no-preference' })
    await pet.dblclick()
    await expect(page.locator('.companion-heart').first()).toBeAttached()

    await pet.click({ button: 'right' })
    await expect(page.locator('[data-menu-id="companion-follow-cursor"]')).toHaveCount(0)
    await expect(page.locator('[data-menu-id="companion-customize"]')).toBeVisible()
    await page.locator('[data-menu-id="companion-hide"]').click()
    await expect(pet).toBeHidden()
    await openSettings(page, 'appearance')
    await expect(page.locator('#companion-toggle')).not.toBeChecked()
  } finally {
    await closeApp(app)
  }
})

test('typing makes the companion focus briefly without retaining the typed text', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    await openSettings(page, 'appearance')
    await page.locator('#companion-toggle').check()
    const pet = page.locator('#companion')
    await page.evaluate(() => {
      const input = document.createElement('input')
      input.id = 'companion-typing-test'
      document.body.append(input)
      input.focus()
    })
    await page.keyboard.type('timestamp-only')
    await expect(pet).toHaveAttribute('data-mood', 'focused')
    await expect(pet).toHaveAttribute('data-face', 'wide-smile')
    await expect(pet).not.toHaveAttribute('aria-label', /timestamp-only/)
    await expect(pet).toHaveAttribute('data-mood', /^(idle|sleeping)$/, { timeout: 3000 })
  } finally {
    await closeApp(app)
  }
})

test('Pip introduces itself once on a new profile, can be skipped and replays on request', async () => {
  const sandbox = createSandbox({ settings: { companion: undefined } })
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    const pet = page.locator('#companion')
    const card = page.locator('#companion-intro')
    await expect(pet).toBeVisible()
    await expect(card).toBeVisible({ timeout: 8000 })
    await expect(card).toContainText('Hi, I am Pip')
    await expect(page.locator('#companion-intro-next')).toBeFocused()
    const box = await card.boundingBox()
    expect(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= 1024 && box.y + box.height <= 728).toBe(true)
    await page.locator('#companion-intro-next').click()
    await expect(card).toContainText('I watch your sessions')
    await page.keyboard.press('Escape')
    await expect(card).toBeHidden()

    await page.reload()
    await expect(pet).toBeVisible()
    await page.waitForTimeout(3500)
    await expect(card).toBeHidden()

    await openSettings(page, 'appearance')
    await page.locator('#companion-replay-intro').click()
    await page.locator('#settings-back').click()
    await expect(card).toBeVisible({ timeout: 8000 })
    for (let i = 0; i < 3; i++) await page.locator('#companion-intro-next').click()
    await expect(page.locator('#companion-intro-next')).toHaveText('Got it')
    await page.locator('#companion-intro-next').click()
    await expect(card).toBeHidden()

    await openSettings(page, 'appearance')
    await page.locator('#companion-replay-intro').click()
    await page.locator('#settings-back').click()
    await expect(card).toBeVisible({ timeout: 8000 })
    await page.locator('#companion-intro-skip').click()
    await expect(card).toBeHidden()
  } finally {
    await closeApp(app)
  }
})

test('Pip is on by default for a new profile and the other specs can start with it off', async () => {
  const sandbox = createSandbox({ settings: { companion: undefined } })
  const { app, page } = await launchApp(sandbox)
  try {
    await expect(page.locator('#companion')).toBeVisible()
    await openSettings(page, 'appearance')
    await expect(page.locator('#companion-toggle')).toBeChecked()
  } finally {
    await closeApp(app)
  }
})
