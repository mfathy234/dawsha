/**
 * Represents a single step in a terminal replay sequence.
 */
export type Step = { write: string } | { writeBase64: string } | { resize: { cols: number; rows: number } }

/**
 * Represents the cursor position in the terminal.
 */
export interface Cursor {
  row: number
  col: number
}

/**
 * Represents a complete replay fixture definition.
 */
export interface Fixture {
  name: string
  cols: number
  rows: number
  steps: Step[]
  expect: { lines: string[]; cursor: Cursor }
}

const STEP_RULE = 'must have exactly one of write (string), writeBase64 (string) or resize ({ cols, rows } positive integers)'

/**
 * Error thrown during fixture parsing and validation.
 */
export class FixtureError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'FixtureError'
  }
}

/**
 * Validates and parses a raw input into a Fixture object, returning a deep copy.
 * @throws FixtureError if validation fails.
 */
export function parseFixture(input: unknown): Fixture {
  if (typeof input !== 'object' || input === null || Array.isArray(input)) {
    throw new FixtureError('fixture: must be an object')
  }

  const data = input as Record<string, unknown>

  const name = data.name
  if (typeof name !== 'string' || name.length === 0) {
    throw new FixtureError('name: must be a non-empty string')
  }

  const cols = data.cols
  if (typeof cols !== 'number' || !Number.isInteger(cols) || cols <= 0) {
    throw new FixtureError('cols: must be a positive integer')
  }

  const rows = data.rows
  if (typeof rows !== 'number' || !Number.isInteger(rows) || rows <= 0) {
    throw new FixtureError('rows: must be a positive integer')
  }

  const stepsRaw = data.steps
  if (!Array.isArray(stepsRaw)) {
    throw new FixtureError('steps: must be an array')
  }

  const steps: Step[] = []
  for (let i = 0; i < stepsRaw.length; i++) {
    const s = stepsRaw[i]
    if (typeof s !== 'object' || s === null || Array.isArray(s)) {
      throw new FixtureError(`steps[${i}]: ${STEP_RULE}`)
    }

    const keys = Object.keys(s)
    if (keys.length !== 1) {
      throw new FixtureError(`steps[${i}]: ${STEP_RULE}`)
    }

    const key = keys[0]
    let validStep = false

    if (key === 'write') {
      const val = (s as Record<string, unknown>).write
      if (typeof val === 'string') {
        steps.push({ write: val })
        validStep = true
      }
    } else if (key === 'writeBase64') {
      const val = (s as Record<string, unknown>).writeBase64
      if (typeof val === 'string') {
        steps.push({ writeBase64: val })
        validStep = true
      }
    } else if (key === 'resize') {
      const r = (s as Record<string, unknown>).resize
      if (typeof r === 'object' && r !== null && !Array.isArray(r)) {
        const res = r as Record<string, number>
        if (
          typeof res.cols === 'number' && Number.isInteger(res.cols) && res.cols > 0 &&
          typeof res.rows === 'number' && Number.isInteger(res.rows) && res.rows > 0
        ) {
          steps.push({ resize: { cols: res.cols, rows: res.rows } })
          validStep = true
        }
      }
    }

    if (!validStep) {
      throw new FixtureError(`steps[${i}]: ${STEP_RULE}`)
    }
  }

  const expectRaw = data.expect
  if (typeof expectRaw !== 'object' || expectRaw === null || Array.isArray(expectRaw)) {
    throw new FixtureError('expect: must be an object')
  }

  const lines = (expectRaw as Record<string, unknown>).lines
  if (!Array.isArray(lines) || !lines.every((l): l is string => typeof l === 'string') ) {
    throw new FixtureError('expect.lines: must be an array of strings')
  }

  const cursor = (expectRaw as Record<string, unknown>).cursor
  if (typeof cursor !== 'object' || cursor === null || Array.isArray(cursor)) {
    throw new FixtureError('expect.cursor: must have non-negative integer row and col')
  }

  const cr = (cursor as Record<string, number>).row
  const cc = (cursor as Record<string, number>).col
  if (
    typeof cr !== 'number' || !Number.isInteger(cr) || cr < 0 ||
    typeof cc !== 'number' || !Number.isInteger(cc) || cc < 0
  ) {
    throw new FixtureError('expect.cursor: must have non-negative integer row and col')
  }

  return {
    name,
    cols,
    rows,
    steps,
    expect: {
      lines: [...lines],
      cursor: { row: cr, col: cc },
    },
  }
}

/**
 * Converts a step into its raw byte representation.
 * @returns Uint8Array of bytes or null for resize steps.
 */
export function stepBytes(step: Step): Uint8Array | null {
  if ('write' in step) {
    return new TextEncoder().encode(step.write)
  }
  if ('writeBase64' in step) {
    const buf = Buffer.from(step.writeBase64, 'base64')
    return new Uint8Array(buf)
  }
  return null
}
