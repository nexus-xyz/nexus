import { type AgentNode, flat } from './crewTree'

// Each agent of a session has a colour of its own, the same in the list and on the map, so the eye finds it in both.

export type Hue = 'iris' | 'ice' | 'apricot' | 'mint' | 'orchid'
const ORDER: readonly Hue[] = ['iris', 'ice', 'apricot', 'mint', 'orchid']

/** The strip at an agent's start. */
export const RAIL: Record<Hue, string> = { iris: 'bg-note-iris', ice: 'bg-note-ice', apricot: 'bg-note-apricot', mint: 'bg-note-mint', orchid: 'bg-note-orchid' }

/** Its colour for a drawing in `currentColor`, such as its activity. */
export const INK: Record<Hue, string> = { iris: 'text-note-iris', ice: 'text-note-ice', apricot: 'text-note-apricot', mint: 'text-note-mint', orchid: 'text-note-orchid' }

/** The colours given, by session: an agent keeps its colour while the app runs, and one that comes later takes the next. */
const given = new Map<string, Map<string, Hue>>()

export function huesOf(root: AgentNode): ReadonlyMap<string, Hue> {
  let hues = given.get(root.session)
  if (!hues) given.set(root.session, (hues = new Map()))
  for (const node of flat(root)) if (!hues.has(node.id)) hues.set(node.id, ORDER[hues.size % ORDER.length]!)
  return hues
}

export const hueOf = (hues: ReadonlyMap<string, Hue>, id: string): Hue => hues.get(id) ?? 'iris'
