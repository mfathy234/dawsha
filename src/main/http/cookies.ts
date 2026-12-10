import type { CookieRow } from '../../shared/http/types'

const MAX_COOKIES = 500
const PUBLIC_SUFFIXES = new Set(['com', 'org', 'net', 'edu', 'gov', 'mil', 'int', 'io', 'dev', 'app', 'co', 'uk', 'co.uk', 'org.uk', 'ac.uk', 'gov.uk', 'me.uk', 'com.au', 'net.au', 'org.au', 'co.nz', 'co.jp', 'co.in', 'co.za', 'com.br', 'com.cn', 'com.mx', 'com.sa', 'com.eg', 'github.io', 'gitlab.io', 'herokuapp.com', 'netlify.app', 'vercel.app', 'pages.dev', 'workers.dev', 'azurewebsites.net', 'cloudfront.net', 'appspot.com', 'blogspot.com', 'amazonaws.com'])
const rejectedDomain = (domain: string): boolean => !domain.includes('.') || PUBLIC_SUFFIXES.has(domain)

export function cookiesFor(url: URL, jar: CookieRow[]): string {
  return jar.filter(cookie => {
    const domain = cookie.domain.replace(/^\./, '').toLowerCase()
    const host = url.hostname.replace(/^\[|\]$/g, '').toLowerCase()
    const domainMatches = host === domain || (cookie.domain.startsWith('.') && host.endsWith(`.${domain}`))
    const pathMatches = url.pathname === cookie.path || url.pathname.startsWith(cookie.path.endsWith('/') ? cookie.path : `${cookie.path}/`)
    return domainMatches && pathMatches && (!cookie.secure || url.protocol === 'https:') && (!cookie.expires || new Date(cookie.expires).getTime() > Date.now())
  }).map(cookie => `${cookie.name}=${cookie.value}`).join('; ')
}

export function mergeCookies(url: URL, headers: string[], jar: CookieRow[]): CookieRow[] {
  const result = [...jar]
  for (const header of headers) {
    const [pair, ...attributes] = header.split(';')
    const equals = pair.indexOf('=')
    if (equals < 1) continue
    const cookie: CookieRow = { name: pair.slice(0, equals).trim(), value: pair.slice(equals + 1).trim(), domain: url.hostname.replace(/^\[|\]$/g, '').toLowerCase(), path: url.pathname.slice(0, url.pathname.lastIndexOf('/') + 1) || '/', expires: null, secure: false, httpOnly: false }
    let invalidDomain = false
    for (const attribute of attributes) {
      const [name, ...parts] = attribute.trim().split('=')
      const value = parts.join('=')
      if (name.toLowerCase() === 'domain') {
        const domain = value.replace(/^\./, '').toLowerCase()
        const host = cookie.domain
        if (rejectedDomain(domain) || host !== domain && !host.endsWith(`.${domain}`)) invalidDomain = true
        else cookie.domain = `.${domain}`
      }
      if (name.toLowerCase() === 'path' && value.startsWith('/')) cookie.path = value
      if (name.toLowerCase() === 'secure') cookie.secure = true
      if (name.toLowerCase() === 'httponly') cookie.httpOnly = true
      if (name.toLowerCase() === 'expires' && Number.isFinite(Date.parse(value))) cookie.expires = new Date(value).toISOString()
      if (name.toLowerCase() === 'max-age' && /^-?\d+$/.test(value)) cookie.expires = new Date(Date.now() + Number(value) * 1000).toISOString()
    }
    if (invalidDomain) continue
    const index = result.findIndex(c => c.name === cookie.name && c.domain === cookie.domain && c.path === cookie.path)
    if (index >= 0) result.splice(index, 1)
    if (!cookie.expires || Date.parse(cookie.expires) > Date.now()) result.push(cookie)
  }
  return result.length > MAX_COOKIES ? result.slice(result.length - MAX_COOKIES) : result
}
