import { toast } from '../components/toast'
import { showView } from '../actions'
import { looksLikeCurl } from './curlDetect'
import { pasteCurl } from './httpActions'
import { httpUi } from './httpState'
import { openBlankTab } from './httpWorkspace'

export const openHttp = (): void => {
  showView('http')
  httpUi.set({ page: 'workspace' }, 'page', 'side')
}

export function newHttpRequest(): void {
  openHttp()
  openBlankTab()
  requestAnimationFrame(() => document.getElementById('hx-url')?.focus())
}

export async function pasteCurlFromClipboard(): Promise<void> {
  openHttp()
  let text = ''
  try {
    text = await navigator.clipboard.readText()
  } catch {
    return void toast('Dawsha could not read the clipboard. Paste the curl into the URL bar instead.', 'error')
  }
  if (!looksLikeCurl(text)) return void toast('The clipboard does not hold a curl command.', 'info')
  await pasteCurl(text)
}
