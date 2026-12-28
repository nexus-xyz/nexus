import { describe, expect, it } from 'vitest'
import { choose, unlisted, writeGroups } from './connectorWrites'
import type { Ability } from '@shared/rest/connections'

const write = (id: string): Ability => ({ id, changes: true, kind: 'change', title: '', full: id })
const read = (id: string): Ability => ({ id, changes: false, kind: 'read', title: '', full: id })

describe('how changes are grouped', () => {
  it('groups only changes, the largest group first', () => {
    const groups = writeGroups('git', [write('git_tag_add'), write('git_issue_create'), write('git_issue_edit'), read('git_issue_list')])
    expect(groups.map((g) => [g.name, g.writes.length])).toEqual([['Issue', 2], ['Tag', 1]])
  })
})

describe('what a choice saves', () => {
  const saved = [{ connector: 'archive', operation: 'old' }, { connector: 'files', operation: 'save' }, { connector: 'files', operation: 'gone' }]
  const now = [read('list'), write('save'), write('rename')]
  it('keeps other connectors and what is no longer listed', () => {
    const { added, removed, writes } = choose('files', saved, new Set(['save', 'gone', 'rename']), now)
    expect([added, removed]).toEqual([['rename'], []])
    expect(writes).toEqual([...saved, { connector: 'files', operation: 'rename' }])
  })
  it('takes away what is no longer listed, and never adds what is not a change listed now', () => {
    expect(unlisted('files', saved, now)).toEqual(['gone'])
    expect(unlisted('files', saved, [])).toEqual(['save', 'gone'])
    const { added, removed, writes } = choose('files', saved, new Set(['save', 'list', 'absent']), now)
    expect([added, removed]).toEqual([[], ['gone']])
    expect(writes).toEqual(saved.slice(0, 2))
  })
})
