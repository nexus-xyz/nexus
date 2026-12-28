import { describe, expect, it } from 'vitest'
import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { isCommand, isShell, reconcile } from './terminals'

describe('terminal tabs', () => {
  it('drops gone shells, keeps splits and gives new ones a tab', () => {
    const layout = reconcile({ groups: [{ id: 'a', terminals: ['a', 'b'], direction: 'column' }, { id: 'c', terminals: ['c'], direction: 'row' }], active: 'c' }, ['b', 'd'])
    expect(layout.groups.map((g) => g.terminals)).toEqual([['b'], ['d']])
    expect(layout.groups[0]!.direction).toBe('column')
    expect(layout.active).toBe('d')
  })
})

it('takes a hidden shared shell for the person’s own, and a command for a command', () => {
  const made = (more: object) => ({ kind: 'command', driver: 'person', ...more }) as Terminal
  expect(isShell(made({}))).toBe(true)
  expect(isCommand(made({ command: 'npm test' }))).toBe(true)
  expect(isCommand(made({ record: true, command: 'ls' }))).toBe(true)
})
