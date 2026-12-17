import { toast } from '../components/toast'

export async function copyToClipboard(text: string, done: string): Promise<void> {
  if (text === '') return toast('There is nothing to copy yet.', 'info')
  try {
    await navigator.clipboard.writeText(text)
    toast(done, 'info')
  } catch {
    toast('The text could not be copied.')
  }
}
