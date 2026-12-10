import { StreamLanguage, type StreamParser } from '@codemirror/language'

const KEYWORDS = new Set(['query', 'mutation', 'subscription', 'fragment', 'on', 'type', 'input', 'enum', 'interface', 'union', 'scalar', 'schema', 'extend', 'directive', 'implements'])
const ATOMS = new Set(['true', 'false', 'null'])

const parser: StreamParser<null> = {
  startState: () => null,
  token(stream) {
    if (stream.eatSpace()) return null
    if (stream.match('#')) {
      stream.skipToEnd()
      return 'comment'
    }
    if (stream.match('"""')) {
      while (!stream.eol() && !stream.match('"""')) stream.next()
      return 'string'
    }
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return 'string'
    if (stream.match(/^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/)) return 'number'
    if (stream.match(/^\$[A-Za-z_]\w*/)) return 'variableName'
    if (stream.match(/^@[A-Za-z_]\w*/)) return 'meta'
    if (stream.match(/^[A-Za-z_]\w*/)) {
      const word = stream.current()
      return KEYWORDS.has(word) ? 'keyword' : ATOMS.has(word) ? 'atom' : 'propertyName'
    }
    stream.next()
    return 'punctuation'
  }
}

export const graphqlLanguage = StreamLanguage.define(parser)
