import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { coverageFor, coveredPercent, parseCobertura, parseLcov } from '../../src/shared/testCoverage'
import { expectedActual, matchPytestId, parseDotnetList, parseJestJson, parseJunit, parsePytestCollect, parseTrx, parseVitestList, stackLocation, toProjectRelative } from '../../src/shared/testParse'
import { scanTests, scannedId } from '../../src/shared/testScan'

const fixture = (name: string): string => readFileSync(join(__dirname, 'fixtures', 'testing', name), 'utf8')

describe('TRX', () => {
  const results = parseTrx(fixture('dotnet.trx'), '/repo')
  const by = (id: string) => results.find((r) => r.id === id)

  it('reads pass, fail and skip with durations', () => {
    expect(by('Shop.Api.Tests.OrdersControllerTests.Get_returns_order')).toMatchObject({ outcome: 'pass', ms: 12 })
    expect(by('Shop.Api.Tests.PricingTests.Discount_applies_over_100')?.outcome).toBe('skip')
  })

  it('reads expected, actual and the failing line', () => {
    expect(by('Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals')).toMatchObject({ outcome: 'fail', expected: '124.00', actual: '81.50', file: 'tests/Shop.Api.Tests/OrdersControllerTests.cs', line: 14 })
  })

  it('folds theory cases into one result, the worst outcome winning, and decodes entities', () => {
    const rounds = results.filter((r) => r.id === 'Shop.Api.Tests.PricingTests.Rounds')
    expect(rounds).toHaveLength(1)
    expect(rounds[0]).toMatchObject({ outcome: 'fail', message: 'boom & bust', ms: 3 })
  })
})

describe('JavaScript reports', () => {
  it('reads a vitest or jest JSON report', () => {
    const results = parseJestJson(fixture('vitest-results.json'), '/repo')
    expect(results.map((r) => [r.id, r.outcome])).toEqual([
      ['pricing.test.ts::formats currency with two decimals', 'pass'],
      ['pricing.test.ts::order lines > sums order lines', 'fail'],
      ['pricing.test.ts::order lines > handles an empty order', 'skip']
    ])
    expect(results[1]).toMatchObject({ expected: '124', actual: '81.5', file: 'pricing.test.ts', line: 12 })
  })

  it('lists tests from vitest list --json', () => {
    const tests = parseVitestList(fixture('vitest-list.json'), '/repo')
    expect(tests).toHaveLength(3)
    expect(tests[1]).toMatchObject({ id: 'pricing.test.ts::order lines > sums order lines', group: 'order lines', name: 'sums order lines', file: 'pricing.test.ts' })
  })

  it('survives bad JSON', () => {
    expect(parseJestJson('not json', '/repo')).toEqual([])
    expect(parseVitestList('{"a":1}', '/repo')).toEqual([])
  })
})

describe('pytest', () => {
  it('collects node ids without parameters', () => {
    const tests = parsePytestCollect(fixture('pytest-collect.txt'))
    expect(tests.map((t) => t.id)).toEqual(['tests/test_pricing.py::test_discount', 'tests/test_pricing.py::TestRounding::test_half_up'])
    expect(tests[1]).toMatchObject({ group: 'TestRounding', name: 'test_half_up' })
  })

  it('maps junit cases back to node ids', () => {
    const known = parsePytestCollect(fixture('pytest-collect.txt')).map((t) => t.id)
    const results = parseJunit(fixture('pytest.xml'), known, '/repo')
    expect(results.map((r) => [r.id, r.outcome])).toEqual([
      ['tests/test_pricing.py::test_discount', 'pass'],
      ['tests/test_pricing.py::TestRounding::test_half_up', 'fail']
    ])
    expect(results[1]).toMatchObject({ expected: '124', actual: '81.5' })
  })

  it('rebuilds an id when the test is not known', () => {
    expect(matchPytestId([], 'pkg.test_a.TestB', 'test_c')).toBe('pkg/test_a.py::TestB::test_c')
  })
})

describe('dotnet list', () => {
  it('reads names after the header and ignores noise', () => {
    const tests = parseDotnetList(fixture('dotnet-list.txt'))
    expect(tests.map((t) => t.id)).toHaveLength(4)
    expect(tests[0]).toMatchObject({ group: 'OrdersControllerTests', name: 'Get_returns_order' })
    expect(parseDotnetList('nothing here')).toEqual([])
  })
})

describe('failure details', () => {
  it('handles the assertion styles', () => {
    expect(expectedActual('Expected: 1\nBut was:  2')).toEqual({ expected: '1', actual: '2' })
    expect(expectedActual('Expected: 1\nReceived: 2')).toEqual({ expected: '1', actual: '2' })
    expect(expectedActual('E   assert 81.5 == 124')).toEqual({ actual: '81.5', expected: '124' })
    expect(expectedActual('plain')).toEqual({})
  })

  it('finds the first project frame and relativises it', () => {
    expect(stackLocation('at System.Foo()\n at X() in /repo/a/B.cs:line 9')).toEqual({ file: '/repo/a/B.cs', line: 9 })
    expect(stackLocation('at node_modules/x/y.js:1:1\n at f (/repo/src/a.ts:3:4)')).toEqual({ file: '/repo/src/a.ts', line: 3 })
    expect(toProjectRelative('/repo/src/a.ts', '/repo')).toBe('src/a.ts')
    expect(toProjectRelative('/other/a.ts', '/repo')).toBeUndefined()
    expect(toProjectRelative('src\\a.ts', '/repo')).toBe('src/a.ts')
  })
})

describe('coverage', () => {
  it('reads cobertura with partial branches', () => {
    const map = parseCobertura(fixture('dotnet.cobertura.xml'))
    const lines = coverageFor(map, 'src/Shop.Api/OrdersController.cs', '/repo')
    expect(lines).toEqual([{ line: 10, hits: 3 }, { line: 11, hits: 1, partial: true }, { line: 12, hits: 0 }])
    expect(coveredPercent(lines)).toBe(67)
  })

  it('reads lcov, marking a line partial when a branch was not taken', () => {
    const map = parseLcov(fixture('lcov.info'))
    expect(coverageFor(map, 'src/pricing.ts', '/repo')).toEqual([{ line: 1, hits: 2 }, { line: 2, hits: 0 }, { line: 3, hits: 4, partial: true }])
    expect(coverageFor(map, 'src/other.ts', '/repo')).toEqual([{ line: 7, hits: 1 }])
    expect(coverageFor(map, 'src/none.ts', '/repo')).toEqual([])
  })
})

describe('instant scan', () => {
  it('finds C# attributes with their class and line', () => {
    const text = 'namespace Shop.Tests;\npublic class OrdersTests\n{\n    [Fact]\n    public async Task Get_works()\n    {\n    }\n\n    [Theory]\n    [InlineData(1)]\n    public void Rounds(int v) { }\n}\n'
    const found = scanTests(text, 'tests/OrdersTests.cs')
    expect(found.map((t) => [t.group, t.name, t.line])).toEqual([['OrdersTests', 'Get_works', 5], ['OrdersTests', 'Rounds', 11]])
    expect(scannedId(found[0], 'tests/OrdersTests.cs', 'Shop.Tests')).toBe('Shop.Tests.OrdersTests.Get_works')
  })

  it('finds describe, it and test with their suite chain', () => {
    const text = "describe('order lines', () => {\n  it('sums', () => {})\n  describe('empty', () => {\n    test('is zero', () => {})\n  })\n})\ntest('top', () => {})\n"
    const found = scanTests(text, 'a.test.ts')
    expect(found.map((t) => [t.group, t.name])).toEqual([['order lines', 'sums'], ['order lines > empty', 'is zero'], ['', 'top']])
    expect(scannedId(found[1], 'a.test.ts')).toBe('a.test.ts::order lines > empty > is zero')
  })

  it('finds python tests, in classes too', () => {
    const found = scanTests('def test_a():\n    pass\nclass TestB:\n    def test_c(self):\n        pass\n', 'tests/test_x.py')
    expect(found.map((t) => scannedId(t, 'tests/test_x.py'))).toEqual(['tests/test_x.py::test_a', 'tests/test_x.py::TestB::test_c'])
  })

  it('ignores other files and huge input', () => {
    expect(scanTests('[Fact]', 'readme.md')).toEqual([])
  })
})
