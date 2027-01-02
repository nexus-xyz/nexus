import { expect, test, vi } from 'vitest'
import { readLinked, readProject, readSetup } from '@shared/rest/projects/calls'
import { addPlan, canJoin, namedIn, notesOf, copiesOf, runSteps, secretNameOf, secretNameOk, setupPrompt, setupWords, type Step, stepsOf, recentFirst, suggestedName } from './words'

test("a repository's key comes from GitHub's id, wherever the answer has it", () => {
  const read = readLinked({ repositories: [{ id: '77:9002', fullName: 'acme/web' }, { githubId: 5, fullName: 'acme/api' }, { id: 'odd', fullName: 'acme/none' }] })
  expect(read).toEqual([{ key: 'github:5', name: 'acme/api' }, { key: 'github:9002', name: 'acme/web' }])
})

test('a project says no more than Gateway does: no role is no admin', () => {
  expect(readProject({ id: 'p', name: 'Web' })).toEqual({ id: 'p', name: 'Web', personal: false, admin: false, repos: [] })
})

test('a setup says how its check went', () => {
  const words = (answer: object) => setupWords(readSetup({ currentVersion: 5, ...answer }), 'yesterday')
  expect(words({ status: 'failed', failedStep: 'pnpm i' }).detail).toBe('Version 5 failed at “pnpm i”.')
  expect(words({ status: 'failed', failedCode: 'github_connection_required' }).label).toBe('Not checked')
  expect(words({ status: 'ok', verifiedCommit: '4f2a91c77be0' }).detail).toBe('Version 5 passed on a clean cloud machine yesterday, at commit 4f2a91c.')
  expect(words({ status: 'new-word' }).label).toBe('Not checked yet')
})

test('secret names', () => {
  expect(secretNameOf('sentry dsn-2')).toBe('SENTRY_DSN_2')
  expect(['A1', '_X', '1X', 'a', ''].map(secretNameOk)).toEqual([true, true, false, false, false])
})

test('an admin of the organization and a member are not offered', () => {
  const person = (id: string, orgAdmin = false) => ({ kind: 'user' as const, id, name: id, detail: '', orgAdmin })
  expect(canJoin([person('a'), person('b', true), person('c')], [{ kind: 'user', id: 'c', role: 'member', slug: '' }]).map(({ id }) => id)).toEqual(['a'])
})

const repo = { key: 'github:1', name: 'acme/web' }
const person = { kind: 'user' as const, id: 'u', name: 'Kim', role: 'member' as const }

test('a personal project gets no members', () => {
  expect(stepsOf({ name: 'x', description: '', personal: true, repos: [repo], people: [person] }).map(({ kind }) => kind)).toEqual(['create', 'repo'])
})

test('a description is saved right after the project is made, and an empty one is not sent', () => {
  const draft = { name: 'x', personal: false, repos: [], people: [] }
  expect(stepsOf({ ...draft, description: ' The site. ' })).toEqual([{ kind: 'create' }, { kind: 'describe', text: 'The site.' }])
  expect(stepsOf({ ...draft, description: '  ' })).toEqual([{ kind: 'create' }])
})

test('one part that fails leaves the project, and only that part to try again', async () => {
  const run = vi.fn(async (step: Step) => {
    if (step.kind === 'create') return 'prj_1'
    if (step.kind === 'repo') throw new Error('Not linked.')
  })
  const done = await runSteps(stepsOf({ name: 'x', description: '', personal: false, repos: [repo], people: [person] }), undefined, run, () => {})
  expect(done).toEqual({ project: 'prj_1', left: [{ kind: 'repo', repo }], error: 'Not linked.' })
  expect(run).toHaveBeenLastCalledWith({ kind: 'person', person }, 'prj_1')
})

test('nothing else runs when the project is not made', async () => {
  const run = vi.fn(async () => Promise.reject(new Error('Taken.')))
  const steps = stepsOf({ name: 'x', description: '', personal: false, repos: [repo], people: [] })
  expect(await runSteps(steps, undefined, run, () => {})).toEqual({ project: undefined, left: steps, error: 'Taken.' })
  expect(run).toHaveBeenCalledTimes(1)
})

const shared = (name: string, ...repos: string[]) => ({ id: name, name, personal: false, admin: true, repos: repos.map((repo) => ({ key: repo, name: repo, base: '' })) })
const here = (name: string, ...repositories: string[]) => ({ id: name, name, repositories })
const linked = [{ key: 'github:1', name: 'Acme/Web' }, { key: 'github:2', name: 'acme/docs' }]

test('adding to the organization says what happens to each folder, and never guesses', () => {
  const plan = addPlan([here('notes'), here('old', 'github.com/ana/old'), here('docs', 'github.com/acme/docs'), here('web', 'github.com/acme/web'), here('web 2', 'github.com/acme/web'), here('lab', 'gitlab.com/acme/lab')], [shared('Handbook', 'acme/docs')], linked, 'Acme')
  expect(plan.map(({ name, says }) => `${name}: ${says}`)).toEqual([
    'web: New project with Acme/Web',
    "notes: Can't add: it has no repository on the web",
    "old: Can't add: ana/old isn't linked to Acme",
    'docs: Already in Handbook',
    'web 2: Same repository as web',
    "lab: Can't add: gitlab.com/acme/lab isn't linked to Acme",
  ])
  expect(plan.filter(({ repo }) => repo)).toHaveLength(1)
})

test('a folder is a copy by any of its repositories, whatever the case', () => {
  const fork = here('fork', 'github.com/ana/web', 'github.com/acme/web')
  expect(copiesOf('Acme/Web', [fork, here('x', 'gitlab.com/acme/web'), here('y')])).toEqual([fork])
})

test('a session about the setup gets the script and the step that failed', () => {
  const project = shared('Web', 'acme/web')
  expect(setupPrompt(project, { status: 'failed', script: 'npm ci\nnpm run migrate', failedStep: 'npm run migrate' })).toMatch(/failed at `npm run migrate`[^]*```bash\nnpm ci\nnpm run migrate\n```/)
  expect(setupPrompt(project, { status: 'ok', script: 'npm ci', failedStep: '' })).toContain('Draft a change')
  expect(setupPrompt(project, { status: 'unknown', script: '', failedStep: '' })).toContain('acme/web')
})

const repos = [
  { key: 'github:1', name: 'acme/api' },
  { key: 'github:2', name: 'acme/docs' },
  { key: 'github:3', name: 'Acme/Web' },
]
test('lists the repositories worked in last first, the others as they came', () => {
  const projects = [
    { id: 'cloud', repos: [{ key: 'github:2' }] },
    { id: 'folder', repositories: ['github.com/acme/web'] },
  ]
  const sessions = [
    { project: 'cloud', createdAt: '2026-12-01T00:00:00Z' },
    { project: 'folder', createdAt: '2026-11-01T00:00:00Z', actedAt: '2026-12-02T00:00:00Z' },
  ]
  expect(recentFirst(repos, projects, sessions).map(({ name }) => name)).toEqual(['Acme/Web', 'acme/docs', 'acme/api'])
  expect(recentFirst(repos, projects, [])).toEqual(repos)
})
test('takes its name from the first repository, whole where a project has the short one', () => {
  expect(suggestedName(repos[0], [])).toBe('api')
  expect(suggestedName(repos[0], [{ name: 'api' }])).toBe('acme/api')
  expect(suggestedName(undefined, [])).toBe('')
})

test('a setup script names a secret only as a whole variable', () => {
  expect(namedIn('npm ci --token "$NPM_TOKEN"', 'NPM_TOKEN')).toBe(true)
  expect(namedIn('echo ${SENTRY_DSN} > .env', 'SENTRY_DSN')).toBe(true)
  expect(namedIn('echo $NPM_TOKEN_OLD', 'NPM_TOKEN')).toBe(false)
  expect(namedIn('NPM_TOKEN is read by npm itself', 'NPM_TOKEN')).toBe(false)
})

test("a project's notes are those of its repositories, by name or by key", () => {
  const notes = [
    { id: 'a', place: { kind: 'repository', repository: 'github.com/acme/docs' }, placeName: null },
    { id: 'b', place: { kind: 'repository', repository: 'x' }, placeName: 'Acme/API' },
    { id: 'c', place: { kind: 'everywhere' } },
    { id: 'd', place: { kind: 'repository', repository: 'github.com/acme/docs-old' }, placeName: 'acme/docs-old' },
  ]
  expect(notesOf([{ name: 'acme/docs' }, { name: 'acme/api' }], notes).map(({ id }) => id)).toEqual(['a', 'b'])
})
