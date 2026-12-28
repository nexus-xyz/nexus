import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import { expect, test, vi } from 'vitest'

interface Row { id: string; name: string; personal: boolean; admin: boolean; repos: { key: string }[] }
const gateway = { rows: [] as Row[], made: 0, fails: undefined as { on: string; error: Error; after?: boolean } | undefined }
const doIt: Record<string, (args: { name: string; project: string; repo: string; personal: boolean }) => unknown> = {
  'projects.all': () => structuredClone(gateway.rows),
  'projects.linkedRepos': () => structuredClone(repos),
  'projects.create': ({ name, personal }) => {
    if (gateway.rows.some((one) => one.name === name)) throw new CallError('refused', 'Taken.', { code: 'name_taken', type: 'invalid_request_error', message: 'Taken.' } as never)
    const row = { id: `prj_${++gateway.made}`, name, personal, admin: true, repos: [] }
    gateway.rows.push(row)
    return row
  },
  'projects.setRepo': ({ project, repo }) => void gateway.rows.find(({ id }) => id === project)!.repos.push({ key: repo }),
  'projects.delete': ({ project }) => void (gateway.rows = gateway.rows.filter(({ id }) => id !== project)),
}
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: {} }),
  call: async (name: string, args: never) => {
    const fails = gateway.fails?.on === name ? gateway.fails : undefined
    if (fails) gateway.fails = undefined
    if (fails && !fails.after) throw fails.error
    const answer = doIt[name]!(args)
    if (fails) throw fails.error
    return answer
  },
}))
vi.mock('./sessions', () => ({ readCloudProjects: async () => {} }))
const { freeRepos, nameOf, projectOf, readLinked, repoGoes } = await import('./repositories')

const repos = [{ key: 'github:1', name: 'acme/web' }, { key: 'github:2', name: 'Acme/Docs' }]

test('a repository that is in a project already is not offered twice', () => {
  expect(freeRepos(repos, [], [{ repositories: ['github.com/acme/web'] }, {}]).map(nameOf)).toEqual(['Docs'])
  expect(freeRepos(repos, ['github:2'], [{}]).map(nameOf)).toEqual(['web'])
})

const web = { key: 'github:1', name: 'acme/web' }
const fresh = (rows: Row[] = []) => Object.assign(gateway, { rows, made: 0, fails: undefined })
const lost = new CallError('timedOut', 'No answer in time.')

test('two presses make one project, and a later start finds it', async () => {
  fresh()
  const [one, two] = await Promise.all([projectOf(web, false), projectOf(web, false)])
  expect(two).toBe(one)
  expect(await projectOf(web, false)).toBe(one)
  expect(gateway.rows).toMatchObject([{ name: 'web', personal: true, repos: [{ key: 'github:1' }] }])
})

test('with no answer the next try goes on with the project that was made', async () => {
  fresh()
  gateway.fails = { on: 'projects.create', error: lost, after: true }
  await expect(projectOf(web, false)).rejects.toBe(lost)
  await projectOf(web, false)
  expect(gateway.rows).toMatchObject([{ name: 'web', repos: [{ key: 'github:1' }] }])
})

test('a name that is taken gets the owner in it, and somebody’s empty project is left alone', async () => {
  fresh([{ id: 'prj_other', name: 'web', personal: true, admin: true, repos: [] }])
  await projectOf(web, false)
  expect(gateway.rows).toMatchObject([{ id: 'prj_other', repos: [] }, { name: 'acme/web', repos: [{ key: 'github:1' }] }])
})

test('a repository that is refused leaves no empty project', async () => {
  fresh()
  gateway.fails = { on: 'projects.setRepo', error: new Error('Not linked.') }
  await expect(projectOf(web, false)).rejects.toThrow('Not linked.')
  expect(gateway.rows).toEqual([])
})

test('without word of the projects the repositories still come, and what was known of the projects stays', async () => {
  fresh()
  const down = () => (gateway.fails = { on: 'projects.all', error: lost })
  down()
  expect(await readLinked(undefined)).toEqual({ linked: repos, taken: [] })
  down()
  expect(await readLinked({ linked: [], taken: ['github:2'] })).toEqual({ linked: repos, taken: ['github:2'] })
})

test('repositories are listed for whoever is signed in, also when the cloud takes their organization not yet', () => {
  expect(repoGoes(true, false, true)).toBe('cloud')
  expect(repoGoes(true, true, true)).toBe('here')
  // On the website there is no computer to clone to: the line under the message box says why it cannot start.
  expect(repoGoes(true, true, false)).toBe('cloud')
  expect(repoGoes(false, false, true)).toBeUndefined()
})
