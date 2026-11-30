import type { AgentLimitEntry } from '../../shared/agentLimits'

/**
 * The usage endpoint Claude Code's own /usage reads (the same one claude-swap uses), and the token endpoint.
 * DAWSHA_CLAUDE_API_BASE points both at one stand-in server: tests use it so no run ever reaches Anthropic.
 */
const apiBase = (): string | null => process.env.DAWSHA_CLAUDE_API_BASE?.replace(/\/+$/, '') || null
export const usageUrl = (): string => `${apiBase() ?? 'https://api.anthropic.com'}/api/oauth/usage`
export const tokenUrl = (): string => `${apiBase() ?? 'https://platform.claude.com'}/v1/oauth/token`
export const OAUTH_BETA = 'oauth-2025-04-20'
export const OAUTH_CLIENT_ID = '9d1c250a-e61b-44d9-88ed-5944d1962f5e'
/** An access token this close to its expiry counts as expired. */
export const EXPIRY_MARGIN_MS = 5 * 60_000

const USER_AGENT = 'dawsha'

export type FetchLike = (url: string, init: { method?: string; headers?: Record<string, string>; body?: string; signal?: AbortSignal }) => Promise<{ status: number; json(): Promise<unknown> }>

export type UsageOutcome =
  | { ok: true; limits: AgentLimitEntry }
  /** 401: the access token was refused. */
  | { ok: false; reason: 'unauthorized' }
  | { ok: false; reason: 'failed' }

export type RefreshOutcome =
  | { ok: true; credentials: string }
  /** The refresh token is dead (invalid_grant): only signing in again helps. */
  | { ok: false; reason: 'dead' }
  | { ok: false; reason: 'failed' }

const asRecord = (value: unknown): Record<string, unknown> | null =>
  typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null

interface OauthFields {
  accessToken: string | null
  refreshToken: string | null
  expiresAt: number | null
}

/** The token fields of Claude Code's credential JSON (`claudeAiOauth`). */
export function oauthFields(credentials: string | null): OauthFields {
  try {
    const oauth = asRecord(asRecord(JSON.parse(credentials ?? ''))?.claudeAiOauth)
    return {
      accessToken: typeof oauth?.accessToken === 'string' && oauth.accessToken ? oauth.accessToken : null,
      refreshToken: typeof oauth?.refreshToken === 'string' && oauth.refreshToken ? oauth.refreshToken : null,
      expiresAt: typeof oauth?.expiresAt === 'number' && Number.isFinite(oauth.expiresAt) ? oauth.expiresAt : null
    }
  } catch {
    return { accessToken: null, refreshToken: null, expiresAt: null }
  }
}

/** True when the access token has expired or is about to. A token with no expiry is taken as usable. */
export const accessExpired = (fields: OauthFields, now: number): boolean => fields.expiresAt !== null && now + EXPIRY_MARGIN_MS >= fields.expiresAt

const WINDOWS: [string, string][] = [['five_hour', '5-hour'], ['seven_day', 'Weekly']]

/** `{ five_hour: { utilization: 42, resets_at: ISO }, seven_day: {...} }` to Dawsha's limit windows (percent and ms). */
export function parseUsage(data: unknown, now: number): AgentLimitEntry | null {
  const record = asRecord(data)
  if (!record) return null
  const windows = WINDOWS.flatMap(([key, label]) => {
    const window = asRecord(record[key])
    const percent = typeof window?.utilization === 'number' && Number.isFinite(window.utilization) ? Math.max(0, Math.min(100, window.utilization)) : null
    if (percent === null) return []
    const parsed = typeof window?.resets_at === 'string' ? Date.parse(window.resets_at) : Number.NaN
    return [{ key, label, percent, resetsAt: Number.isFinite(parsed) ? parsed : null }]
  })
  return windows.length > 0 ? { at: now, windows } : null
}

export async function fetchUsage(fetchImpl: FetchLike, accessToken: string, now: () => number = Date.now): Promise<UsageOutcome> {
  try {
    const response = await fetchImpl(usageUrl(), {
      headers: { Authorization: `Bearer ${accessToken}`, 'anthropic-beta': OAUTH_BETA, 'User-Agent': USER_AGENT, Accept: 'application/json' },
      signal: AbortSignal.timeout(10_000)
    })
    if (response.status === 401) return { ok: false, reason: 'unauthorized' }
    if (response.status !== 200) return { ok: false, reason: 'failed' }
    const limits = parseUsage(await response.json(), now())
    return limits ? { ok: true, limits } : { ok: false, reason: 'failed' }
  } catch {
    return { ok: false, reason: 'failed' }
  }
}

/**
 * Trades a saved login's refresh token for new tokens and returns the whole credential JSON with them in place. The
 * refresh token rotates: the caller must store the result at once, because the old one no longer works.
 */
export async function refreshCredentials(fetchImpl: FetchLike, credentials: string, now: () => number = Date.now): Promise<RefreshOutcome> {
  let data: Record<string, unknown>
  let oauth: Record<string, unknown>
  try {
    data = asRecord(JSON.parse(credentials)) ?? {}
    oauth = asRecord(data.claudeAiOauth) ?? {}
  } catch {
    return { ok: false, reason: 'failed' }
  }
  if (typeof oauth.refreshToken !== 'string' || !oauth.refreshToken) return { ok: false, reason: 'dead' }
  try {
    const response = await fetchImpl(tokenUrl(), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'User-Agent': USER_AGENT },
      body: JSON.stringify({ grant_type: 'refresh_token', refresh_token: oauth.refreshToken, client_id: OAUTH_CLIENT_ID }),
      signal: AbortSignal.timeout(15_000)
    })
    const body = asRecord(await response.json().catch(() => null))
    if (response.status !== 200) {
      const error = typeof body?.error === 'string' ? body.error : ''
      return error === 'invalid_grant' || error === 'invalid_client' ? { ok: false, reason: 'dead' } : { ok: false, reason: 'failed' }
    }
    if (typeof body?.access_token !== 'string' || typeof body.expires_in !== 'number') return { ok: false, reason: 'failed' }
    const next: Record<string, unknown> = { ...oauth, accessToken: body.access_token, expiresAt: now() + body.expires_in * 1000 }
    if (typeof body.refresh_token === 'string' && body.refresh_token) next.refreshToken = body.refresh_token
    if (typeof body.scope === 'string' && body.scope) next.scopes = body.scope.split(' ')
    return { ok: true, credentials: JSON.stringify({ ...data, claudeAiOauth: next }) }
  } catch {
    return { ok: false, reason: 'failed' }
  }
}
