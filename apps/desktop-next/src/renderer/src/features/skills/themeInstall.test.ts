import { describe, expect, it } from 'vitest'
import type { Rest } from '@shared/rest/api'
import type { Install } from '@shared/rest/catalog'
import catalogCalls from '@shared/rest/catalog/calls'
import type { Choices, Palette } from '@shared/rest/colours'
import colourCalls from '@shared/rest/colours/calls'
import { FULL, freeId, installTheme, upsertImported } from './themeInstall'

const theme = (name: string): Palette => ({ version: 1, name, dark: { 'nx-bg': '#14161a', 'nx-fg': '#e6e6e6' } })
const entries = (count: number) => Array.from({ length: count }, (_, at) => ({ id: `custom-t${at}`, theme: theme(`T${at}`) }))
const REVISION = `r1:${'a'.repeat(64)}`
const MANIFEST = { dark: { main: '#14161a', text: '#e6e6e6' } }

/** Gateway, faked at its REST paths: the catalog item, its install, and the account's themes behind If-Match. */
function gateway(account: { selected: string; imported: Choices['imported']; version: number }, item = { handle: 'kim', slug: 'ink' }) {
  const sent: { path: string; body?: unknown; headers?: Record<string, string> }[] = []
  const answer = { ...item, kind: 'theme', title: 'Ink', trust: 'community', version: 3, contentHash: 'c'.repeat(64), approval: 'none', manifest: MANIFEST, revision: REVISION }
  const rest = {
    get: async (path: string) => (path === '/v1/theme' ? { ...account } : answer),
    post: async (path: string, body?: unknown, headers?: Record<string, string>) => (sent.push({ path, body, headers }), { ...answer, first: true }),
    put: async (path: string, body: { selected: string; imported: Choices['imported'] }, headers: Record<string, string>) => {
      sent.push({ path, body, headers })
      if (headers['if-match'] !== `"${account.version}"`) throw new Error('Precondition failed')
      Object.assign(account, body, { version: account.version + 1 })
      return { ...account }
    },
  } as unknown as Rest
  const calls = { ...catalogCalls, ...colourCalls } as unknown as Record<string, (params: unknown, rest: Rest) => Promise<unknown>>
  const call = ((name: string, params: unknown) => calls[name]!(params, rest)) as Parameters<typeof installTheme>[2]['call']
  return { call, sent, account }
}

const preview = (call: Parameters<typeof installTheme>[2]['call']) => call('catalog.preview', { handle: 'kim', slug: 'ink' }) as Promise<Install>

describe('a theme installed from its link', () => {
  it('records the install, adds the theme to the account and saves it as the worn one', async () => {
    const { call, sent, account } = gateway({ selected: 'nexus', imported: entries(2), version: 4 })
    const item = await preview(call)
    expect(item.theme).toEqual(MANIFEST)
    const got = await installTheme(item, theme('Ink'), { call, referrer: 'sam', sourceOf: () => undefined })
    expect(got).toMatchObject({ kind: 'installed', id: 'custom-ink' })
    expect(sent.map((one) => one.path)).toEqual(['/v1/catalog/kim/ink/install', '/v1/theme'])
    expect(sent[0]!.body).toEqual({ revision: REVISION, ref: 'sam' })
    expect(sent[1]!.headers).toEqual({ 'if-match': '"4"' })
    expect(account).toMatchObject({ selected: 'custom-ink', version: 5 })
    expect(account.imported.map((one) => one.id)).toEqual(['custom-t0', 'custom-t1', 'custom-ink'])
  })

  it('replaces its own copy in place when installed again', async () => {
    const { call, account } = gateway({ selected: 'custom-t0', imported: [...entries(1), { id: 'custom-ink', theme: theme('Ink') }], version: 1 })
    const got = await installTheme(await preview(call), theme('Ink 2'), { call, sourceOf: (id) => (id === 'custom-ink' ? 'kim/ink' : undefined) })
    expect(got).toMatchObject({ kind: 'installed', id: 'custom-ink' })
    expect(account.imported).toHaveLength(2)
    expect(account.imported[1]!.theme.name).toBe('Ink 2')
  })

  it('records nothing and saves nothing when the account is full', async () => {
    const { call, sent } = gateway({ selected: 'nexus', imported: entries(8), version: 1 })
    expect(await installTheme(await preview(call), theme('Ink'), { call, sourceOf: () => undefined })).toEqual({ kind: 'full' })
    expect(sent).toEqual([])
    expect(FULL).toContain('Remove one')
  })

  it('says so when the account changed meanwhile', async () => {
    const { call, account } = gateway({ selected: 'nexus', imported: [], version: 1 })
    const item = await preview(call)
    // Another device saves between the read and this save.
    const racing = (async (name: string, params: unknown) => {
      const got = await (call as (n: string, p: unknown) => Promise<unknown>)(name, params)
      if (name === 'catalog.install') account.version = 9
      return got
    }) as typeof call
    await expect(installTheme(item, theme('Ink'), { call: racing, sourceOf: () => undefined })).rejects.toThrow("weren't saved")
  })
})

describe('the imported themes', () => {
  it('take an id from the name that is not taken', () => {
    expect(freeId('Ink', [])).toBe('custom-ink')
    expect(freeId('Ink', ['custom-ink', 'custom-ink-2'])).toBe('custom-ink-3')
    expect(freeId('***', [])).toBe('custom-theme')
    expect(freeId('A'.repeat(60), [])).toMatch(/^custom-a{40}$/)
  })
  it('keep at most eight, and an item already there never counts twice', () => {
    expect(upsertImported(entries(7), theme('New'), { handle: 'kim', slug: 'ink' }, () => undefined)).toMatchObject({ kind: 'added', id: 'custom-new' })
    expect(upsertImported(entries(8), theme('New'), { handle: 'kim', slug: 'ink' }, () => undefined)).toEqual({ kind: 'full' })
    const full = upsertImported(entries(8), theme('New'), { handle: 'kim', slug: 'ink' }, (id) => (id === 'custom-t3' ? 'kim/ink' : undefined))
    expect(full).toMatchObject({ kind: 'replaced', id: 'custom-t3' })
    if (full.kind !== 'full') expect(full.imported[3]).toEqual({ id: 'custom-t3', theme: theme('New') })
  })
})
