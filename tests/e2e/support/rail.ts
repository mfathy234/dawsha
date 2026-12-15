import type { Page } from '@playwright/test'

/** Shows a view in Files' left column through the activity rail. A rail button that is already showing its view is left alone, because a second click closes the column. */
export async function openView(page: Page, id: string): Promise<void> {
  const button = page.locator(`#files-rail-${id}`)
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click()
}
