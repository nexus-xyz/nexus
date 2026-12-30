import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Gateway } from '@shared/gateway'
import type { Rest, RestApi } from '@shared/rest/api'
import type { Palette } from '@shared/rest/colours'
import colourCalls from '@shared/rest/colours/calls'
import { publishTheme, type Ready } from './publish'

// The publish of a theme with a background, against the fake Gateway's catalog routes: both pictures are uploaded as
// PNG, then the manifest names them. The fake runs in Node, so it is loaded as it is, out of this page's types.

type Route = (request: { world: object; headers: object; params: Record<string, string>; query: URLSearchParams; body: unknown }) => unknown
const { default: routes } = await vi.importActual<{ default: Record<string, Route> }>('../../../../../../dev/fake/routes/catalog')
const { png } = await vi.importActual<{ png(w: number, h: number, pixel: (x: number, y: number) => readonly [number, number, number]): Uint8Array }>('../../../../../../dev/fake/pixelScene')
const { Buffer } = globalThis as unknown as { Buffer: { from(bytes: Uint8Array): Uint8Array } }

let world: { rest?: Record<string, unknown> }
let sent: { path: string; type: string | null }[]
beforeEach(() => {
  world = {}
  sent = []
  vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
    const { pathname } = new URL(url)
    const type = new Headers(init.headers).get('content-type')
    sent.push({ path: `${init.method} ${pathname}`, type })
    const body = type === 'image/png' ? Buffer.from(init.body as Uint8Array) : init.body ? JSON.parse(String(init.body)) : undefined
    const json = { 'content-type': 'application/json' }
    for (const [key, answer] of Object.entries(routes)) {
      const [method, path] = key.split(' ') as [string, string]
      const match = method === init.method && new RegExp(`^${path.replace(/:(\w+)/g, '(?<$1>[^/]+)')}$`).exec(pathname)
      if (!match) continue
      try {
        return new Response(JSON.stringify(answer({ world, headers: {}, params: { ...match.groups }, query: new URLSearchParams(), body }) ?? null), { status: 200, headers: json })
      } catch (error) {
        const { status, code, message } = error as { status?: number; code?: string; message: string }
        if (!status) throw error
        return new Response(JSON.stringify({ error: { code, message } }), { status, headers: json })
      }
    }
    return new Response('{}', { status: 404 })
  })
})

const gateway = new Gateway({ base: 'https://gateway.test', token: 'nexus-token', client: 'test' }) as unknown as Rest
const calls = colourCalls as unknown as Record<string, (params: unknown, rest: Rest) => Promise<unknown>>
const call = (<M extends keyof RestApi>(name: M, params: RestApi[M]['params']) => calls[name]!(params, gateway)) as Parameters<typeof publishTheme>[0]

const THEME: Palette = { version: 1, name: 'Dusk', dark: { 'nx-bg': '#14161a', 'nx-fg': '#e6e6e6' } }
const base64 = (bytes: Uint8Array) => btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(''))
const hash = async (bytes: Uint8Array) => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes as BufferSource)), (byte) => byte.toString(16).padStart(2, '0')).join('')
const SCENE = png(96, 64, (x, y) => (y < 30 ? [60, 40, 100 + x] : [70, 140, 70]))
const MASK = png(96, 64, (_, y) => (y < 30 ? [255, 0, 0] : [0, 0, 255]))
const READY: Ready = { scene: base64(SCENE), mask: base64(MASK), size: [96, 64], horizon: 0.47, sky: ['#3c2864', '#c87878'], clouds: 1.5, wind: 0.8 }
const items = () => world.rest!.published as { slug: string; manifest: { background?: object } }[]

describe('publishing a theme with a background', () => {
  it('uploads the scene and its mask as PNG, then publishes a manifest that names them', async () => {
    expect(await publishTheme(call, { id: 'custom-dusk', theme: THEME }, READY)).toEqual({ handle: 'sam', slug: 'custom-dusk' })
    expect(sent).toEqual([
      { path: 'POST /v1/profile/assets', type: 'image/png' },
      { path: 'POST /v1/profile/assets', type: 'image/png' },
      { path: 'POST /v1/profile/items', type: 'application/json' },
    ])
    expect(items()[0]!.manifest).toEqual({
      dark: { main: '#14161a', text: '#e6e6e6' },
      background: { kind: 'pixel-scene', scene: `sha256:${await hash(SCENE)}`, mask: `sha256:${await hash(MASK)}`, size: [96, 64], horizon: 0.47, sky: ['#3c2864', '#c87878'], clouds: 1.5, wind: 0.8 },
    })
  })
  it('publishes the colours alone when there is no background', async () => {
    await publishTheme(call, { id: 'custom-ink', theme: THEME })
    expect(sent.map(({ path }) => path)).toEqual(['POST /v1/profile/items'])
    expect(items()[0]!.manifest).toEqual({ dark: { main: '#14161a', text: '#e6e6e6' } })
  })
  it('keeps the background a theme already has when no other is given', async () => {
    await publishTheme(call, { id: 'custom-dusk', theme: THEME }, READY)
    const background = items()[0]!.manifest.background
    sent.length = 0
    await publishTheme(call, { id: 'custom-dusk-2', theme: { ...THEME, background } })
    expect(sent.map(({ path }) => path)).toEqual(['POST /v1/profile/items'])
    expect(items()[1]!.manifest.background).toEqual(background)
  })
  it('says in words why Gateway refuses a picture, and publishes nothing', async () => {
    const wide = png(600, 100, () => [0, 0, 0])
    const big = new Uint8Array(SCENE.length + 1_000_000)
    big.set(SCENE)
    await expect(publishTheme(call, { id: 'custom-dusk', theme: THEME }, { ...READY, scene: base64(wide) })).rejects.toThrow('A background is 64×64 to 512×288 pixels')
    await expect(publishTheme(call, { id: 'custom-dusk', theme: THEME }, { ...READY, scene: btoa('GIF89a') })).rejects.toThrow('Choose a PNG picture.')
    await expect(publishTheme(call, { id: 'custom-dusk', theme: THEME }, { ...READY, scene: base64(big) })).rejects.toThrow('over 1 MB')
    expect(sent.some(({ path }) => path === 'POST /v1/profile/items')).toBe(false)
  })
  it('refuses a picture Gateway kept at another size than the scene says', async () => {
    await expect(publishTheme(call, { id: 'custom-dusk', theme: THEME }, { ...READY, size: [128, 72] })).rejects.toThrow('not 128×72')
  })
})

describe('the catalog refuses', () => {
  it('a background whose pictures it does not have', async () => {
    const manifest = { dark: { main: '#14161a' }, background: { kind: 'pixel-scene', scene: `sha256:${'1'.repeat(64)}`, mask: `sha256:${'2'.repeat(64)}` } }
    await expect(call('colours.publish', { slug: 'custom-dusk', title: 'Dusk', summary: 'Dusk', manifest })).rejects.toThrow("Nexus doesn't have this theme's background pictures.")
  })
})
