import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'
import type { Palette } from '@shared/rest/colours'
import { builtinManifest } from '@shared/nexus-kit/theme-rules/builtin'
import { ACCOUNT } from '@shared/nexus-kit/theme-rules/tokens'

// The page's colours, as `document.documentElement.style` holds them. Every colour of the stylesheet has a value.
const painted = new Map<string, string>()
const disk = new Map<string, string>()
type Listener = (event: { key: string }) => void
let windows: { heard: Listener[] }[] = []
let now: (typeof windows)[number]

vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k', core: () => ({}) }))
vi.mock('@/models/registry', () => ({ defineCommand: () => {}, defineOverlay: () => {}, part: () => null }))
vi.mock('@/models/settings', () => ({ setTheme: () => {} }))
vi.mock('@/features/backgrounds', () => ({ restoreBackground: () => {}, wearThemeBackground: () => {} }))

beforeEach(() => {
  painted.clear()
  disk.clear()
  windows = []
  vi.stubGlobal('document', { documentElement: { style: { setProperty: (name: string, value: string) => painted.set(name, value), removeProperty: (name: string) => painted.delete(name) } } })
  vi.stubGlobal('getComputedStyle', () => ({ getPropertyValue: () => 'light-dark(#000001, #000002)' }))
  const tell = (key: string) => windows.filter((one) => one !== now).forEach(({ heard }) => heard.forEach((listener) => listener({ key })))
  vi.stubGlobal('window', { addEventListener: (name: string, listener: never) => void (name === 'storage' && now.heard.push(listener)) })
  vi.stubGlobal('localStorage', {
    get length() {
      return disk.size
    },
    key: (at: number) => [...disk.keys()][at] ?? null,
    getItem: (key: string) => disk.get(key) ?? null,
    setItem: (key: string, value: string) => (disk.set(key, value), tell(key)),
    removeItem: (key: string) => (disk.delete(key), tell(key)),
  })
})

const fine = { version: 1, name: 'Harbor', light: { 'nx-bg': '#FFFFFF', 'nx-fg': '#111111', 'nx-hover': '#0000000D' }, dark: { 'nx-bg': 'rgb(16 16 16)', 'nx-fg': '#eeeeee' } }
const refusals: [string, Record<string, unknown>, string, string][] = [
  ['see-through text', { 'nx-fg': '#1c1c1e22' }, 'translucent_text', 'light.nx-fg'],
  ['an image', { 'nx-bg': 'url(https://example.com/a.png)' }, 'bad_colour', 'light.nx-bg'],
  ['a token Nexus does not have', { 'nx-glow': '#ffffff' }, 'unknown_token', 'light.nx-glow'],
  ['text too light to read', { 'nx-bg': '#ffffff', 'nx-fg': '#eeeeee' }, 'low_contrast', 'light.nx-fg on nx-bg'],
]

describe('a colour theme', () => {
  it('maps every token the rules accept, no more and no less', async () => {
    const { PAINTS } = await import('./palette')
    expect(Object.keys(PAINTS).sort()).toEqual([...ACCOUNT.tokens].sort())
  })

  it('is read as the rules keep it, its layout too, and worn', async () => {
    const { apply, readPalette } = await import('./palette')
    const layout = { focus: { tool: 'files', width: 0.5 } }
    const theme = readPalette(JSON.stringify({ ...fine, layout }))
    expect(theme.light).toEqual({ 'nx-bg': '#ffffff', 'nx-fg': '#111111', 'nx-hover': '#0000000d' })
    expect(theme.dark).toEqual({ 'nx-bg': '#101010', 'nx-fg': '#eeeeee' })
    expect(theme.layout).toEqual(layout)
    expect(apply(theme)).toBe(true)
    expect(painted.get('--color-background')).toBe('light-dark(#ffffff, #101010)')
    expect(painted.get('--color-foreground')).toBe('light-dark(#111111, #eeeeee)')
    expect(painted.get('--color-hover')).toBe('light-dark(#0000000d, light-dark(#000001, #000002))')
  })

  it.each(refusals)('with %s is refused, with its code and where', async (_, light, code, at) => {
    const { apply, readPalette } = await import('./palette')
    const theme = { version: 1, name: 'Bad', light }
    expect(() => readPalette(JSON.stringify(theme))).toThrow(`(${code} at ${at}`)
    expect(() => readPalette(JSON.stringify(theme))).toThrow(/^Couldn't import this theme\. /)
    apply(fine)
    expect(apply(theme)).toBe(false)
    expect(painted.size).toBe(0)
  })

  it('from the server is checked again: a refused one leaves Nexus colors, and the window goes on', async () => {
    const { apply, manifest, refusal } = await import('./palette')
    const imported = { ...fine, light: { ...fine.light, 'nx-fg': '#fefefe' } } as Palette
    for (const theme of [imported, null, 'nx-fg', { version: 1, name: 'Old' }, { ...fine, layout: { focus: { tool: 'nope' } } }]) {
      apply(fine)
      expect(apply(theme)).toBe(false)
      expect(painted.size).toBe(0)
    }
    expect(refusal(imported)).toMatch(/\(low_contrast at light\.nx-fg on nx-bg/)
    expect(manifest(imported)).toEqual({})
  })

  it('that comes with Nexus is the theme rules\' own, named, and passes them', async () => {
    const { refusal, BUILT_IN } = await import('./palette')
    expect(BUILT_IN.map(({ id, theme }) => [id, theme.name])).toEqual([['graphite', 'Graphite'], ['paper', 'Paper'], ['harbor', 'Harbor']])
    for (const { id, theme } of BUILT_IN) {
      expect(refusal(theme), id).toBeUndefined()
      expect({ light: theme.light, dark: theme.dark }, id).toEqual({ light: undefined, dark: undefined, ...builtinManifest(id) })
    }
  })

  it('of VS Code, with comments, becomes one of ours and passes the rules', async () => {
    const { readPalette } = await import('./palette')
    const theme = readPalette('// Night\n{ "name": "Night", "type": "dark", "colors": { "editor.background": "#1B1030", "editor.foreground": "#f0e8ff", } }')
    expect(theme).toMatchObject({ version: 1, name: 'Night', dark: { 'nx-bg': '#1b1030', 'nx-fg': '#f0e8ff' } })
  })
})

const person: AuthState = { status: 'signed-in', account: { gateway: 'https://gw', user: 'ana', org: 'acme', orgName: null, userName: null, email: null } }

/** A window: its own modules over the one storage. `wears` loads what puts the chosen colours on its page. */
async function open(wears: boolean) {
  vi.resetModules()
  const mine = (now = { heard: [] as Listener[] })
  windows.push(mine)
  const { setAuth } = await import('@/models/account')
  const { chosenPalette } = await import('./chosenPalette')
  if (wears) await import('./register')
  setAuth(person)
  await new Promise((done) => setTimeout(done))
  return { choose: (theme?: unknown) => ((now = mine), chosenPalette.put('current', theme as Palette)) }
}

describe('the chosen theme', () => {
  it('changes at once, and in every window', async () => {
    const here = await open(true)
    here.choose(fine)
    await vi.waitFor(() => expect(painted.get('--color-background')).toBe('light-dark(#ffffff, #101010)'))
    here.choose({ ...fine, dark: undefined })
    await vi.waitFor(() => expect(painted.get('--color-background')).toBe('light-dark(#ffffff, light-dark(#000001, #000002))'))
    here.choose(undefined)
    await vi.waitFor(() => expect(painted.size).toBe(0))
    // That window closes. Of the next two only the second puts colours on its page: what it wears came from the first.
    windows = []
    const [one] = [await open(false), await open(true)]
    one.choose(fine)
    await vi.waitFor(() => expect(painted.get('--color-foreground')).toBe('light-dark(#111111, #eeeeee)'))
    one.choose({ ...fine, light: { 'nx-fg': '#eeeeee' } })
    await vi.waitFor(() => expect(painted.size).toBe(0))
  })
})
