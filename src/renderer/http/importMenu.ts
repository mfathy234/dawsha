import type { ImportFormat } from '../../shared/http/types'
import { promptDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { httpUi } from './httpState'
import { reloadWorkspace } from './httpWorkspace'
import { openMenu, type MenuEntry } from './menus'
import { pasteCurl } from './httpActions'

const FORMATS: { format: ImportFormat; label: string }[] = [
  { format: 'postman-collection', label: 'Postman collection (v2.0 / v2.1 JSON)' },
  { format: 'postman-environment', label: 'Postman environment / globals' },
  { format: 'postman-dump', label: 'Postman data dump (everything)' },
  { format: 'curl', label: 'cURL command' },
  { format: 'openapi', label: 'OpenAPI 3 / Swagger 2' },
  { format: 'dothttp', label: '.http / .rest files (VS Code REST Client)' },
  { format: 'insomnia', label: 'Insomnia export' },
  { format: 'bruno', label: 'Bruno export' },
  { format: 'har', label: 'HAR file (from the browser)' }
]

async function runImport(format: ImportFormat): Promise<void> {
  if (format === 'curl') {
    const text = await promptDialog({ title: 'Paste a cURL command', label: 'cURL command', confirmLabel: 'Import', validate: (value) => (/^\s*curl/i.test(value) ? null : 'It must start with curl.') })
    if (text) await pasteCurl(text)
    return
  }
  const file = await http().pickFile('import')
  if (!file) return
  try {
    const result = await http().importFrom(httpUi.state.projectDir, format, { file })
    await reloadWorkspace()
    const moved = result.secretsMoved.length > 0 ? ` ${result.secretsMoved.length} secrets went to the keychain.` : ''
    toast(`Imported ${result.collections} collections, ${result.requests} requests, ${result.environments} environments.${moved}${result.warnings[0] ? ` ${result.warnings[0]}` : ''}`, 'info')
  } catch (error) {
    toast(error instanceof Error ? error.message : 'The import failed.', 'error')
  }
}

export async function exportCollectionTo(collectionId: string): Promise<void> {
  const file = await http().pickFile('export')
  if (!file) return
  await http().exportCollection(httpUi.state.projectDir, collectionId, file)
  toast('Exported as a Postman v2.1 collection.', 'info')
}

export function openImportMenu(anchor: Element): void {
  const collections = httpUi.state.workspace?.collections ?? []
  const entries: MenuEntry[] = [
    { title: 'Import into .dawsha/http' },
    ...FORMATS.map((item): MenuEntry => ({ label: item.label, onSelect: () => void runImport(item.format) })),
    { separator: true },
    ...collections.map((collection): MenuEntry => ({ label: `Export ${collection.name} as Postman collection…`, onSelect: () => void exportCollectionTo(collection.id) }))
  ]
  openMenu(anchor, entries, 340)
}
