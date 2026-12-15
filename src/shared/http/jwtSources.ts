import { cleanToken, findJwtInText } from '../jwt'
import type { Auth, HttpRequest, HttpResponse } from './types'

export const MAX_JWT_CHARS = 64 * 1024

const VARIABLE = /^\{\{\s*([^{}]+?)\s*\}\}$/

/** The Bearer token a request sends: its own auth, an Authorization header, or the collection's bearer auth when it inherits. Variables are left as `{{name}}`. */
export function requestBearer(request: Pick<HttpRequest, 'auth' | 'headers'>, inherited?: Auth): string | null {
  const auth = request.auth.type === 'inherit' ? inherited : request.auth
  if (auth?.type === 'bearer' && auth.token.trim() !== '') return cleanToken(auth.token)
  const header = request.headers.find((row) => row.enabled && row.key.toLowerCase() === 'authorization' && /^bearer\s+\S/i.test(row.value.trim()))
  return header ? cleanToken(header.value) : null
}

export const variableName = (token: string): string | null => VARIABLE.exec(token.trim())?.[1] ?? null

/** The first JWT in a response: its Authorization header, any header value, or the body. */
export function responseToken(response: Pick<HttpResponse, 'headers' | 'bodyText'>): string | null {
  for (const row of response.headers) {
    const found = findJwtInText(row.value)
    if (found) return found
  }
  return response.bodyText ? findJwtInText(response.bodyText.slice(0, MAX_JWT_CHARS * 8)) : null
}
