// Records what Electron Dawsha does with Claude Code's visual-order Arabic, for the native port to match.
// Run: npx vitest run -c tests/perf/replay/vitest.record.config.ts
import { writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { test } from 'vitest'
import { logicalFromVisual, visualFromLogical } from '../../../src/shared/visualOrder'

const LOGICAL = [
  'مرحبا بالعالم',
  'السلام عليكم 123 and English',
  'Arabic: السلام عليكم',
  'رقم الطلب 4521 جاهز',
  'شغّل npm test ثم راجع النتيجة',
  'السعر: 25.50 ريال (تقريبا)',
  'plain english line',
  'hello مرحبا world',
  '١٢٣ أرقام عربية',
  'كلمة، وكلمة؛ وسؤال؟'
]
const VISUAL_LINES = [
  '● ملعلاب ابحرم',
  '  ⎿  ةجيتنلا عجار مث npm test لّغش',
  '│ ملاعلا ابحرم │',
  '> ابحرم',
  '    ريرقتلا زهاج'
]

test('record bidi fixtures', () => {
  const cases = [
    ...LOGICAL.map((input) => ({ input, visual: visualFromLogical(input), logical: logicalFromVisual(visualFromLogical(input)), from: 'logical' })),
    ...VISUAL_LINES.map((visual) => ({ visual, logical: logicalFromVisual(visual), from: 'visual' }))
  ]
  writeFileSync(resolve(__dirname, '../../fixtures/bidi/visual-order.json'), JSON.stringify({ cases }, null, 2) + '\n')
})
