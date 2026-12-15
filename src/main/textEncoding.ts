import { decode, encode } from 'iconv-lite'
import { DEFAULT_ENCODING, isKnownEncoding } from '../shared/textEncodings'

export type DecodedBytes = { ok: true; text: string } | { ok: false; reason: 'binary' | 'encoding' }

/** Bytes as text in one of the offered encodings. UTF-8 is strict, so a file that is not UTF-8 is reported rather than mangled. */
export function decodeBytes(bytes: Buffer, encoding: string = DEFAULT_ENCODING): DecodedBytes {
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
  return { ok: true, text: decode(bytes, encoding, { stripBOM: false }) }
}

export function encodeText(text: string, encoding: string = DEFAULT_ENCODING): Buffer {
  if (encoding === DEFAULT_ENCODING || !isKnownEncoding(encoding)) return Buffer.from(text, 'utf8')
  return encode(text, encoding, { addBOM: false })
}
