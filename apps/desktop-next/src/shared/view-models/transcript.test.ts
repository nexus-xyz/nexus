import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { earlierLabel, thoughtLabel, transcriptEntries, type TranscriptRow } from '../nexus-kit/protocol/steps'
import { answeredLabel, toolAsk, toolAskLine, toolDone, toolKind, toolNow, toolTarget, toolVerb, mcpTool } from '../nexus-kit/protocol/tool-words'

/* eslint-disable @typescript-eslint/no-explicit-any */
const fixture = (name: string): any => JSON.parse(readFileSync(new URL(`./fixtures/transcript/${name}.json`, import.meta.url), 'utf8'))

const row = (one: any): TranscriptRow =>
  typeof one !== 'string' ? { kind: 'call', ...one } : one === 'thought' || one === 'message' || one === 'other' ? { kind: one } : { kind: 'call', tool: one }

it('folds a transcript as the fixtures say', () => {
  const { cases, thoughts, earlier } = fixture('steps')
  for (const one of cases) {
    const got = transcriptEntries(one.rows.map(row)).map((entry) =>
      typeof entry === 'number' ? entry : JSON.parse(JSON.stringify({ card: entry.rows, label: entry.label, failed: entry.failed || undefined, parts: entry.parts.map((part) => (typeof part === 'number' ? part : { fold: part.rows, label: part.label, facts: part.facts })), earlier: entry.earlier })),
    )
    expect(got, one.name).toEqual(one.expect)
  }
  for (const one of thoughts) expect(thoughtLabel(one.ms)).toBe(one.expect)
  for (const one of earlier) expect(earlierLabel(one.steps)).toBe(one.expect)
})

it('words a tool call as the fixtures say', () => {
  const { tools, answers } = fixture('tools')
  for (const { name, tool, input, expect: want } of tools) {
    const { app, target = '', ...words } = want
    expect({ kind: toolKind(tool), verb: toolVerb(tool), done: toolDone(tool), now: toolNow(tool), ask: toolAsk(tool), askLine: toolAskLine(tool), target: toolTarget(input) }, name).toEqual({ ...words, target })
    expect(mcpTool(tool)?.app, name).toEqual(app)
  }
  for (const one of answers) expect(answeredLabel(one.tool, one.answer, one.moved)).toBe(one.expect)
})
