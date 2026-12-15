import { csharpOutline } from '../csharpOutline'
import type { OutlineItem } from '../editorApi'

const MAX_ITEMS = 200
const SCAN_LIMIT = 400_000

const SCRIPT_DECLARATION = /^(\s*)(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(class|interface|enum|type|function\*?|namespace)\s+([A-Za-z_$][\w$]*)/
const SCRIPT_CONST_FUNCTION = /^(\s*)(?:export\s+)?(?:const|let)\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:function\b|\([^)]*\)\s*(?::[^=]+)?=>|[A-Za-z_$][\w$]*\s*=>)/
const SCRIPT_METHOD = /^(\s+)(?:(?:public|private|protected|static|readonly|override|async|get|set|abstract)\s+)*([A-Za-z_$][\w$]*)\s*(?:<[^>(]*>)?\(/
const PYTHON_DECLARATION = /^(\s*)(?:async\s+)?(class|def)\s+([A-Za-z_]\w*)/
const GO_DECLARATION = /^(func)\s+(?:\([^)]*\)\s*)?([A-Za-z_]\w*)|^(type)\s+([A-Za-z_]\w*)/
const GENERIC_DECLARATION = /^(\s*)(?:(?:public|private|protected|static|final|abstract|open|internal|pub|export)\s+)*(class|interface|struct|enum|trait|impl|fun|fn|func|def|function|object)\s+([A-Za-z_]\w*)/
const HEADING = /^(#{1,6})\s+(.+?)\s*#*\s*$/
const KEYWORDS = new Set(['if', 'for', 'while', 'switch', 'catch', 'return', 'function', 'constructor', 'super', 'else', 'with'])

const KIND_OF: Record<string, OutlineItem['kind']> = {
  class: 'class', interface: 'type', enum: 'type', type: 'type', namespace: 'class', struct: 'class', trait: 'type', impl: 'class', object: 'class'
}

const kindOf = (word: string): OutlineItem['kind'] => KIND_OF[word.replace('*', '')] ?? 'function'

/** Where each line starts, so an item can say its offset without the editor's model. */
function lineStarts(text: string): number[] {
  const starts = [0]
  for (let index = text.indexOf('\n'); index >= 0; index = text.indexOf('\n', index + 1)) starts.push(index + 1)
  return starts
}

function indentDepth(indent: string, stack: number[]): number {
  const width = indent.replace(/\t/g, '    ').length
  while (stack.length > 0 && stack[stack.length - 1] >= width) stack.pop()
  stack.push(width)
  return stack.length - 1
}

/**
 * A regex outline for the language the model says it is: types, functions and headings, with a type's methods nested by their indent.
 * It stands in until a language server answers documentSymbol; it only looks at the first 400 KB so a huge file costs nothing.
 */
export function outlineFor(text: string, language: string): OutlineItem[] {
  if (language === 'csharp') return csharpOutline(text)
  const source = text.length > SCAN_LIMIT ? text.slice(0, SCAN_LIMIT) : text
  const starts = lineStarts(source)
  const lines = source.split('\n')
  const out: OutlineItem[] = []
  const stack: number[] = []
  const push = (index: number, name: string, kind: OutlineItem['kind'], depth: number): void => {
    out.push({ name, kind, from: starts[index], line: index + 1, depth })
  }
  for (let index = 0; index < lines.length && out.length < MAX_ITEMS; index += 1) {
    const line = lines[index]
    if (language === 'markdown') {
      const heading = HEADING.exec(line)
      if (heading) push(index, heading[2], 'heading', heading[1].length - 1)
      continue
    }
    if (language === 'python') {
      const found = PYTHON_DECLARATION.exec(line)
      if (found) push(index, found[3], found[2] === 'class' ? 'class' : 'function', indentDepth(found[1], stack))
      continue
    }
    if (language === 'go') {
      const found = GO_DECLARATION.exec(line)
      if (found) push(index, found[2] ?? found[4], found[1] === 'func' ? 'function' : 'type', 0)
      continue
    }
    if (language === 'typescript' || language === 'javascript') {
      const found = SCRIPT_DECLARATION.exec(line)
      if (found) {
        push(index, found[3], kindOf(found[2]), found[1].length === 0 ? 0 : Math.min(2, Math.ceil(found[1].replace(/\t/g, '  ').length / 2)))
        continue
      }
      const constant = SCRIPT_CONST_FUNCTION.exec(line)
      if (constant && constant[1].length === 0) {
        push(index, constant[2], 'function', 0)
        continue
      }
      const method = SCRIPT_METHOD.exec(line)
      const inClass = out.some((item) => item.kind === 'class' && item.depth === 0)
      if (method && inClass && !KEYWORDS.has(method[2]) && method[1].replace(/\t/g, '  ').length <= 4 && /\{\s*$/.test(line)) push(index, method[2], 'function', 1)
      continue
    }
    const found = GENERIC_DECLARATION.exec(line)
    if (found) push(index, found[3], kindOf(found[2]), found[1].length === 0 ? 0 : 1)
  }
  return out
}
