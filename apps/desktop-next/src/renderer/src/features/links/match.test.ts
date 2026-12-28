import { expect, test } from 'vitest'
import { match } from './match'

const projects = [
  { id: 'p1', name: 'Web' },
  { id: 'p2', name: 'api' },
  { id: 'p3', name: 'api' },
]
test('a link picks the one project of that name, and always says that it went by the name', () => {
  expect(match('github.com/acme/web', projects)).toMatchObject({ project: 'p1', note: expect.stringContaining('has the same name') })
  expect(match('github.com/acme/api', projects).project).toBeUndefined()
  expect(match('github.com/acme/docs', projects)).toEqual({ missing: true, note: expect.stringContaining('no project here') })
})

test('a project that says it has the repository is picked without a word, whatever its name is', () => {
  expect(match('github.com/acme/web', [...projects, { id: 'p4', name: 'Shop', repositories: ['github.com/Acme/Web'] }])).toEqual({ project: 'p4' })
})
