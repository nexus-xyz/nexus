import { check as checkTheme } from '@shared/nexus-kit/theme-rules'
import { type Background, backgroundJson } from '@shared/nexus-kit/theme-rules/background'
import { catalogColours, chosenPalette, manifest, sceneOfProposal, wearProposal } from '@/features/appearance'
import { wearThemeBackground } from '@/features/backgrounds'
import { defaultInterface, onRestore } from '@/models/interface'
import { failed, notify } from '@/models/notices'
import { type KeptColours, putKept, useKeptColours } from './keptColours'
import { useShown } from './shown'

// An agent's interface change (`propose_interface`): the window checks it, shows it at once as a preview, and the person
// keeps or discards it. Left alone, it goes back by itself after `WAIT_MS`. The engine never hears the choice
// (docs/protocol/README.md, "The interface commands"); it can only take a change back by its `change_id`, while the
// window still wears it (`undo_interface`).

/** How long a preview waits for the person before it goes back. */
export const WAIT_MS = 30_000

type Mode = Record<string, string>
/** A theme's colours, by the catalog's token names (`main`, `text`…), in lower-case hex. */
export interface Colours {
  light?: Mode
  dark?: Mode
}
/** Why a change is not shown: the theme rules' stable `code`, where (`dark.main`), and words for the agent. */
export interface Refusal {
  code: string
  at: string
  message: string
}

/** Words for the agent; the codes are the theme rules' (nexus-kit/theme-rules/refusal.ts). */
const WORDS: Record<string, string> = {
  not_object: 'Give an object.',
  unknown_field: 'A change holds light, dark, layout and background, and nothing else.',
  no_mode: 'The change sets no colours: give light, dark or both.',
  empty_mode: 'A mode sets no token.',
  unknown_token: 'That is no token of a catalog theme.',
  bad_colour: 'Write a colour #rrggbb (or #rrggbbaa where no text sits).',
  translucent_text: 'Text, and what lies under text, is written #rrggbb, with no alpha.',
  low_contrast: 'Text would be too hard to read on its background.',
  unsupported: 'The preview in the Nexus app for Electron shows colours and a background: propose them without a layout.',
  no_theme: 'The person wears Nexus\'s own colours, which are no theme a background can go with: propose colours with it.',
  default_interface: 'This window wears the default interface, which the person chose to get out of a theme that went wrong. It shows no proposals.',
}

/**
 * The colours `change` shows, or why this window does not show it. The kit's rules for a catalog manifest decide
 * (`@shared/nexus-kit/theme-rules`, shared with crates/nexus-theme-rules); they refuse at the first thing wrong.
 */
export function check(change: unknown): { colours: Colours } | { refusals: Refusal[] } {
  const answer = checkTheme('catalog_manifest', change)
  const refuse = (code: string, at: string) => ({ refusals: [{ code, at, message: WORDS[code] ?? 'The theme rules refuse this change.' }] })
  if (!answer.ok) return refuse(answer.code, answer.at)
  // The preview shows colours only, and a part of a change never shows alone.
  if (answer.layout === true) return refuse('unsupported', 'layout')
  if (answer.background === true) return refuse('unsupported', 'background')
  const mode = (value: unknown) => (value && typeof value === 'object' ? (value as Mode) : undefined)
  const [light, dark] = [mode(answer.light), mode(answer.dark)]
  return { colours: { ...(light && { light }), ...(dark && { dark }) } }
}

/** The person's own colours, in catalog form. */
function own(): Colours | undefined {
  const palette = chosenPalette.getState().current
  return palette ? manifest(palette) : undefined
}
const overNow = () => JSON.stringify(own() ?? null)

/** What the person kept, in every window (./keptColours.ts), while their own colours are those it was kept over. */
function kept(): KeptColours | null {
  const one = useKeptColours.getState().current
  return one && one.over === overNow() ? one : null
}

/**
 * The change on show in this window, with all it shows: what was kept, and the change over it, and the pixel scene it
 * draws behind the app when it brings one.
 */
let preview: { id: string; change: Colours; scene?: Background; timer: ReturnType<typeof setTimeout> } | null = null

/** Behind the app: the scene on show, or the worn theme's own background again. */
function drawBehind(scene: Background | undefined) {
  wearThemeBackground(scene ? backgroundJson(scene) : chosenPalette.getState().current?.background)
}

function merge(under: Colours | undefined, over: Colours): Colours {
  const out: Colours = {}
  for (const mode of ['light', 'dark'] as const) if (under?.[mode] || over[mode]) out[mode] = { ...under?.[mode], ...over[mode] }
  return out
}

const STYLE = 'nx-agent-interface'
/** Shows `change` over the person's own colours: a style of its own, so that their theme stays as it is underneath. */
function paint(change: Colours | undefined) {
  if (typeof document === 'undefined') return
  document.getElementById(STYLE)?.remove()
  // A window of the default interface wears none of the person's colours, an agent's kept ones neither (models/surface.ts).
  if (!change || defaultInterface) return
  const now = getComputedStyle(document.documentElement)
  const lines: string[] = []
  for (const [token, targets] of Object.entries(catalogColours)) {
    const [light, dark] = [change.light?.[token], change.dark?.[token]]
    if (!light && !dark) continue
    for (const target of targets) {
      const property = `--color-${target}`
      const base = now.getPropertyValue(property).trim()
      if ((!light || !dark) && !base) continue
      lines.push(`${property}: light-dark(${light ?? base}, ${dark ?? base}) !important;`)
    }
  }
  if (!lines.length) return
  const style = document.createElement('style')
  style.id = STYLE
  style.textContent = `:root { ${lines.join(' ')} }`
  document.head.append(style)
}

/** What the window shows now, preview included. */
export const showing = (): Colours | undefined => preview?.change ?? kept()?.change

function settle() {
  if (preview) clearTimeout(preview.timer)
  if (preview?.scene) drawBehind(undefined)
  preview = null
  useShown.setState({ shown: null })
  paint(kept()?.change)
}

type Proposed = { shown: boolean; refusals: Refusal[]; change_id?: string }
const refused = (code: string, at = ''): Proposed => ({ shown: false, refusals: [{ code, at, message: WORDS[code]! }] })

/** The colours of `change` as the rules check them, over what the window wears; or why not. */
function checkColours(change: unknown): { colours: Colours } | { refusals: Refusal[] } {
  const checked = check(change)
  if ('refusals' in checked) return checked
  // The rules again on what the window would wear: the person's colours, what they kept, and the change over them.
  // Each may pass alone and not together, such as kept grey text and a proposed darker background.
  const whole = check(merge(worn(), checked.colours))
  return 'refusals' in whole ? whole : checked
}

function show(colours: Colours, why: string, scene?: Background): Proposed {
  if (preview) settle()
  const id = `ic_${crypto.randomUUID().slice(0, 8)}`
  const timer = setTimeout(() => discard(id), WAIT_MS)
  preview = { id, change: merge(kept()?.change, colours), ...(scene && { scene }), timer }
  useShown.setState({ shown: { id, why, until: Date.now() + WAIT_MS } })
  paint(preview.change)
  if (scene) drawBehind(scene)
  return { shown: true, refusals: [], change_id: id }
}

/** Shows `change` as a preview, in place of one that waits (that one goes back). Answers what `propose_interface` does. */
export function propose(change: unknown, why: string): Proposed {
  if (defaultInterface) return refused('default_interface')
  const checked = checkColours(change)
  return 'refusals' in checked ? { shown: false, refusals: checked.refusals } : show(checked.colours, why)
}

/**
 * `propose`, for a change that may bring a `background` too: a pixel scene drawn behind the app (appearance's
 * publish/agentScene.ts reads it: a picture made into a scene, or a scene with its mask). Its colours, if any, are
 * checked as any change's. A background alone needs a theme under it: Nexus's own colours are none.
 */
export async function proposeWithBackground(change: unknown, why: string): Promise<Proposed> {
  const background = change && typeof change === 'object' && !Array.isArray(change) ? (change as { background?: unknown }).background : undefined
  if (background === undefined) return propose(change, why)
  if (defaultInterface) return refused('default_interface')
  const rest = Object.fromEntries(Object.entries(change as object).filter(([key]) => key !== 'background'))
  let colours: Colours = {}
  if (Object.keys(rest).length) {
    const checked = checkColours(rest)
    if ('refusals' in checked) return { shown: false, refusals: checked.refusals }
    colours = checked.colours
  } else if (!Object.keys(worn()).length) return refused('no_theme', 'background')
  const made = await sceneOfProposal(background)
  if ('refused' in made) return { shown: false, refusals: [made.refused] }
  return show(colours, why, made.scene)
}

/** The person keeps preview `id`, in every window. False: it is no longer on show. */
export function keep(id: string): boolean {
  if (preview?.id !== id) return false
  const { change, scene } = preview
  clearTimeout(preview.timer)
  preview = null
  useShown.setState({ shown: null })
  if (scene) {
    // A scene becomes the person's theme, with the colours on screen in it: what they made with the agent is then
    // their current theme. Until it is saved the scene stays drawn.
    const colours = merge(own(), change)
    void wearProposal(scene, colours).then(
      () => notify('Theme kept', { tone: 'success' }),
      (error: unknown) => {
        drawBehind(undefined)
        paint(kept()?.change)
        failed("Couldn't keep this background")(error)
      },
    )
    return true
  }
  // Every window paints it when the store changes, this one too (below).
  putKept({ id, change, before: kept(), over: overNow() })
  return true
}

/** Preview `id` goes back, from the person or its time. False: it is no longer on show. */
export function discard(id: string): boolean {
  if (preview?.id !== id) return false
  settle()
  return true
}

/** The agent's undo: takes back change `id` only while the window still wears it, as the preview or as the last one
 *  kept with no preview over it. */
export function undo(id: string): boolean {
  if (discard(id)) return true
  const now = kept()
  if (now?.id !== id || preview) return false
  putKept(now.before)
  return true
}

/** What `read_interface` answers: the person's colours with what they kept over them, or null for Nexus's own, and
 *  whether a preview waits. */
export function read(): { worn: Colours | null; pending: boolean } {
  const now = defaultInterface ? {} : worn()
  return { worn: Object.keys(now).length ? now : null, pending: !!preview }
}

/** The person's colours (catalog names) with what they kept over them, without a preview. */
function worn(): Colours {
  return merge(own(), kept()?.change ?? {})
}

/** Nothing shown here, and nothing kept in any window. */
export function forget() {
  putKept(null)
  settle()
}

// What was kept shows in every window, at once: when another window keeps or takes back a change, and when the person
// chooses other colours themselves (then what an agent kept over the old ones gives way, and a preview goes back).
useKeptColours.subscribe(() => preview || paint(kept()?.change))
// "Restore default interface" runs in every open window: nothing kept anywhere, and a preview here goes back.
onRestore(forget)
chosenPalette.subscribe(({ current }, { current: was }) => {
  if (JSON.stringify(current) === JSON.stringify(was)) return
  if (preview) settle()
  else paint(kept()?.change)
})
paint(kept()?.change)
