import { beforeEach, expect, test, vi } from 'vitest'
import { useLists } from '@/models/sessions'
import { joinProjects, type ListedProject } from '@/models/sessions/join'
import { useNotices } from '@/models/notices'
import { setPlatform } from '@/services/platform'
import { allTrusted, foldersOf, needsTrust } from './trust'
import { carries, carryToCloud, resetCarry, sessionsToCarry, trustProject } from './trustActions'

// The project menu's trust row (trust.ts, trustActions.ts): what it speaks for, when it offers Trust or Untrust, and what a press writes.

const docs: ListedProject = { id: 'docs', name: 'docs', org: 'acme', server: 'cloud' }
/** A folder of two repositories, in docs by its link. */
const both: ListedProject = { id: 'here', name: 'nexus-xyz', org: 'acme', server: 'local', cloud: 'docs', repositories: ['github.com/acme/docs', 'github.com/acme/api'] }
const also: ListedProject = { id: 'also', name: 'docs-copy', org: 'acme', server: 'local', cloud: 'docs' }
const alone: ListedProject = { id: 'alone', name: 'website', server: 'local' }

let trust: Record<string, boolean | null>
let refuses = new Set<string>()
const writes: { project: string; trusted: boolean }[] = []
const settled = () => new Promise((done) => setTimeout(done, 0))

const carriedTo: string[][] = []
let asleep = new Set<string>()

beforeEach(() => {
  resetCarry()
  trust = { here: null, also: true, alone: null }
  refuses = new Set()
  writes.length = 0
  carriedTo.length = 0
  asleep = new Set()
  useNotices.setState([], true)
  const call = vi.fn(async (method: string, args: { project: string; trusted?: boolean }) => {
    if (method === 'local.folder') {
      if (!(args.project in trust)) throw new Error('no such project')
      return { trusted: trust[args.project], turnsOn: {}, memory: 'shared' }
    }
    if (method === 'project.carryTrust') {
      const { sessions } = args as unknown as { sessions: string[] }
      carriedTo.push(sessions)
      return Object.fromEntries(sessions.map((session) => [session, asleep.has(session) ? 'again' : 'settled']))
    }
    if (method === 'local.trustFolder') {
      if (refuses.has(args.project)) throw new Error('The store is read-only.')
      writes.push({ project: args.project, trusted: args.trusted! })
      trust[args.project] = args.trusted!
      return undefined
    }
    throw new Error(`unexpected ${method}`)
  })
  setPlatform({ os: 'linux', has: { localEngine: true }, call } as never)
  const projects = [docs, both, also, alone]
  const row = (id: string, project: string | null) => ({ id, project }) as never
  const sessions = new Map([
    ['cs_docs', { row: row('cs_docs', 'docs'), server: 'cloud' as const }],
    ['cs_more', { row: row('cs_more', 'docs'), server: 'cloud' as const }],
    ['cs_other', { row: row('cs_other', 'other'), server: 'cloud' as const }],
    ['ls_here', { row: row('ls_here', 'here'), server: 'local' as const }],
  ])
  useLists.setState({ projects, sessions, joined: joinProjects(projects, [{ id: 'docs', repos: [{ name: 'acme/docs' }] }]) })
})

test('a Gateway project speaks for the folders the sidebar shows under it; a folder for itself', () => {
  expect(foldersOf('docs')).toEqual(['here', 'also'])
  expect(foldersOf('alone')).toEqual(['alone'])
  expect(foldersOf('nowhere')).toEqual([])
  setPlatform({ os: 'linux', has: {}, call: vi.fn() } as never)
  expect(foldersOf('docs'), 'no engine on this computer: nothing to trust here').toEqual([])
})

test('it offers Trust once an answer says a folder needs it, and Untrust only when every folder is trusted', async () => {
  expect(needsTrust('docs'), 'nothing read yet: it says nothing').toBe(false)
  await settled()
  expect(needsTrust('docs')).toBe(true)
  expect(allTrusted('docs')).toBe(false)
  trust.here = false
  needsTrust('docs')
  await settled()
  expect(needsTrust('docs'), "Don't trust also asks").toBe(true)
})

test('Trust writes yes to every folder, also one whose answer did not read, and says so', async () => {
  needsTrust('docs')
  await settled()
  delete trust.also // its read fails from now on
  await trustProject('docs')
  expect(writes).toEqual([
    { project: 'here', trusted: true },
    { project: 'also', trusted: true },
  ])
  expect(needsTrust('docs')).toBe(false)
  expect(allTrusted('docs')).toBe(true)
  expect(useNotices.getState().at(-1)).toMatchObject({ tone: 'success', title: expect.stringMatching(/^Trusted\. Sessions in this project can start other sessions/) })
})

test('Untrust writes no to every folder', async () => {
  await trustProject('docs')
  await trustProject('docs', false)
  expect(writes.slice(-2)).toEqual([
    { project: 'here', trusted: false },
    { project: 'also', trusted: false },
  ])
  expect(allTrusted('docs')).toBe(false)
  expect(useNotices.getState().at(-1)?.title).toMatch(/^Untrusted\./)
})

test("the cloud copies take Trust only when a folder here is trusted and none is Don't trust", async () => {
  needsTrust('docs')
  await settled()
  expect(carries('docs'), 'here never answered, also trusted').toBe(true)
  expect(sessionsToCarry()).toEqual(['cs_docs', 'cs_more'])
  trust.here = false
  needsTrust('docs')
  await settled()
  expect(carries('docs'), "Don't trust is never carried").toBe(false)
  expect(sessionsToCarry()).toEqual([])
  trust.here = null
  trust.also = null
  needsTrust('docs')
  await settled()
  expect(carries('docs'), 'no answer is never carried').toBe(false)
})

test('each cloud session is carried once; one whose machine sleeps is tried again later; trusting again checks all', async () => {
  needsTrust('docs')
  await settled()
  asleep.add('cs_more')
  await carryToCloud()
  expect(carriedTo).toEqual([['cs_docs', 'cs_more']])
  expect(sessionsToCarry(), 'the sleeping one waits before it is tried again').toEqual([])
  expect(sessionsToCarry(Date.now() + 121_000)).toEqual(['cs_more'])
  await trustProject('docs')
  expect(sessionsToCarry(), 'Trust project checks every cloud copy again').toEqual(['cs_docs', 'cs_more'])
})

test('a write that fails is told, not passed off as trusted', async () => {
  trust.also = null
  needsTrust('docs')
  await settled()
  refuses.add('also')
  await trustProject('docs')
  expect(useNotices.getState().at(-1)).toMatchObject({ tone: 'error', title: "Couldn't trust this project", description: 'The store is read-only.' })
  expect(allTrusted('docs')).toBe(false)
  await trustProject('nowhere')
  expect(useNotices.getState().at(-1)).toMatchObject({ tone: 'error', description: 'None of its folders is on this computer.' })
})
