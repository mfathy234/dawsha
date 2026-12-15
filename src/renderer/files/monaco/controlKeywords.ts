import type { Monaco } from './runtime'

const CONTROL_KEYWORDS = [
  'as', 'await', 'break', 'case', 'catch', 'continue', 'default', 'do', 'else', 'export', 'finally', 'for', 'from', 'if', 'import', 'return', 'switch', 'throw', 'try', 'while', 'yield'
]

interface Definition {
  language: Record<string, unknown>
  conf: Record<string, unknown>
}

type Rule = [RegExp, unknown] | { include: string } | Record<string, unknown>

const isKeywordCases = (rule: Rule): rule is [RegExp, { cases: Record<string, string> }] =>
  Array.isArray(rule) && typeof rule[1] === 'object' && rule[1] !== null && '@keywords' in ((rule[1] as { cases?: object }).cases ?? {})

/** Splits the identifier rule: a name followed by a bracket is a call, and the control keywords get their own token, as the app's palette expects. */
function withControlTokens(language: Record<string, unknown>): Record<string, unknown> {
  const tokenizer = language.tokenizer as Record<string, Rule[]>
  const next: Record<string, Rule[]> = {}
  for (const [state, rules] of Object.entries(tokenizer)) {
    next[state] = rules.flatMap((rule) => {
      if (!isKeywordCases(rule)) return [rule]
      const [pattern, action] = rule
      const control = { '@controlKeywords': 'keyword.control' }
      const call: Rule = [new RegExp(`${pattern.source}(?=\\s*\\()`), { cases: { ...control, '@keywords': 'keyword', '@default': 'function' } }]
      const plain: Rule = [pattern, { cases: { ...control, ...action.cases } }]
      return [call, plain]
    })
  }
  return { ...language, controlKeywords: CONTROL_KEYWORDS, tokenizer: next }
}

const loaders: Record<string, () => Promise<Definition>> = {
  typescript: () => import('../../../../node_modules/monaco-editor/esm/vs/languages/definitions/typescript/typescript.js'),
  javascript: () => import('../../../../node_modules/monaco-editor/esm/vs/languages/definitions/javascript/javascript.js')
}

/** TypeScript and JavaScript: the first time a file of the language opens, swap in a tokenizer that marks control keywords and calls. */
export function registerControlKeywords(monaco: Monaco): void {
  for (const [id, load] of Object.entries(loaders)) {
    monaco.languages.onLanguage(id, () => {
      void load().then(({ language, conf }) => {
        monaco.languages.setLanguageConfiguration(id, conf as never)
        monaco.languages.setMonarchTokensProvider(id, withControlTokens(language) as never)
      })
    })
  }
}
