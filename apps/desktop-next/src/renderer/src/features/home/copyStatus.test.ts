import { expect, test } from 'vitest'
import { inUse, progress } from './copyStatus'

test('offers a worktree only for an active session in the same folder', () => {
  const row = { busy: true, project: 'p', where: { kind: 'local' } }
  expect(inUse([{ row }], 'p')).toBe(true)
  expect(inUse([{ row }], 'q')).toBe(false)
  for (const change of [{ busy: false }, { where: { kind: 'cloud' } }, { details: { worktree: {} } }]) {
    expect(inUse([{ row: { ...row, ...change } as typeof row }], 'p')).toBe(false)
  }
})

test('reports the current repository and stage, even at zero percent', () => {
  expect(progress({ id: 'a', source: 'docs', state: 'running', stage: 'Receiving objects', percent: 0, repositories: [{ source: 'acme/a', state: 'done' }, { source: 'acme/b', state: 'running' }] })).toBe('acme/b · Receiving objects · 0%')
})
