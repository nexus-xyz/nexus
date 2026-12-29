import { catalogColours, chosenPalette, manifest } from '@/features/appearance'
import { checkColours, type Colours, type Refusal } from '@/lib/themeRules'
import { useShown } from './shown'

// An agent's interface change (`propose_interface`): the window checks it, shows it at once as a preview, and the person
// keeps or discards it. Left alone, it goes back by itself after `WAIT_MS`. The engine never hears the choice
// (docs/protocol/README.md, "The interface commands"); it can only take a change back by its `change_id`, while the
// window still wears it (`undo_interface`).

/** How long a preview waits for the person before it goes back. */
export const WAIT_MS = 30_000

/** Each reason this window does not show `change`: none, and it does. */
export function check(change: unknown): Refusal[] {
  const refusals = checkColours(change)
  // Nothing here arranges from a theme's layout yet (docs/ARRANGEMENT.md), and a part of a change never shows alone.
  if (typeof change === 'object' && change !== null && 'layout' in change)
    refusals.push({ code: 'unsupported', at: 'layout', message: 'The Nexus app for Electron does not arrange the window from a layout yet: propose colours alone.' })
  return refusals
}

/** A change the person kept, over the one before it. */
interface Kept {
  id: string
  change: Colours
  before: Kept | null
}
let kept: Kept | null = null
/** The change on show, with all it shows: what was kept, and the change over it. */
let preview: { id: string; change: Colours; timer: ReturnType<typeof setTimeout> } | null = null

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
  if (!change) return
  const now = getComputedStyle(document.documentElement)
  const lines: string[] = []
  for (const [token, target] of Object.entries(catalogColours)) {
    const [light, dark] = [change.light?.[token], change.dark?.[token]]
    if (!light && !dark) continue
    const property = `--color-${target}`
    const base = now.getPropertyValue(property).trim()
    lines.push(`${property}: light-dark(${light ?? base}, ${dark ?? base}) !important;`)
  }
  if (!lines.length) return
  const style = document.createElement('style')
  style.id = STYLE
  style.textContent = `:root { ${lines.join(' ')} }`
  document.head.append(style)
}

/** What the window shows now, preview included. */
export const showing = (): Colours | undefined => preview?.change ?? kept?.change

function settle() {
  if (preview) clearTimeout(preview.timer)
  preview = null
  useShown.setState({ shown: null })
  paint(kept?.change)
}

/** Shows `change` as a preview, in place of one that waits (that one goes back). Answers what `propose_interface` does. */
export function propose(change: unknown, why: string): { shown: boolean; refusals: Refusal[]; change_id?: string } {
  const refusals = check(change)
  if (refusals.length) return { shown: false, refusals }
  if (preview) settle()
  const id = `ic_${crypto.randomUUID().slice(0, 8)}`
  const timer = setTimeout(() => discard(id), WAIT_MS)
  preview = { id, change: merge(kept?.change, change as Colours), timer }
  useShown.setState({ shown: { id, why, until: Date.now() + WAIT_MS } })
  paint(preview.change)
  return { shown: true, refusals: [], change_id: id }
}

/** The person keeps preview `id`. False: it is no longer on show. */
export function keep(id: string): boolean {
  if (preview?.id !== id) return false
  kept = { id, change: preview.change, before: kept }
  settle()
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
  if (kept?.id !== id || preview) return false
  kept = kept.before
  paint(kept?.change)
  return true
}

/** What `read_interface` answers: the person's colours with what they kept over them, or null for Nexus's own, and
 *  whether a preview waits. */
export function read(): { worn: Colours | null; pending: boolean } {
  const palette = chosenPalette.getState().current
  const own = palette && manifest(palette)
  const worn = kept ? merge(own, kept.change) : own
  return { worn: worn && Object.keys(worn).length ? worn : null, pending: !!preview }
}

/** The person chose other colours themselves: what an agent changed gives way. */
chosenPalette.subscribe(({ current }, { current: was }) => {
  if (JSON.stringify(current) === JSON.stringify(was)) return
  forget()
})

/** Nothing shown or kept. */
export function forget() {
  kept = null
  settle()
}
