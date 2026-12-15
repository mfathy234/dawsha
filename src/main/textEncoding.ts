import { DEFAULT_ENCODING, isKnownEncoding } from '../shared/textEncodings'

export type DecodedBytes = { ok: true; text: string } | { ok: false; reason: 'binary' | 'encoding' }

/** Bytes as text in one of the offered encodings. UTF-8 is strict, so a file that is not UTF-8 is reported rather than mangled. */
/** The encoding library loads the first time a file that is not UTF-8 is read or written, never at start. */
type Iconv = typeof import('iconv-lite')
const iconv = async (): Promise<Iconv> => {
  const loaded = await import('iconv-lite')
  return (loaded as { default?: Iconv }).default ?? loaded
}

export async function decodeBytes(bytes: Buffer, encoding: string = DEFAULT_ENCODING): Promise<DecodedBytes> {
  if (encoding === DEFAULT_ENCODING) {
    if (bytes.includes(0)) return { ok: false, reason: 'binary' }
    try {
      return { ok: true, text: new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes) }
    } catch {
      return { ok: false, reason: 'encoding' }
    }
  }
  if (!isKnownEncoding(encoding)) return { ok: false, reason: 'encoding' }
  const wide = encoding.startsWith('utf16')
  if (!wide && bytes.includes(0)) return { ok: false, reason: 'binary' }
  return { ok: true, text: (await iconv()).decode(bytes, encoding, { stripBOM: false }) }
}

/** The distinct characters of `text` that `encoding` cannot hold, so a save can refuse before it replaces anything. */
export async function unencodableChars(text: string, encoding: string = DEFAULT_ENCODING): Promise<string[]> {
  if (encoding === DEFAULT_ENCODING || !isKnownEncoding(encoding)) return []
  const lib = await iconv()
  const roundTrip = (value: string): string => lib.decode(lib.encode(value, encoding, { addBOM: false }), encoding, { stripBOM: false })
  if (roundTrip(text) === text) return []
  const lost: string[] = []
  for (const char of new Set(text)) if (!lost.includes(char) && roundTrip(char) !== char) lost.push(char)
  return lost
}

export async function encodeText(text: string, encoding: string = DEFAULT_ENCODING): Promise<Buffer> {
  if (encoding === DEFAULT_ENCODING || !isKnownEncoding(encoding)) return Buffer.from(text, 'utf8')
  return (await iconv()).encode(text, encoding, { addBOM: false })
}
