export const fmtMs = (ms: number): string => (ms >= 1000 ? `${(ms / 1000).toFixed(2)} s` : `${ms >= 100 ? ms.toFixed(0) : ms.toFixed(1)} ms`)

export function fmtBytes(bytes: number, signed = false): string {
  const sign = signed ? (bytes < 0 ? '−' : bytes > 0 ? '+' : '') : ''
  const abs = Math.abs(bytes)
  const text = abs >= 1048576 ? `${(abs / 1048576).toFixed(1)} MB` : abs >= 1024 ? `${(abs / 1024).toFixed(1)} KB` : `${abs} B`
  return `${sign}${text}`
}

export const fmtCount = (value: number, signed = false): string => `${signed && value > 0 ? '+' : value < 0 ? '−' : ''}${Math.abs(value).toLocaleString('en-US')}`

export const clock = (at: number): string => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })

export const elapsed = (ms: number): string => {
  const seconds = Math.max(0, Math.floor(ms / 1000))
  return `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`
}
