(() => {
  const port = window.webkit?.messageHandlers?.dawshaConsole
  if (!port) return
  const post = port.postMessage.bind(port)
  const say = (message, url, line) => {
    try { post(`${String(message).slice(0, 400)} (${url || 'page'}:${line || 0})`) } catch {}
  }
  const words = (value) => {
    try {
      if (typeof value !== 'object' || value === null || value instanceof Error) return String(value)
      return JSON.stringify(value) ?? String(value)
    } catch { return 'Object' }
  }
  const caller = () => {
    const frame = (new Error().stack ?? '').split('\n')[2] ?? ''
    const [, url, line] = /([^@]*):(\d+):\d+$/.exec(frame) ?? []
    return [url, line]
  }
  const { error, assert } = console
  console.error = function (...values) {
    error.apply(this, values)
    say(values.map(words).join(' '), ...caller())
  }
  console.assert = function (held, ...values) {
    assert.call(this, held, ...values)
    if (!held) say(['Assertion failed', ...values.map(words)].join(' '), ...caller())
  }
  window.addEventListener('error', (event) => {
    if (event instanceof ErrorEvent) say(`Uncaught ${words(event.error ?? event.message)}`, event.filename, event.lineno)
    else if (event.target instanceof Element) say(`Failed to load resource: ${event.target.src || event.target.href || event.target.localName}`)
  }, true)
  window.addEventListener('unhandledrejection', (event) => say(`Uncaught (in promise) ${words(event.reason)}`))
})()
