import { describe, expect, it } from 'vitest'
import { choose, foundGroups, foundIds, foundWrites, pick, unlisted, writeGroups } from './connectorWrites'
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

describe('what a search shows', () => {
  const abilities = [
    write('jira_issue_create'),
    write('jira_issue_update'),
    write('jira_issue_delete'),
    write('jira_sprint_create'),
    write('jira_sprint_delete'),
    read('jira_issue_list'),
  ]
  const names: Record<string, string> = {
    jira_issue_create: 'Create an issue',
    jira_issue_update: 'Update an issue',
    jira_issue_delete: 'Delete an issue',
    jira_sprint_create: 'Create a sprint',
    jira_sprint_delete: 'Delete a sprint',
  }
  const nameOf = (id: string) => names[id] ?? id

  it('finds a change by its name or id, and keeps all for a blank search', () => {
    expect(foundWrites(abilities, 'sprint', nameOf).map((a) => a.id)).toEqual(['jira_sprint_create', 'jira_sprint_delete'])
    expect(foundWrites(abilities, 'jira_issue_delete', nameOf).map((a) => a.id)).toEqual(['jira_issue_delete'])
    expect(foundWrites(abilities, '', nameOf)).toEqual(abilities)
    expect(foundWrites(abilities, '  ', nameOf)).toEqual(abilities)
  })

  it('hides groups with nothing found and keeps the rest', () => {
    const groups = writeGroups('jira', abilities)
    expect(foundGroups(groups, 'issue', nameOf).map((g) => [g.name, g.writes.map((a) => a.id)])).toEqual([['Issue', ['jira_issue_create', 'jira_issue_update', 'jira_issue_delete']]])
    expect(foundGroups(groups, '', nameOf).map((g) => g.name)).toEqual(['Issue', 'Sprint'])
    expect(foundGroups(groups, 'nothing', nameOf)).toEqual([])
  })

  it('filters permissions no longer listed', () => {
    expect(foundIds(['jira_issue_delete', 'jira_sprint_delete'], 'issue', nameOf)).toEqual(['jira_issue_delete'])
    expect(foundIds(['jira_issue_delete'], 'old', nameOf)).toEqual([])
    expect(foundIds(['jira_issue_delete'], '', nameOf)).toEqual(['jira_issue_delete'])
  })

  it('All and a group checkbox during a search change only what shows', () => {
    const groups = foundGroups(writeGroups('jira', abilities), 'create', nameOf)
    const shown = groups.flatMap((g) => g.writes.map((a) => a.id))
    const hidden = abilities.filter((a) => a.changes && !shown.includes(a.id)).map((a) => a.id)
    expect(shown).toEqual(['jira_issue_create', 'jira_sprint_create'])
    expect(hidden).toEqual(['jira_issue_update', 'jira_issue_delete', 'jira_sprint_delete'])
    const saved = [{ connector: 'jira', operation: 'jira_issue_update' }]
    const was = new Set(['jira_issue_update'])
    const all = pick(was, shown, true)
    expect([...all].sort()).toEqual(['jira_issue_create', 'jira_issue_update', 'jira_sprint_create'])
    expect([...was]).toEqual(['jira_issue_update'])
    expect(choose('jira', saved, all, abilities).removed).toEqual([])
    expect(choose('jira', saved, all, abilities).added).toEqual(['jira_issue_create', 'jira_sprint_create'])
    const none = pick(all, shown, false)
    expect([...none]).toEqual(['jira_issue_update'])
    const groupIds = groups[0]!.writes.map((a) => a.id)
    const oneGroup = pick(was, groupIds, true)
    expect([...oneGroup].sort()).toEqual(['jira_issue_create', 'jira_issue_update'])
    expect([...pick(oneGroup, groupIds, false)]).toEqual(['jira_issue_update'])
  })
})
