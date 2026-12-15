export interface TextEncoding {
  id: string
  label: string
}

export const DEFAULT_ENCODING = 'utf8'

/** The encodings the editor can reopen and save a file in. */
export const TEXT_ENCODINGS: readonly TextEncoding[] = [
  { id: 'utf8', label: 'UTF-8' },
  { id: 'utf16le', label: 'UTF-16 LE' },
  { id: 'utf16be', label: 'UTF-16 BE' },
  { id: 'windows-1252', label: 'Western (Windows 1252)' },
  { id: 'iso-8859-1', label: 'Western (ISO 8859-1)' },
  { id: 'windows-1256', label: 'Arabic (Windows 1256)' },
  { id: 'iso-8859-6', label: 'Arabic (ISO 8859-6)' },
  { id: 'windows-1251', label: 'Cyrillic (Windows 1251)' },
  { id: 'windows-1250', label: 'Central European (Windows 1250)' },
  { id: 'gbk', label: 'Chinese (GBK)' },
  { id: 'big5', label: 'Chinese (Big5)' },
  { id: 'shift_jis', label: 'Japanese (Shift JIS)' },
  { id: 'euc-kr', label: 'Korean (EUC-KR)' }
]

export function isKnownEncoding(id: unknown): id is string {
  return typeof id === 'string' && TEXT_ENCODINGS.some((entry) => entry.id === id)
}

export function encodingLabel(id: string): string {
  return TEXT_ENCODINGS.find((entry) => entry.id === id)?.label ?? id
}
