import { type Background, backgroundJson, parseBackground } from '@shared/nexus-kit/theme-rules/background'
import type { Json } from '@shared/nexus-kit/theme-rules/json'
import { Refusal } from '@shared/nexus-kit/theme-rules/refusal'
import type { Palette } from '@shared/rest/colours'
import type { call as platformCall } from '@/services/platform'
import { manifest } from '../palette'

/** A background made ready to publish: its two PNGs in base64 and the numbers the person set. */
export interface Ready {
  scene: string
  mask: string
  size: [number, number]
  horizon: number
  sky: string[]
  clouds: number
  wind: number
}

/** `call` of services/platform, or a test's own. */
type Call = typeof platformCall

/** Keeps one picture on Gateway: its reference, once Gateway says it is the size the scene says. */
async function keep(call: Call, png: string, [w, h]: [number, number]) {
  const { asset, width, height } = await call('colours.asset', { png })
  if (width !== w || height !== h) throw new Error(`Nexus kept this picture at ${width}×${height} pixels, not ${w}×${h}. Choose it again.`)
  return asset
}

/**
 * Publishes the person's theme `entry` to the catalog, with `background` when there is one: its scene and mask are
 * uploaded first, then the manifest names them by their reference. A theme that already has a background (its
 * pictures are on Gateway) keeps it when no other is given. Throws in words, Gateway's refusals too.
 */
export async function publishTheme(call: Call, entry: { id: string; theme: Palette }, background?: Ready): Promise<{ handle: string; slug: string }> {
  const colours = manifest(entry.theme)
  const own = entry.theme.background === undefined ? null : parseBackground(entry.theme.background as Json)
  let scene: Background | null = own instanceof Refusal ? null : own
  if (background) {
    const { size, horizon, sky, clouds, wind } = background
    const art = await keep(call, background.scene, size)
    const mask = await keep(call, background.mask, size)
    scene = { scene: art, mask, size, horizon, sky, clouds, wind }
  }
  return call('colours.publish', { slug: entry.id, title: entry.theme.name, summary: entry.theme.description || entry.theme.name, manifest: { ...colours, ...(scene && { background: backgroundJson(scene) }) } })
}
