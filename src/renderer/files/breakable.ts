const BREAK_AFTER = /([._/\\:-])/
const WORD_JOIN = /(?<=[a-z0-9])(?=[A-Z])/

export function breakPoints(text: string): string[] {
  return text.split(BREAK_AFTER).flatMap((part, index, parts) => (index % 2 === 1 || !part ? [part] : part.split(WORD_JOIN))).reduce<string[]>((out, part) => {
    if (BREAK_AFTER.test(part) && part.length === 1 && out.length > 0) out[out.length - 1] += part
    else out.push(part)
    return out
  }, [])
}

export function breakable(text: string): Array<string | HTMLElement> {
  return breakPoints(text).flatMap((part, index) => (index === 0 ? [part] : [document.createElement('wbr'), part]))
}
