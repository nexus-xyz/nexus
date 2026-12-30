import { type Art, artOf, type Pick } from '../choice'

// A colour theme's `background` of kind `pixel-scene`: an image, its mask and bounded numbers, which this app's own
// shader draws (PixelScene.tsx). A theme holds no code and no external URL: the images are asset references, fetched
// from Gateway by their hash.
//
// TODO: switch to the kit's type and check (nexus-kit/theme-rules) once the shared rules carry `background`. Until
// then this reads it exactly as the rules will accept it, and refuses the whole background otherwise.

/** `sha256:` and 64 lower-case hex. */
export type AssetRef = `sha256:${string}`

export interface PixelSceneBackground {
  kind: 'pixel-scene'
  /** The picture, a PNG of exactly `size`. */
  scene: AssetRef
  /** What each pixel of the picture is, a PNG of the same size: R sky, G cloud, B grass (255), trees (120), far hills (60). */
  mask: AssetRef
  /** `[w, h]`, art pixels before any scaling: 64 to 512 wide, 64 to 288 high. */
  size: [number, number]
  /** Where the sky meets the land, as a share of the height: 0.2 to 0.8. */
  horizon: number
  /** 2 to 6 colours, `#rrggbb`, from the top of the sky down to the horizon. */
  sky: string[]
  /** Art pixels per second the cloud layer slides: 0 to 4. */
  clouds: number
  /** How strongly the grass sways: 0 to 1. */
  wind: number
}

const KEYS = ['kind', 'scene', 'mask', 'size', 'horizon', 'sky', 'clouds', 'wind']
const isRef = (value: unknown): value is AssetRef => typeof value === 'string' && /^sha256:[0-9a-f]{64}$/.test(value)
const within = (value: unknown, low: number, high: number): value is number => typeof value === 'number' && Number.isFinite(value) && value >= low && value <= high
const whole = (value: unknown, low: number, high: number) => within(value, low, high) && Number.isInteger(value)

/** `value` as a pixel scene, or null when any part of it is not one: then the device's own background shows. */
export function readScene(value: unknown): PixelSceneBackground | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null
  const o = value as Record<string, unknown>
  if (Object.keys(o).some((key) => !KEYS.includes(key))) return null
  const { kind, scene, mask, size, horizon, sky, clouds, wind } = o
  if (kind !== 'pixel-scene' || !isRef(scene) || !isRef(mask)) return null
  if (!Array.isArray(size) || size.length !== 2 || !whole(size[0], 64, 512) || !whole(size[1], 64, 288)) return null
  if (!within(horizon, 0.2, 0.8) || !within(clouds, 0, 4) || !within(wind, 0, 1)) return null
  if (!Array.isArray(sky) || sky.length < 2 || sky.length > 6 || !sky.every((colour) => typeof colour === 'string' && /^#[0-9a-f]{6}$/i.test(colour))) return null
  return { kind, scene, mask, size: [size[0] as number, size[1] as number], horizon, sky: [...sky] as string[], clouds, wind }
}

/** Where the worn theme's images are: being fetched, ready to draw, or one of them could not be had. */
export type SceneImages = 'none' | 'loading' | 'ready' | 'failed'
export type Shown = { kind: 'scene' } | { kind: 'art'; art: Art } | null

/**
 * What lies behind New session: the worn theme's scene while the person keeps it on and its images are there, else
 * the device's own art. Nothing while the images load, so the device's art doesn't flash first; a failed image falls
 * back to the device's art.
 */
export function shownBehind({ pick, themeScene }: { pick: Pick; themeScene: boolean }, images: SceneImages, now = Date.now()): Shown {
  if (themeScene && images === 'ready') return { kind: 'scene' }
  if (themeScene && images === 'loading') return null
  const art = artOf(pick, now)
  return art ? { kind: 'art', art } : null
}

/** The hash an asset is fetched by. */
export const hashOf = (ref: AssetRef) => ref.slice('sha256:'.length)

/** The theme's scene, read from its `background`. */
export const sceneOf = (theme: unknown): PixelSceneBackground | null => (typeof theme === 'object' && theme !== null ? readScene((theme as { background?: unknown }).background) : null)
