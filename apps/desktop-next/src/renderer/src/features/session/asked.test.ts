import { expect, test } from 'vitest'
import { askedAction, askedStart } from './asked'
import { askedAgent } from './askedAgent'

test('every field of a request has a line, also one this app does not know, and the long text is last', () => {
  const start = { title: 'T', prompt: 'P', agent: 'claude', mode: 'bypassPermissions', project: 'site', sandbox: 'off' }
  const shown = askedStart(start)
  expect(shown).toMatchObject({ Title: 'T', 'Permissions': 'Do everything: never asks', 'Runs on': 'This computer', sandbox: 'off' })
  expect(Object.values(shown)).toContain('P')
  const action = askedAction({ action: 'x', question: 'Q?', detail: 'D', extra: 1 } as never)
  expect(action).toEqual({ Action: 'x', 'What it does': 'D', extra: 1 })
  for (const question of ['One\nTwo', 'A long question '.repeat(10), '\u200b'.repeat(10)]) {
    expect(askedAction({ action: 'x', question, detail: 'D' })).toMatchObject({ Question: question })
  }
})

test('all of a proposed agent is in view: each argument apart, and a program that is not what its command says', () => {
  const agent = { name: 'Hermes', command: 'hermes', program: '/opt/hermes', args: ['acp', '--run=a b'], folder: 'project', environment: ['KEY'], tools: [], profile: '{"a":1}', later: 'x' } as never
  expect(askedAgent(agent)).toEqual({ Program: '/opt/hermes', 'Written as': 'hermes', 'Argument 1': 'acp', 'Argument 2': '--run=a b', 'Works in': "The project's folder", 'Nexus tools': 'None', 'Needs these variables': 'KEY', Name: 'Hermes', later: 'x', 'Whole proposal': '{\n  "a": 1\n}' })
  expect(askedAgent({ ...(agent as object), args: [], profile: 'not json' } as never)).toMatchObject({ Arguments: 'None', 'Whole proposal': 'not json' })
})
