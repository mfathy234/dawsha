export const MASK_MAX_LENGTH = 120

const MASK = '[masked]'

const RULES: [RegExp, string][] = [
  [/\bhttps?:\/\/[^\s/@]+:[^\s/@]+@/gi, `https://${MASK}@`],
  [/\bBearer\s+\S+/gi, `Bearer ${MASK}`],
  [/\bBasic\s+[A-Za-z0-9+/=._~-]{8,}/g, `Basic ${MASK}`],
  [/\b((?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret)["']?)(\s*[:=]\s*)(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|[^\s"'&,}]+)/gi, `$1$2${MASK}`],
  [/(--(?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret))\s+(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|\S+)/gi, `$1 ${MASK}`],
  [/\bsk-[A-Za-z0-9_-]{16,}/g, `sk-${MASK}`],
  [/\b[0-9a-fA-F]{24,}\b/g, MASK],
  [/\b(?=[A-Za-z0-9+/]*\d)(?=[A-Za-z0-9+/]*[A-Za-z])[A-Za-z0-9+/]{24,}={0,2}/g, MASK]
]

/** Hides obvious secrets in any amount of text, without cutting it. */
export const maskSecretsFull = (text: string): string => RULES.reduce((out, [pattern, replacement]) => out.replace(pattern, replacement), text)

/** Hides obvious secrets in a line of activity text, then cuts it to MASK_MAX_LENGTH characters. */
export function maskSecrets(text: string): string {
  const masked = maskSecretsFull(text)
  return masked.length > MASK_MAX_LENGTH ? `${masked.slice(0, MASK_MAX_LENGTH - 1)}…` : masked
}
