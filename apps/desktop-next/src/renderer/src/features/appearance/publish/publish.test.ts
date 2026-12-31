import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Gateway } from '@shared/gateway'
import type { Rest, RestApi } from '@shared/rest/api'
import type { Choices, Palette } from '@shared/rest/colours'
import colourCalls from '@shared/rest/colours/calls'
import { MOTION, saveBackground } from './background'
import { type Current, type Held, publishCurrent, readBackground, slugOf, upload } from './publish'

// A theme's background kept, worn and published, against the fake Gateway's routes: publishing takes the theme as it
// is and uploads the pictures this device holds. The fake runs in Node, so it is loaded as it is, out of this page's
// types.

type Route = (request: { world: object; headers: object; params: Record<string, string>; query: URLSearchParams; body: unknown }) => unknown
const fake = '../../../../../../dev/fake'
const { default: catalog } = await vi.importActual<{ default: Record<string, Route> }>(`${fake}/routes/catalog`)
const { default: colours } = await vi.importActual<{ default: Record<string, Route> }>(`${fake}/routes/colours`)
const { png } = await vi.importActual<{ png(w: number, h: number, pixel: (x: number, y: number) => readonly [number, number, number]): Uint8Array }>(`${fake}/pixelScene`)
const { Buffer } = globalThis as unknown as { Buffer: { from(bytes: Uint8Array): Uint8Array } }
const routes = { ...catalog, ...colours }

/** How the Gateway here differs from the fake: it keeps no pictures, or refuses or drops `background` in account themes. */
let gatewayIs: { withoutAssets?: boolean; refusingBackground?: boolean; droppingBackground?: boolean }
let world: { rest?: Record<string, unknown> }
let sent: { path: string; type: string | null }[]
const json = { 'content-type': 'application/json' }
const refuse = (status: number, code: string, message = code) => new Response(JSON.stringify({ error: { code, message } }), { status, headers: json })
beforeEach(() => {
  world = {}
  sent = []
  gatewayIs = {}
  vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
    const { pathname } = new URL(url)
    const type = new Headers(init.headers).get('content-type')
    sent.push({ path: `${init.method} ${pathname}`, type })
    let body = type === 'image/png' ? Buffer.from(init.body as Uint8Array) : init.body ? JSON.parse(String(init.body)) : undefined
    if (gatewayIs.withoutAssets && pathname === '/v1/profile/assets') return refuse(404, 'not_found')
    if (pathname === '/v1/theme' && init.method === 'PUT') {
      const themes = (body as Choices).imported.map(({ theme }) => theme)
      if (gatewayIs.refusingBackground && themes.some((theme) => theme.background)) return refuse(400, 'unknown_field')
      if (gatewayIs.droppingBackground) body = { ...body, imported: (body as Choices).imported.map(({ id, theme }) => ({ id, theme: { ...theme, background: undefined } })) }
    }
    for (const [key, answer] of Object.entries(routes)) {
      const [method, path] = key.split(' ') as [string, string]
      const match = method === init.method && new RegExp(`^${path.replace(/:(\w+)/g, '(?<$1>[^/]+)')}$`).exec(pathname)
      if (!match) continue
      try {
        return new Response(JSON.stringify(answer({ world, headers: {}, params: { ...match.groups }, query: new URLSearchParams(), body }) ?? null), { status: 200, headers: json })
      } catch (error) {
        const { status, code, message } = error as { status?: number; code?: string; message: string }
        if (!status) throw error
        return refuse(status, code!, message)
      }
    }
    return new Response('{}', { status: 404 })
  })
})

const gateway = new Gateway({ base: 'https://gateway.test', token: 'nexus-token', client: 'test' }) as unknown as Rest
const calls = colourCalls as unknown as Record<string, (params: unknown, rest: Rest) => Promise<unknown>>
const call = (<M extends keyof RestApi>(name: M, params: RestApi[M]['params']) => calls[name]!(params, gateway)) as Parameters<typeof publishCurrent>[0]

/** The pictures this device holds, in memory. */
function held(entries: Record<string, { png: string; sent?: boolean }> = {}): Held & { entries: typeof entries } {
  return { entries, getState: () => entries, put: (hash, value) => void (value ? (entries[hash] = value) : delete entries[hash]) }
}

const base64 = (bytes: Uint8Array) => btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(''))
const hash = async (bytes: Uint8Array) => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes as BufferSource)), (byte) => byte.toString(16).padStart(2, '0')).join('')
const SCENE = png(96, 64, (x, y) => (y < 30 ? [60, 40, 100 + x] : [70, 140, 70]))
const MASK = png(96, 64, (_, y) => (y < 30 ? [255, 0, 0] : [0, 0, 255]))
/** As this device first keeps them: by a hash of its own, until Gateway has them. */
const [LOCAL_SCENE, LOCAL_MASK] = ['a'.repeat(64), 'b'.repeat(64)]
const BACKGROUND = { kind: 'pixel-scene', scene: `sha256:${LOCAL_SCENE}`, mask: `sha256:${LOCAL_MASK}`, size: [96, 64], horizon: 0.47, sky: ['#3c2864', '#c87878'], ...MOTION }
const LAYOUT = { sidePane: { tabs: ['browser', 'changes', 'artifacts', 'agents', 'side-chat'] } }
const THEME: Palette = { version: 1, name: 'Dusk', dark: { 'nx-bg': '#14161a', 'nx-fg': '#e6e6e6' }, layout: LAYOUT, background: BACKGROUND }
const items = () => world.rest!.published as { slug: string; manifest: { background?: object } }[]
const holding = () => held({ [LOCAL_SCENE]: { png: base64(SCENE) }, [LOCAL_MASK]: { png: base64(MASK) } })

/** What is on screen: the Dusk theme's colours and layout, and its scene behind the app. */
const COLOURS = { dark: { main: '#14161a', text: '#e6e6e6' } }
const CURRENT: Current = { name: 'Dusk', colours: COLOURS, layout: LAYOUT, background: readBackground(BACKGROUND) }

describe('publishing the current theme', () => {
  it('takes what is on screen, uploads the pictures Gateway does not have yet, and names them in the manifest', async () => {
    const pictures = holding()
    expect(await publishCurrent(call, CURRENT, pictures)).toEqual({ handle: 'sam', slug: 'dusk' })
    expect(sent).toEqual([
      { path: 'POST /v1/profile/assets', type: 'image/png' },
      { path: 'POST /v1/profile/assets', type: 'image/png' },
      { path: 'POST /v1/profile/items', type: 'application/json' },
    ])
    const [scene, mask] = [await hash(SCENE), await hash(MASK)]
    expect(items()[0]!.manifest).toEqual({ ...COLOURS, layout: LAYOUT, background: { ...BACKGROUND, scene: `sha256:${scene}`, mask: `sha256:${mask}` } })
    expect(pictures.entries[scene]).toEqual({ png: base64(SCENE), sent: true })
  })
  it('publishes the same name again as its next version', async () => {
    await publishCurrent(call, CURRENT, holding())
    sent.length = 0
    expect(await publishCurrent(call, { ...CURRENT, colours: { dark: { main: '#101010', text: '#f0f0f0' } } }, holding())).toEqual({ handle: 'sam', slug: 'dusk' })
    expect(sent.map(({ path }) => path).filter((path) => !path.includes('assets'))).toContain('PATCH /v1/profile/items/dusk')
    expect(items()).toHaveLength(1)
    expect(items()[0]!.manifest).toMatchObject({ dark: { main: '#101010' } })
  })
  it('takes its slug from the name, away from the names Gateway keeps', async () => {
    expect(slugOf('Café Noir  2!')).toBe('cafe-noir-2')
    expect(slugOf('***')).toBe('theme')
    expect(await publishCurrent(call, { ...CURRENT, name: 'Settings', background: null }, held())).toEqual({ handle: 'sam', slug: 'settings-theme' })
  })
  it('uploads nothing that Gateway already has', async () => {
    const [scene, mask] = [await hash(SCENE), await hash(MASK)]
    // Uploaded when the background was worn.
    for (const picture of [SCENE, MASK]) await upload(call, base64(picture), [96, 64])
    sent.length = 0
    const there = readBackground({ ...BACKGROUND, scene: `sha256:${scene}`, mask: `sha256:${mask}` })
    await publishCurrent(call, { ...CURRENT, background: there }, held({ [scene]: { png: base64(SCENE), sent: true }, [mask]: { png: base64(MASK), sent: true } }))
    expect(sent.map(({ path }) => path)).toEqual(['POST /v1/profile/items'])
    // A background installed from the catalog: its pictures are on Gateway, and this device holds none.
    sent.length = 0
    await publishCurrent(call, { ...CURRENT, name: 'Dusk 2', background: there }, held())
    expect(sent.map(({ path }) => path)).toEqual(['POST /v1/profile/items'])
  })
  it('publishes the colours alone where Nexus draws its own art, or nothing, behind the app', async () => {
    await publishCurrent(call, { name: 'Ink', colours: COLOURS, background: null, art: 'Lattice' }, held())
    expect(items()[0]!.manifest).toEqual(COLOURS)
  })
  it('says so when this Gateway keeps no pictures yet, and publishes nothing', async () => {
    gatewayIs.withoutAssets = true
    await expect(publishCurrent(call, CURRENT, holding())).rejects.toThrow("This Nexus server can't keep theme backgrounds yet.")
    expect(sent.some(({ path }) => path === 'POST /v1/profile/items')).toBe(false)
  })
})

describe('a picture of a background', () => {
  it('is refused in words', async () => {
    const big = new Uint8Array(SCENE.length + 1_000_000)
    big.set(SCENE)
    await expect(upload(call, base64(png(600, 100, () => [0, 0, 0])), [600, 100])).rejects.toThrow('A background is 64×64 to 512×288 pixels')
    await expect(upload(call, btoa('GIF89a'), [96, 64])).rejects.toThrow('Choose a PNG picture.')
    await expect(upload(call, base64(big), [96, 64])).rejects.toThrow('over 1 MB')
    await expect(upload(call, base64(SCENE), [128, 72])).rejects.toThrow('not 128×72')
  })
  it('is null where Gateway keeps none, and the same reference when uploaded again', async () => {
    const first = await upload(call, base64(SCENE), [96, 64])
    expect(await upload(call, base64(SCENE), [96, 64])).toBe(first)
    gatewayIs.withoutAssets = true
    expect(await upload(call, base64(SCENE), [96, 64])).toBeNull()
  })
})

describe('a background given to the person’s own theme', () => {
  const account = async () => {
    const choices = await call('colours.save', { selected: 'custom-dusk', imported: [{ id: 'custom-dusk', theme: { ...THEME, background: undefined } }], version: 0 })
    return choices
  }
  it('is kept by the account when Gateway keeps it', async () => {
    const { choices, local } = await saveBackground(call, await account(), 'custom-dusk', BACKGROUND)
    expect(choices.imported[0]!.theme.background).toEqual(BACKGROUND)
    expect(local).toBeUndefined()
  })
  it('is kept on this device when Gateway refuses it or drops it, and the theme is saved without it', async () => {
    gatewayIs.refusingBackground = true
    const refused = await saveBackground(call, await account(), 'custom-dusk', BACKGROUND)
    expect(refused.local).toEqual(BACKGROUND)
    expect(refused.choices.imported[0]!.theme.background).toBeUndefined()
    gatewayIs = { droppingBackground: true }
    expect((await saveBackground(call, await account(), 'custom-dusk', BACKGROUND)).local).toEqual(BACKGROUND)
  })
  it('goes when the person removes it', async () => {
    const { choices } = await saveBackground(call, await account(), 'custom-dusk', BACKGROUND)
    const removed = await saveBackground(call, choices, 'custom-dusk', undefined)
    expect(removed.choices.imported[0]!.theme.background).toBeUndefined()
    expect(removed.local).toBeUndefined()
  })
})

describe('the catalog refuses', () => {
  it('a background whose pictures it does not have', async () => {
    const manifest = { dark: { main: '#14161a' }, background: { kind: 'pixel-scene', scene: `sha256:${'1'.repeat(64)}`, mask: `sha256:${'2'.repeat(64)}` } }
    await expect(call('colours.publish', { slug: 'custom-dusk', title: 'Dusk', summary: 'Dusk', manifest })).rejects.toThrow("Nexus doesn't have this theme's background pictures.")
  })
})
