import { beforeEach, expect, test, vi } from 'vitest'

const store = new Map<string, string>()
vi.stubGlobal('localStorage', {
  getItem: (key: string) => store.get(key) ?? null,
  setItem: (key: string, value: string) => void store.set(key, value),
  removeItem: (key: string) => void store.delete(key),
  key: (at: number) => [...store.keys()][at] ?? null,
  get length() {
    return store.size
  },
})
const pdfs = vi.hoisted(() => ({ dropped: [] as string[] }))
vi.mock('./platform/pdfNotes', () => ({ dropPdfNotes: async (person: string) => void pdfs.dropped.push(person) }))
const files = vi.hoisted(() => ({ theirs: undefined as ((scope: string) => boolean) | undefined }))
vi.mock('./platform/draftFiles', () => ({ dropFilesOf: async (theirs: (scope: string) => boolean) => void (files.theirs = theirs) }))
const { forgetByName, forgetPerson, rememberName } = await import('./forgetPerson')
const { writeJson, writeNothing } = await import('./persist')

const scope = (user: string, org: string) => JSON.stringify([`https://nexus.test/app/api/gateway/${org}`, user, org])
const draft = (user: string, org: string) => `nexus.kept/${encodeURIComponent(scope(user, org))}/draft/home`
const board = (user: string) => `nexus.board-unread|${scope(user, 'acme')}`
const KEEPS = [draft('u_bo', 'acme'), board('u_bo'), 'nexus.pdf-reading|u_bo', 'nexus.nexus-conversation|u_bo|acme', 'nexus.nexus-asked|u_bo|acme', 'nexus.settings', 'nexus.shortcuts', 'nexus.microphone', 'nexus.library.view', 'theme']
const GOES = [draft('u_sam', 'acme'), draft('u_sam', 'beta'), board('u_sam'), 'nexus.pdf-reading|u_sam', 'nexus.pdf-imports|u_sam', 'nexus.nexus-conversation|u_sam|acme', 'nexus.nexus-asked|u_sam|acme', `nexus.kept/${encodeURIComponent('out')}/draft/home`]
const TRACES = ['nexus.lastRoute', 'nexus.home.project', 'nexus.shown-project', 'nexus.detach.cs_1']

beforeEach(() => {
  store.clear()
  for (const key of [...KEEPS, ...GOES, ...TRACES]) store.set(key, '"x"')
})

test('all that is theirs goes, in every organization, and nothing of anybody else', async () => {
  await forgetPerson('u_sam')
  expect([...store.keys()].sort()).toEqual([...KEEPS].sort())
  expect(pdfs.dropped).toEqual(['u_sam'])
  expect([files.theirs!(scope('u_sam', 'beta')), files.theirs!(scope('u_bo', 'acme'))]).toEqual([true, false])
})

test('a page that never learned who it was drops what names nobody, and no words of a person', async () => {
  await forgetPerson(undefined)
  expect([...store.keys()].sort()).toEqual([...KEEPS, ...GOES.slice(0, 7)].sort())
})

test('a sign-out on a page of the website, which knows its own name for them only', async () => {
  rememberName('p_sam', 'u_sam')
  rememberName('p_bo', 'u_bo')
  await forgetByName('p_who')
  expect(store.size).toBe(KEEPS.length + GOES.length + TRACES.length + 2)
  await forgetByName('p_sam')
  expect([...store.keys()].sort()).toEqual([...KEEPS, 'nexus.person/p_bo'].sort())
})

test('a page they left writes nothing, until they are back', async () => {
  writeNothing(true)
  await forgetPerson('u_sam')
  // A look at the tab notes which session it shows (features/ask/shown.ts).
  expect(writeJson('shownSession', 'cs_1')).toBe(false)
  expect([...store.keys()].sort()).toEqual([...KEEPS].sort())
  writeNothing(false)
  expect(writeJson('shownSession', 'cs_1')).toBe(true)
})
