import { deviceStore } from '@/models/scope'
import { onOtherWindow, readJson, writeJson } from '@/services/persist'

// Which art lies behind New session, how strong it is, whether it moves and whether Meadow is coloured. This device keeps it.

/** In the order that Daily goes through them. */
export const ARTS = ['eclipse', 'lattice', 'orbits', 'convergence', 'moire', 'horizon', 'meadow'] as const
export type Art = (typeof ARTS)[number]
export type Pick = 'none' | 'daily' | Art
export type Strength = 'faint' | 'normal' | 'bold'
export interface Choice {
  pick: Pick
  strength: Strength
  motion: boolean
  /** Meadow in its own colours instead of the theme's ink. Only Meadow has them; the choice stays while another art shows. */
  coloured: boolean
  /** The worn colour theme's own background, when it has one, in place of `pick`. On unless the person turns it off. */
  themeScene: boolean
}

const PICKS: readonly unknown[] = ['none', 'daily', ...ARTS]
/** What cannot be read is the usual. */
export function choiceOf(saved: Partial<Record<keyof Choice, unknown>>): Choice {
  return {
    pick: PICKS.includes(saved.pick) ? (saved.pick as Pick) : 'none',
    strength: saved.strength === 'faint' || saved.strength === 'bold' ? saved.strength : 'normal',
    motion: saved.motion !== false,
    coloured: saved.coloured === true,
    themeScene: saved.themeScene !== false,
  }
}

const KEY = 'background'
const read = () => choiceOf(readJson<object>(KEY, {}, (v): v is object => typeof v === 'object' && v !== null))
export const useChoice = deviceStore(read)
export function choose(change: Partial<Choice>) {
  useChoice.setState(change)
  writeJson(KEY, useChoice.getState())
}
// Every open window wears the same background: another one hears the choice at once, as with the color theme.
onOtherWindow((key) => key === KEY && useChoice.setState(read(), true))
/** No art, as the app comes. */
export const chooseDefault = () => choose(choiceOf({}))

/** The art of the choice on a day: Daily has another each day, and each one once in as many days as there are arts. */
export function artOf(pick: Pick, now = Date.now()): Art | undefined {
  if (pick === 'none') return undefined
  return pick === 'daily' ? ARTS[Math.floor(now / 86_400_000) % ARTS.length] : pick
}

/**
 * The worn colour theme's `background`, as it came. Appearance tells it each time the theme changes (its register.ts),
 * so New session doesn't load the theme rules to read it.
 */
export const useThemeBackground = deviceStore<{ background: unknown }>(() => ({ background: undefined }))
export const wearThemeBackground = (background: unknown) => useThemeBackground.setState({ background })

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
