/**
 * Opening a file focuses its editor only once the file has loaded, which can be a moment later.
 * By then the person may have moved on (a New folder name box, the filter, a dialog):
 * the late focus must not take the cursor from there.
 */
interface FocusElement { readonly isConnected: boolean }
interface FocusDocument { readonly activeElement: FocusElement | null; readonly body: FocusElement | null }

export interface FocusSnapshot { readonly element: FocusElement | null }

export function focusSnapshot(doc: FocusDocument = document): FocusSnapshot {
  return { element: doc.activeElement }
}

export function focusUnmoved(snapshot: FocusSnapshot, doc: FocusDocument = document): boolean {
  const now = doc.activeElement
  if (now === snapshot.element) return true
  return now === null || now === doc.body || !now.isConnected
}
