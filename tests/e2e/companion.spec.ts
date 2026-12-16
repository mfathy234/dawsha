import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp, openSettings } from './helpers'

test('the companion is off until turned on, dresses up from Settings and turns off from its own menu', async () => {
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
    await expect(pet.locator('.companion-acc svg')).toHaveAttribute('aria-label', /cap/)
    await page.locator('#companion-palette [data-value="lilac"]').click()
    await expect(pet).toHaveAttribute('style', /--pet-body: #c4b5fd/)

    const beforeDrag = await pet.boundingBox()
    if (!beforeDrag) throw new Error('Companion has no visible bounds')
    await page.mouse.move(beforeDrag.x + beforeDrag.width / 2, beforeDrag.y + beforeDrag.height / 2)
    await expect.poll(() => pet.evaluate((el) => el.style.getPropertyValue('--pet-look-x'))).not.toBe('')
    await page.mouse.down()
    await page.mouse.move(beforeDrag.x + beforeDrag.width / 2 - 240, beforeDrag.y + beforeDrag.height / 2 - 170, { steps: 5 })
    await page.mouse.up()
    const afterDrag = await pet.boundingBox()
    expect(afterDrag?.x).toBeLessThan(beforeDrag.x)
    expect(afterDrag?.y).toBeLessThan(beforeDrag.y)
    await page.reload()
    const afterReload = await page.locator('#companion').boundingBox()
    expect(afterReload?.x).toBeCloseTo(afterDrag!.x, 0)
    expect(afterReload?.y).toBeCloseTo(afterDrag!.y, 0)

    await page.emulateMedia({ reducedMotion: 'reduce' })
    await expect.poll(() => pet.locator('.companion-art').evaluate((el) => getComputedStyle(el).animationDuration)).toBe('0s')
    await page.emulateMedia({ reducedMotion: 'no-preference' })
    await pet.click()
    await expect(pet).toHaveClass(/hop/)

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-off"]').click()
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
    await expect(pet.locator('.pet-mouth path')).toHaveCount(2)
    await expect(pet).not.toHaveAttribute('aria-label', /timestamp-only/)
    await expect(pet).toHaveAttribute('data-mood', /^(idle|sleeping)$/, { timeout: 3000 })
  } finally {
    await closeApp(app)
  }
})

test('cursor following is optional, stays clear of the pointer, and stops during drag and reduced motion', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1000, height: 700 })
    await openSettings(page, 'appearance')
    await page.locator('#companion-toggle').check()
    const pet = page.locator('#companion')
    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-follow-cursor"]').click()
    await expect(pet).toHaveClass(/following/)

    const cursor = { x: 500, y: 350 }
    await page.mouse.move(cursor.x, cursor.y)
    await expect.poll(() => pet.boundingBox()).toMatchObject({ x: 516, y: 366 })
    expect(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.id, cursor)).not.toBe('companion')

    const start = await pet.boundingBox()
    if (!start) throw new Error('Companion has no visible bounds')
    await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2)
    await page.mouse.down()
    await page.mouse.move(start.x + start.width / 2 - 100, start.y + start.height / 2 - 80, { steps: 4 })
    const dragged = await pet.boundingBox()
    await page.mouse.up()
    expect(dragged?.x).toBeLessThan(start.x)
    expect(dragged?.y).toBeLessThan(start.y)

    await page.emulateMedia({ reducedMotion: 'reduce' })
    const beforeReducedMove = await pet.boundingBox()
    await page.mouse.move(300, 200)
    expect(await pet.boundingBox()).toEqual(beforeReducedMove)
    await expect(pet).not.toHaveClass(/following/)
  } finally {
    await closeApp(app)
  }
})
