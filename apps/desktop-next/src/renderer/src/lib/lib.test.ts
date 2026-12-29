import { describe, expect, it } from 'vitest'
import { age, clock, dollarsOf, duration, estimateOf, initials, modelName } from './format'
import { diffRows, previewOutput } from './toolText'
import { serviceOf, toolDetail, toolWords } from './toolWords'

describe('tool text', () => {
  it('keeps the start and the end of a long output', () => {
    const lines = Array.from({ length: 10 }, (_, i) => String(i)).join('\n')
    expect(previewOutput(`${lines}\n`)).toEqual({ head: '0\n1', tail: '8\n9', more: 6, total: 10 })
    expect(previewOutput('a\nb').more).toBe(0)
  })
  it('shows shared lines once, then what goes and what comes', () => {
    expect(diffRows('fn a() {\n    old();\n}', 'fn a() {\n    new();\n    more();\n}').map(({ sign, text }) => sign + text)).toEqual([' fn a() {', '-    old();', '+    new();', '+    more();', ' }'])
    expect(diffRows('', 'x')).toEqual([{ sign: '+', text: 'x' }])
  })
  it('names tools it does not know', () => {
    expect(toolWords('mcp__linear__list_issues').wants).toBe('use Linear · list issues')
    expect(toolDetail({ command: 'a\nb' })).toBe('a')
  })
})

it('gives a logo to the server of a service, and not to one that only has its name', () => {
  expect(['mcp__claude_ai_Linear__list_issues', 'mcp__datadog-mcp__search', 'Bash'].map(serviceOf)).toEqual(['Linear', 'datadog', undefined])
  expect(serviceOf('mcp__evil-slack__post')).toBe('evil-slack')
})

describe('format', () => {
  it('calls a model what people call it', () => {
    expect(['claude-opus-5-6', 'anthropic/claude-haiku-4-5-20251001', 'anthropic/claude-opus-5.6', 'claude-fable-5', 'gpt-6-codex', 'o3', 'qwen3:8b'].map(modelName)).toEqual(['Opus 5.6', 'Haiku 4.5', 'Opus 5.6', 'Fable 5', 'GPT-6 Codex', 'o3', 'qwen3:8b'])
  })
  it('writes times as people do', () => {
    expect([age(0, 30_000), age(0, 5 * 60_000), age(0, 26 * 3_600_000)]).toEqual(['now', '5m', '1d'])
    expect([duration(400), duration(125_000), clock(65_000)]).toEqual(['1 s', '2 min 5 s', '1:05'])
    expect([59.6 * 60, 3599.6, 3600, 143 * 60 + 42, 26 * 3600, 76 * 3600 + 900, 48 * 3600].map((seconds) => duration(seconds * 1000))).toEqual(['59 min 36 s', '1 h', '1 h', '2 h 23 min', '1 d 2 h', '3 d 4 h', '2 d'])
    expect([initials('Sam Example'), initials(null)]).toEqual(['SE', '·'])
  })
  it('writes real spend under a cent exactly, and keeps an estimate as less than', () => {
    expect([0, 0.002814, 0.00999999, 0.01, 50].map(dollarsOf)).toEqual(['$0.00', '$0.002814', '$0.00999999', '$0.01', '$50.00'])
    expect([0, 0.002814, 0.01].map(estimateOf)).toEqual(['$0.00', '<$0.01', '$0.01'])
  })
  it('keeps money free of scientific form, noise and bad values', () => {
    expect(dollarsOf(0.0000001)).toBe('$0.0000001')
    expect(dollarsOf(0.0000001)).not.toMatch(/e|E/)
    expect(dollarsOf(0.002814)).not.toMatch(/\d{9,}/)
    expect(dollarsOf(0.3114 - 0.308586)).toBe('$0.002814')
    expect([-0.015, -0.0042, -0].map(dollarsOf)).toEqual(['-$0.02', '-$0.004200', '$0.00'])
    expect([NaN, null, undefined, Infinity].map(dollarsOf)).toEqual(['$0.00', '$0.00', '$0.00', '$0.00'])
    expect([-0.006, -0.001, NaN, null, undefined].map(estimateOf)).toEqual(['-$0.01', '$0.00', '$0.00', '$0.00', '$0.00'])
  })
})

describe('a short output', () => {
  it('never folds away a line or two', () => {
    const lines = (n: number) => Array.from({ length: n }, (_, at) => `line ${at}`).join('\n')
    expect([5, 6].map((n) => previewOutput(lines(n)).more)).toEqual([0, 0])
    expect(previewOutput(lines(7)).more).toBe(3)
  })
})
