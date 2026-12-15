import { expect, it } from 'vitest'
import { focusSnapshot, focusUnmoved } from '../../src/renderer/files/focusGuard'

const el = (isConnected = true) => ({ isConnected })
function page() {
  const body = el()
  return { body, activeElement: body as { isConnected: boolean } | null }
}

it('allows the late focus when nothing else took the cursor', () => {
  const doc = page(); const tree = el(); doc.activeElement = tree
  const asked = focusSnapshot(doc)
  expect(focusUnmoved(asked, doc)).toBe(true)
})

it('refuses the late focus when a name box took the cursor meanwhile', () => {
  const doc = page(); doc.activeElement = el()
  const asked = focusSnapshot(doc)
  doc.activeElement = el()
  expect(focusUnmoved(asked, doc)).toBe(false)
})

it('allows the late focus when the focus fell back to the page or its element was removed', () => {
  const doc = page(); doc.activeElement = el()
  const asked = focusSnapshot(doc)
  doc.activeElement = doc.body
  expect(focusUnmoved(asked, doc)).toBe(true)
  doc.activeElement = el(false)
  expect(focusUnmoved(asked, doc)).toBe(true)
})
