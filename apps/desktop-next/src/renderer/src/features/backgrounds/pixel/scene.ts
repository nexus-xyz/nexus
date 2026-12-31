import { type Background, parseBackground } from '@shared/nexus-kit/theme-rules/background'
import type { Json } from '@shared/nexus-kit/theme-rules/json'
import { Refusal } from '@shared/nexus-kit/theme-rules/refusal'
import { type Art, artOf, type Pick } from '../choice'

// A colour theme's `background` of kind `pixel-scene`: an image, its mask and bounded numbers, which this app's own
// shader draws (PixelScene.tsx). A theme holds no code and no external URL: the images are asset references, fetched
// from Gateway by their hash. The shared theme rules say what one is (nexus-kit/theme-rules/background.ts).

/**
 * A pixel scene as the rules read it: `scene` and `mask` are `sha256:` references to a PNG of exactly `size` (art
 * pixels: 64 to 512 wide, 64 to 288 high) and its mask (R sky, G cloud, B grass 255, trees 120, far hills 60);
 * `horizon` 0.2 to 0.8 of the height; `sky` 2 to 6 colours from the top down; `clouds` 0 to 4 art pixels a second;
 * `wind` 0 to 1.
 */
export type PixelSceneBackground = Background

/** `value` as a pixel scene, or null when the rules refuse any part of it: then the device's own background shows. */
export function readScene(value: unknown): PixelSceneBackground | null {
  if (value === undefined) return null
  const read = parseBackground(value as Json)
  return read instanceof Refusal ? null : read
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
export const hashOf = (ref: string) => ref.slice('sha256:'.length)

/** The theme's scene, read from its `background`. */
export const sceneOf = (theme: unknown): PixelSceneBackground | null => (typeof theme === 'object' && theme !== null ? readScene((theme as { background?: unknown }).background) : null)
