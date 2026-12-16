import { MISSION_DOCUMENT_CHARS } from '../shared/missionLimits'
import { sourceText } from '../shared/missionPlanning'

/** Extracts the text of an imported plan. Documents are only read, never executed. */
export async function readDocument(file: File): Promise<string> {
  if (file.size > 10_000_000) throw new Error('Choose a document under 10 MB.')
  if (/\.(txt|md|markdown)$/i.test(file.name)) return sourceText(await file.text())
  if (!/\.pdf$/i.test(file.name)) throw new Error('Choose Markdown, text or PDF.')
  const [pdf,worker] = await Promise.all([
    import('pdfjs-dist'), import('pdfjs-dist/build/pdf.worker.min.mjs?url')
  ])
  pdf.GlobalWorkerOptions.workerSrc = worker.default
  const loading = pdf.getDocument({data:await file.arrayBuffer(),disableFontFace:true,useWasm:false})
  try {
    const document = await loading.promise
    if (document.numPages > 150) throw new Error('Split the PDF into fewer than 151 pages.')
    let text = ''
    for (let i=1; i<=document.numPages; i++) {
      const page = await document.getPage(i)
      const content = await page.getTextContent()
      for (const part of content.items) {
        if ('str' in part) text += part.str + (part.hasEOL ? '\n' : '')
      }
      page.cleanup()
      if (text.length > MISSION_DOCUMENT_CHARS) throw new Error('Split this PDF into smaller documents.')
      text += '\n'
    }
    if (!text.trim()) throw new Error('No selectable text found. Paste the document text instead.')
    return sourceText(text)
  } finally { await loading.destroy() }
}
