import { platform } from '@/services/platform'
import { useSettings } from './settings'

// How see-through the window is (Settings, Appearance, Transparency), with the numbers of the GPUI app's frost.rs. The
// system blurs what is behind the window; the page tints it, and blurs what lies under its own floating things.

/** Both from 0 to 100. Nothing shows through at `seeThrough` 0. `blur` 50 is 16 px. */
export interface Glass {
  seeThrough: number
  blur: number
}
export type Preset = 'opaque' | 'frost' | 'glass'
export const PRESETS: Record<Preset, Glass> = { opaque: { seeThrough: 0, blur: 50 }, frost: { seeThrough: 40, blur: 50 }, glass: { seeThrough: 70, blur: 50 } }
const MOST_BLUR = 32
const OPAQUE = PRESETS.opaque

/** Opaque is every choice at 0. Undefined: one of the person's own. */
export function presetOf({ seeThrough, blur }: Glass): Preset | undefined {
  if (seeThrough === 0) return 'opaque'
  return (Object.keys(PRESETS) as Preset[]).find((name) => PRESETS[name].seeThrough === seeThrough && PRESETS[name].blur === blur)
}

/** What the alphas are at opaque, Frost, Glass and the clearest. Between two of them, a straight line. */
const POINTS = [0, 40, 70, 100]
const ALPHAS = {
  'wash-dark': [1, 0.85, 0.56, 0.45],
  'wash-light': [1, 0.6, 0.5, 0.4],
  'veil-dark': [1, 0.89, 0.88, 0.82],
  'veil-light': [1, 0.9, 0.88, 0.84],
  'surface-dark': [1, 0.86, 0.65, 0.55],
  'surface-light': [1, 0.78, 0.65, 0.55],
}
function along(values: number[], at: number): number {
  const next = Math.max(1, POINTS.findIndex((point) => at <= point))
  const [low, high] = [POINTS[next - 1]!, POINTS[next]!]
  const [from, to] = [values[next - 1]!, values[next]!]
  return Math.round((from + ((to - from) * (at - low)) / (high - low)) * 255) / 255
}

/** The page's root carries these while the window is see-through. */
export function glassStyle({ seeThrough, blur }: Glass): Record<string, string> {
  return {
    ...Object.fromEntries(Object.entries(ALPHAS).map(([name, values]) => [`--${name}`, along(values, seeThrough).toFixed(4)])),
    '--glass-blur': `${(blur / 100) * MOST_BLUR}px`,
    '--glass-more': String(Math.min(1, Math.max(0, (seeThrough - 40) / 30))),
  }
}

/** Why the window stays solid whatever the person picks. */
export type Solid = 'nothing-blurs' | 'system'
const reduced = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-transparency: reduce)') : undefined
/** Pictures of the look where nothing blurs: a painted desktop behind the page (`?wallpaper`). */
const painted = typeof location === 'object' && new URLSearchParams(location.search).has('wallpaper')
const solidNow = (): Solid | undefined => (painted ? undefined : !platform().has.glass ? 'nothing-blurs' : reduced?.matches ? 'system' : undefined)

/** What the person chose, whether or not it can show here. */
export function useGlass() {
  const seeThrough = useSettings((s) => s.seeThrough)
  const blur = useSettings((s) => s.blur)
  const why = solidNow()
  return { seeThrough, blur, preset: presetOf({ seeThrough, blur }), available: !why, why }
}
const held = (value: number) => Math.min(100, Math.max(0, Math.round(value)))
export const setGlass = (glass: Partial<Glass>) => {
  const { seeThrough, blur } = useSettings.getState()
  useSettings.setState({ seeThrough: held(glass.seeThrough ?? seeThrough), blur: held(glass.blur ?? blur) })
}

/** Draws the window as chosen, now and on every change. `tell` hears whether the desktop must show through. */
export function applyGlass(tell: (seeThrough: boolean) => void) {
  const root = document.documentElement
  let last = ''
  const apply = () => {
    const { seeThrough, blur } = useSettings.getState()
    const glass = solidNow() ? OPAQUE : { seeThrough, blur }
    const now = JSON.stringify(glass)
    if (now === last) return
    const through = glass.seeThrough > 0
    if (through !== root.hasAttribute('data-glass') || !last) tell(through && !painted)
    last = now
    root.toggleAttribute('data-glass', through)
    root.toggleAttribute('data-wallpaper', through && painted)
    for (const [name, value] of Object.entries(glassStyle(glass))) root.style.setProperty(name, value)
  }
  apply()
  useSettings.subscribe(apply)
  reduced?.addEventListener('change', apply)
}
