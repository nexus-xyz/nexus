import { expect, test } from 'vitest'
import { emptyArrangement } from '@shared/view-models'
import { joinProjects, together, type ListedProject } from './join'

const cloud: ListedProject = { id: 'docs', name: 'Docs', org: 'acme', server: 'cloud' }
const folder: ListedProject = { id: 'here', name: 'Notes', server: 'local', repositories: ['github.com/Acme/docs'] }
const remote = { id: 'docs', repos: [{ name: 'acme/Docs' }] }

test('a project can have several folders, without changing any of their ids', () => {
  const other = { ...folder, id: 'two' }
  const projects = [folder, cloud, other]
  const { visible, aliases } = joinProjects(projects, [remote])
  expect(visible).toEqual([cloud])
  expect([...aliases]).toEqual([['here', 'docs'], ['two', 'docs']])
  expect(joinProjects(projects, []).visible).toBe(projects)
  expect(joinProjects([folder, other], [remote]).visible).toEqual([folder, other])
})

test('no guesses across organizations, stale links, missing remotes or several owners', () => {
  for (const change of [{ org: 'other' }, { cloud: 'gone' }, { repositories: undefined }, { repositories: ['git.example/acme/docs'] }]) {
    expect(joinProjects([cloud, { ...folder, ...change }], [remote]).aliases.size).toBe(0)
  }
  const both = [remote, { ...remote, id: 'also' }]
  expect(joinProjects([cloud, folder], both).aliases.size).toBe(0)
  expect(joinProjects([cloud, { ...folder, cloud: 'docs' }], both).aliases.get('here')).toBe('docs')
})

test('pins and order follow a folder, leaving sections, archive and saved choices alone', () => {
  const saved = { ...emptyArrangement(), pinnedProjects: ['here'], groupOrder: ['gw:here', 'section:a', 'gw:docs'], sessionOrder: { 'gw:here': ['b', 'a'], 'gw:docs': ['c'] }, inSection: { d: 'a' } }
  const view = together(saved, new Map([['here', 'docs']]))
  expect(view.pinnedProjects).toEqual(['docs'])
  expect(view.groupOrder).toEqual(['gw:docs', 'section:a'])
  expect(view.sessionOrder['gw:docs']).toEqual(['c', 'b', 'a'])
  expect(view.inSection).toBe(saved.inSection)
  expect(saved.pinnedProjects).toEqual(['here'])
  expect(together(saved, new Map())).toBe(saved)
})

test('a shared remote waits for a decision, then only that project owns the folder', () => {
  const projects = [cloud, { ...cloud, id: 'also' }, folder]
  const both = [remote, { ...remote, id: 'also' }]
  expect(joinProjects(projects, both).candidates.get('also')).toEqual([folder])
  const picked = joinProjects(projects, both, { also: folder.id })
  expect(picked.aliases.get(folder.id)).toBe('also')
  expect(picked.candidates.has('docs')).toBe(false)
})
