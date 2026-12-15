import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'

type ICodeEditor = Api.editor.ICodeEditor

/** Puts an element under a line as a view zone that follows the element's height. Returns the remover, which also runs the element's `dispose`. */
export function addZone(editor: ICodeEditor, lineCount: () => number, afterLine: number, element: HTMLElement, height: number): () => void {
  let id = ''
  let gone = false
  const holder = document.createElement('div')
  holder.className = 'monaco-zone'
  holder.style.height = `${height}px`
  holder.append(element)
  for (const type of ['pointerdown', 'mousedown']) holder.addEventListener(type, (event) => event.stopPropagation())
  editor.changeViewZones((accessor) => {
    id = accessor.addZone({ afterLineNumber: Math.min(Math.max(afterLine, 0), lineCount()), heightInPx: height, domNode: holder, suppressMouseDown: true })
  })
  const resize = new ResizeObserver(() => {
    if (gone) return
    const wanted = Math.ceil(element.getBoundingClientRect().height)
    if (wanted <= 0 || Math.abs(wanted - height) < 2) return
    height = wanted
    holder.style.height = `${wanted}px`
    editor.changeViewZones((accessor) => {
      accessor.removeZone(id)
      id = accessor.addZone({ afterLineNumber: Math.min(Math.max(afterLine, 0), lineCount()), heightInPx: wanted, domNode: holder, suppressMouseDown: true })
    })
  })
  resize.observe(element)
  requestAnimationFrame(() => {
    const layer = holder.closest('.view-zones')
    layer?.removeAttribute('aria-hidden')
    layer?.removeAttribute('role')
  })
  return () => {
    if (gone) return
    gone = true
    resize.disconnect()
    try {
      editor.changeViewZones((accessor) => accessor.removeZone(id))
    } catch {
      // the editor was disposed first
    }
    ;(element as HTMLElement & { dispose?: () => void }).dispose?.()
  }
}
