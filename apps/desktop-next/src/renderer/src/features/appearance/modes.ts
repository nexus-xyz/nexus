import { type BackgroundChoice, chooseBackground, useBackground } from '@/features/backgrounds'
import { deviceStore } from '@/models/scope'
import { type Arrangement, currentArrangement, setArrangement } from '@/models/registry'
import { onOtherWindow, readJson, writeJson } from '@/services/persist'

// Work modes: ready-made interfaces for a way of working, chosen in Settings › Appearance. A mode is a layout
// (docs/ARRANGEMENT.md) and a background. It keeps Nexus's own colors. Choosing None puts back what the person had.

/** The terminal and the editor: their title-bar buttons, commands and session menu items. */
const CODE = [
  'slot:terminal',
  'slot:ide',
  'slot:ide.session',
  'command:terminal.toggle',
  'command:terminal.new',
  'command:terminal.split',
  'command:terminal.maximize',
  'command:ide.toggle',
  'command:ide.session',
  'menu:session.terminal',
  'menu:session.editor',
]

export interface Mode {
  label: string
  /** What it does, under the tiles. */
  about: string
  arrangement: Arrangement
  background: BackgroundChoice['pick']
}

export const MODES = {
  research: {
    label: 'Research',
    about: 'Puts the Browser, files and artifacts first. Hides the terminal, the editor and changes. Search still finds them.',
    arrangement: { hide: [...CODE, 'tool:changes', 'command:changes.toggle'], order: ['tool:browser', 'tool:files', 'tool:artifacts', 'command:browser.toggle'] },
    background: 'horizon',
  },
  chat: {
    label: 'Chat',
    about: 'Puts channels and bots first. Hides the terminal, the editor, changes, files and commands. Search still finds them.',
    arrangement: {
      hide: [...CODE, 'tool:changes', 'tool:files', 'tool:commands', 'command:changes.toggle', 'command:files.find', 'menu:session.copy-branch', 'menu:session.remove-worktree'],
      order: ['rail:channels', 'command:bot.new', 'command:session.new'],
    },
    background: 'meadow',
  },
  review: {
    label: 'Review',
    about: 'Puts changes, files, the editor and the terminal first. Hides nothing.',
    arrangement: { order: ['tool:changes', 'tool:files', 'slot:ide', 'slot:terminal', 'command:changes.toggle', 'command:files.find', 'command:ide.toggle', 'menu:session.editor'] },
    background: 'none',
  },
} as const satisfies Record<string, Mode>

export type ModeId = keyof typeof MODES
const isMode = (id: unknown): id is ModeId => typeof id === 'string' && Object.hasOwn(MODES, id)

interface Saved {
  mode?: ModeId
  /** What the person had before the mode, to put back with None. */
  before?: { arrangement: Arrangement | null; background: BackgroundChoice['pick']; coloured?: boolean }
  /** With no mode: the person's own layout that None put back, so other windows and the next start wear it too. */
  layout?: Arrangement
}

const KEY = 'work-mode'
const read = (): Saved => {
  const saved = readJson<Saved>(KEY, {}, (v): v is Saved => typeof v === 'object' && v !== null)
  if (isMode(saved.mode)) return saved
  return typeof saved.layout === 'object' && saved.layout !== null ? { layout: saved.layout } : {}
}
export const useMode = deviceStore<Saved>(read)
const save = (next: Saved) => {
  useMode.setState(next, true)
  writeJson(KEY, next)
}

/** The same hides and order, whichever object holds them. No arrangement is the same as an empty one. */
export const sameArrangement = (a: Arrangement | null, b: Arrangement | null) => JSON.stringify([a?.hide ?? [], a?.order ?? []]) === JSON.stringify([b?.hide ?? [], b?.order ?? []])

/** Wears a mode, or with `none` takes it off and puts back what the person had while the mode left it as it was. */
export function chooseMode(id: ModeId | 'none') {
  const { mode, before } = useMode.getState()
  if (id === mode) return
  const worn = mode && MODES[mode]
  const { pick, coloured } = useBackground.getState()
  const now = { arrangement: currentArrangement(), background: pick, coloured }
  // What the person changed while in a mode is theirs. A mode leaves Meadow's colours as the person had them (Chat
  // shows Meadow coloured or in the theme's ink, as they chose), so what the mode left is what was saved before it.
  const theirs = {
    arrangement: worn && sameArrangement(now.arrangement, worn.arrangement) ? (before?.arrangement ?? null) : now.arrangement,
    background: worn && now.background === worn.background ? (before?.background ?? 'none') : now.background,
    coloured: worn && now.coloured === (before?.coloured ?? now.coloured) ? (before?.coloured ?? now.coloured) : now.coloured,
  }
  if (id === 'none') {
    setArrangement(theirs.arrangement)
    if (theirs.background !== now.background || theirs.coloured !== now.coloured) chooseBackground({ pick: theirs.background, coloured: theirs.coloured })
    save(theirs.arrangement ? { layout: theirs.arrangement } : {})
    return
  }
  const next = MODES[id]
  setArrangement(next.arrangement)
  if (next.background !== now.background) chooseBackground({ pick: next.background })
  save({ mode: id, before: theirs })
}

/** Restore default interface: no mode, and nothing to put back. */
export const forgetMode = () => save({})

/** The person's own layer that a choice leaves. */
const layerOf = ({ mode, layout }: Saved): Arrangement | null => (mode ? MODES[mode].arrangement : (layout ?? null))

/** At start: the layout of the mode this device wears, or the one None put back. The background keeps itself. */
export function wearSavedMode() {
  const saved = useMode.getState()
  if (saved.mode || saved.layout) setArrangement(layerOf(saved))
}

// Every open window wears the same mode: another one hears the choice, None and Restore default interface at once, as
// with the color theme. The background comes through its own key (features/backgrounds/choice.ts).
onOtherWindow((key) => {
  if (key !== KEY) return
  const saved = read()
  useMode.setState(saved, true)
  setArrangement(layerOf(saved))
})
