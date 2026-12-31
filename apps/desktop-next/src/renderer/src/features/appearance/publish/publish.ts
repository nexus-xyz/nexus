import { type Background, backgroundJson, parseBackground } from '@shared/nexus-kit/theme-rules/background'
import type { Json } from '@shared/nexus-kit/theme-rules/json'
import { Refusal } from '@shared/nexus-kit/theme-rules/refusal'
import type { Palette } from '@shared/rest/colours'
import type { call as platformCall } from '@/services/platform'
import { manifest } from '../palette'

/** `call` of services/platform, or a test's own. */
export type Call = typeof platformCall

/** The pictures this device holds, by hash (backgrounds/pixel/pictures.ts): the PNG in base64, `sent` once Gateway has it. */
export interface Held {
  getState(): Readonly<Record<string, { png: string; sent?: boolean } | undefined>>
  put(hash: string, value: { png: string; sent?: boolean } | undefined): void
}

const UNKEPT = "This Nexus server can't keep theme backgrounds yet."
const hashOf = (ref: string) => ref.slice('sha256:'.length)

/**
 * Uploads one picture of a scene: its reference as Gateway stores it, once Gateway says it is the size the scene says.
 * Null when this Gateway keeps no pictures yet. The same picture again answers the same reference.
 */
export async function upload(call: Call, png: string, [w, h]: readonly [number, number]): Promise<`sha256:${string}` | null> {
  const kept = await call('colours.asset', { png })
  if (!kept) return null
  if (kept.width !== w || kept.height !== h) throw new Error(`Nexus kept a picture of this background at ${kept.width}×${kept.height} pixels, not ${w}×${h}.`)
  return kept.asset
}

/** The theme's background as the rules read it, or null. */
export function backgroundOf(theme: Palette): Background | null {
  if (theme.background === undefined) return null
  const read = parseBackground(theme.background as Json)
  return read instanceof Refusal ? null : read
}

/**
 * Publishes the theme the person wears, as it is: its colours, layout and background. A picture of the background that
 * this device holds and Gateway doesn't have yet is uploaded first; one this device doesn't hold is already on
 * Gateway. Throws in words, Gateway's refusals too.
 */
export async function publishTheme(call: Call, entry: { id: string; theme: Palette }, held: Held): Promise<{ handle: string; slug: string }> {
  let scene = backgroundOf(entry.theme)
  if (scene) {
    const refs = [scene.scene, scene.mask]
    for (const [at, ref] of refs.entries()) {
      const own = held.getState()[hashOf(ref)]
      if (!own || own.sent) continue
      const asset = await upload(call, own.png, scene.size)
      if (!asset) throw new Error(UNKEPT)
      held.put(hashOf(asset), { png: own.png, sent: true })
      refs[at] = asset
    }
    scene = { ...scene, scene: refs[0]!, mask: refs[1]! }
  }
  const layout = entry.theme.layout === undefined ? {} : { layout: entry.theme.layout }
  const published = { ...manifest(entry.theme), ...layout, ...(scene && { background: backgroundJson(scene) }) }
  return call('colours.publish', { slug: entry.id, title: entry.theme.name, summary: entry.theme.description || entry.theme.name, manifest: published })
}
