import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const KEY = '3c8e5a1f07d2b94e6a0c7f13d85b2e49a1f6c0d37e8b5924fa60d1c3b7e9a582'
const OTHER_KEY = '00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff'
const MESSAGE = 'Order 10482 paid by Maya Chen · 84.00'

const settled = (page: Page) => expect(page.locator('#hx-enc-out')).toHaveAttribute('data-busy', 'false')

async function openEncrypt(page: Page): Promise<void> {
  await page.locator('#tools-button').click()
  await expect(page.locator('#tools-view')).toBeVisible()
  await page.locator('[data-rail="encrypt"]').click()
  await expect(page.locator('#hx-enc-in')).toBeVisible()
}

test('an AES-GCM message encrypts, swaps into the input and decrypts back to the same text', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await openEncrypt(page)
    await page.locator('#hx-enc-key').fill(KEY)
    await page.locator('#hx-enc-in').fill(MESSAGE)
    await settled(page)
    await expect(page.locator('#hx-enc-out')).not.toHaveValue('')
    await expect(page.locator('#hx-enc-keyinfo')).toContainText('Length is right.')
    const encrypted = await page.locator('#hx-enc-out').inputValue()
    expect(encrypted).not.toContain('Maya')
    await page.locator('#hx-enc-swap').click()
    await expect(page.locator('#hx-enc-in')).toHaveValue(encrypted)
    await expect(page.locator('#hx-enc-out')).toHaveValue(MESSAGE)
    await expect(page.locator('#hx-enc-mode button.on')).toHaveText('Decrypt')
    await page.locator('#hx-enc-swap').click()
    await expect(page.locator('#hx-enc-in')).toHaveValue(MESSAGE)
    await expect(page.locator('#hx-enc-mode button.on')).toHaveText('Encrypt')
  } finally {
    await closeApp(app)
  }
})

test('the workspace groups setup beside input and output, from 1024 to ultrawide', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 2457, height: 1313 })
    await openEncrypt(page)
    const box = async (selector: string) => (await page.locator(selector).boundingBox())!
    await expect(page.locator('.hx-enc-setup #hx-enc-mode')).toBeVisible()
    const setup = await box('.hx-enc-setup')
    const input = await box('#hx-enc-in')
    const output = await box('#hx-enc-out')
    expect((await box('#hx-enc-key')).width).toBeLessThan(520)
    expect(input.x).toBeGreaterThan(setup.x + setup.width)
    expect(output.x).toBeGreaterThan(input.x + input.width)
    expect(output.y).toBeCloseTo(input.y, 0)
    expect(input.y + input.height).toBeGreaterThan(1313 - 140)

    await page.setViewportSize({ width: 1024, height: 728 })
    const overflow = await page.locator('.hx-enc').evaluate((el) => el.scrollWidth - el.clientWidth)
    expect(overflow).toBeLessThanOrEqual(0)

    const decrypt = page.locator('#hx-enc-mode button', { hasText: 'Decrypt' })
    await decrypt.focus()
    await page.keyboard.press('Enter')
    await expect(decrypt).toHaveAttribute('aria-pressed', 'true')
    await expect(decrypt).toBeFocused()
  } finally {
    await closeApp(app)
  }
})

test('a wrong key, a short key and a one-way algorithm each show the mockup message', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await openEncrypt(page)
    await page.locator('#hx-enc-key').fill(KEY)
    await page.locator('#hx-enc-in').fill(MESSAGE)
    await settled(page)
    await expect(page.locator('#hx-enc-out')).not.toHaveValue('')
    await page.locator('#hx-enc-swap').click()
    await settled(page)
    await expect(page.locator('#hx-enc-out')).toHaveValue(MESSAGE)
    await page.locator('#hx-enc-key').fill(OTHER_KEY)
    await settled(page)
    await expect(page.locator('#hx-enc-status [role="alert"]')).toHaveText("Couldn't decrypt. The key is wrong, or the data or AAD was changed. The authentication tag didn't match.")
    await expect(page.locator('#hx-enc-out')).toHaveValue('')
    await page.locator('#hx-enc-key').fill(KEY.slice(0, 32))
    await expect(page.locator('#hx-enc-keyinfo [role="alert"]')).toHaveText('AES-256-GCM needs 64 hex characters (32 bytes). This key has 32.')
    await page.locator('#hx-enc-alg').click()
    await page.locator('[data-menu-id="hx-enc-alg-sha-256"]').click()
    await expect(page.locator('#hx-enc-status [role="alert"]')).toHaveText('SHA-256 is one-way, so there is nothing to decrypt. Switch to Encrypt to compute it.')
    await page.locator('#hx-enc-mode button', { hasText: 'Encrypt' }).click()
    await page.locator('#hx-enc-in').fill('abc')
    await page.locator('#hx-enc-format button', { hasText: 'Hex' }).click()
    await expect(page.locator('#hx-enc-out')).toHaveValue('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')
  } finally {
    await closeApp(app)
  }
})

test('a saved key is sealed, loads back into the view, and is only deleted after a confirm that names it', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await openEncrypt(page)
    await page.locator('#hx-enc-key').fill(KEY)
    await page.locator('#hx-enc-save').click()
    const dialog = page.getByRole('dialog', { name: 'Save key' })
    await dialog.getByLabel('Name').fill('Staging API key')
    await dialog.getByRole('button', { name: 'Save key' }).click()
    await expect(page.locator('#hx-enc-saved')).toContainText('Staging API key')
    await page.locator('#hx-enc-key').fill(OTHER_KEY)
    await page.locator('#hx-enc-saved').click()
    await page.locator('[data-menu-id="hx-enc-saved-Staging API key"]').click()
    await expect(page.locator('#hx-enc-key')).toHaveValue(KEY)
    await page.locator('#hx-enc-saved').click()
    await page.locator('[data-menu-id="hx-enc-delete-Staging API key"]').click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('Staging API key')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await page.locator('#hx-enc-saved').click()
    await expect(page.locator('[data-menu-id="hx-enc-saved-Staging API key"]')).toBeVisible()
    await page.keyboard.press('Escape')
    await page.locator('#hx-enc-saved').click()
    await page.locator('[data-menu-id="hx-enc-delete-Staging API key"]').click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete Staging API key' }).click()
    await page.locator('#hx-enc-saved').click()
    await expect(page.locator('.hx-menu-title')).toHaveText('No saved keys yet')
  } finally {
    await closeApp(app)
  }
})
