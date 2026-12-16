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
    await page.screenshot({ path: 'C:/Users/Microtec-Dev/AppData/Local/Temp/claude/s/364871720707/scratchpad/companion-on.png' })

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-off"]').click()
    await expect(pet).toBeHidden()
    await expect(page.locator('#companion-toggle')).not.toBeChecked()
  } finally {
    await closeApp(app)
  }
})
