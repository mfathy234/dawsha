export type ChatDiagramKind = 'mermaid' | 'plantuml'

const KINDS: Readonly<Record<string, ChatDiagramKind>> = { mermaid: 'mermaid', plantuml: 'plantuml', puml: 'plantuml', uml: 'plantuml' }

/** The diagram a fence tag asks for, or null for ordinary code. The tag is matched whole and ignores case. */
export function chatDiagramKind(lang: string): ChatDiagramKind | null {
  return KINDS[lang.trim().toLowerCase()] ?? null
}

/** A block is drawn only when it is a diagram, its closing fence arrived and it has text. */
export function drawableDiagram(block: { lang: string; text: string; unclosed?: true }): ChatDiagramKind | null {
  return block.unclosed || block.text.trim() === '' ? null : chatDiagramKind(block.lang)
}

export const diagramCacheKey = (kind: ChatDiagramKind, dark: boolean, text: string): string => `${kind}\n${dark ? 'dark' : 'light'}\n${text}`
