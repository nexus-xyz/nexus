import { type Background, backgroundJson, parseBackground } from '@shared/nexus-kit/theme-rules/background'
import type { Json } from '@shared/nexus-kit/theme-rules/json'
import { Refusal } from '@shared/nexus-kit/theme-rules/refusal'
import type { call as platformCall } from '@/services/platform'

/** `call` of services/platform, or a test's own. */
export type Call = typeof platformCall

/** The pictures this device holds, by hash (backgrounds/pixel/pictures.ts): the PNG in base64, `sent` once Gateway has it. */
export interface Held {
  getState(): Readonly<Record<string, { png: string; sent?: boolean } | undefined>>
  put(hash: string, value: { png: string; sent?: boolean } | undefined): void
}

type Mode = Record<string, string>
/**
 * What is on screen, as a catalog theme: its name, its colours in the catalog's token names, its layout and the pixel
 * scene drawn behind the app. `art`: the background drawn is Nexus's own art (lattice, orbits…), which is not published.
 */
export interface Current {
  name: string
  description?: string
  colours: { light?: Mode; dark?: Mode }
  layout?: unknown
  background: Background | null
  art?: string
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

/** A theme's `background` as the rules read it, or null. */
export function readBackground(background: unknown): Background | null {
  if (background === undefined) return null
  const read = parseBackground(background as Json)
  return read instanceof Refusal ? null : read
}

/**
 * Uploads the pictures of `scene` that this device holds and Gateway doesn't have yet, and answers the scene with
 * Gateway's references. A picture this device doesn't hold is already on Gateway. With `required`, a Gateway that keeps
 * no pictures is an error; else such a picture keeps its own reference.
 */
export async function sendPictures(call: Call, held: Held, scene: Background, required: boolean): Promise<Background> {
  const refs = [scene.scene, scene.mask]
  for (const [at, ref] of refs.entries()) {
    const own = held.getState()[hashOf(ref)]
    if (!own || own.sent) continue
    const asset = await upload(call, own.png, scene.size)
    if (!asset) {
      if (required) throw new Error(UNKEPT)
      continue
    }
    held.put(hashOf(asset), { png: own.png, sent: true })
    refs[at] = asset
  }
  return { ...scene, scene: refs[0]!, mask: refs[1]! }
}

/** A catalog slug from a theme's name: lower-case letters, digits and single hyphens, at most 48. */
export function slugOf(name: string): string {
  const slug = name.normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 48).replace(/-+$/, '')
  return slug || 'theme'
}

/**
 * Publishes what is on screen, exactly: its colours, layout and pixel scene. The scene's pictures that Gateway doesn't
 * have yet are uploaded first. The slug comes from the name; publishing the same name again is a new version of it.
 * Throws in words, Gateway's refusals too.
 */
export async function publishCurrent(call: Call, current: Current, held: Held): Promise<{ handle: string; slug: string }> {
  const scene = current.background && (await sendPictures(call, held, current.background, true))
  const manifest = { ...current.colours, ...(current.layout !== undefined && { layout: current.layout }), ...(scene && { background: backgroundJson(scene) }) }
  return call('colours.publish', { slug: slugOf(current.name), title: current.name, summary: current.description || current.name, manifest })
}
