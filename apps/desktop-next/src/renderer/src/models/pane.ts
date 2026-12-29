import { useEffect } from 'react'
import { bySession, kept } from './kept'
import { scopedStore } from './scope'

// The pane beside a session: which tool is open there, how wide it is, and whether it takes the whole window. Each
// session keeps its own. In a narrow window the pane is a drawer over the conversation, with a choice of its own that
// starts closed and never overwrites the docked one (GPUI nexus-desktop-core/src/pane_layout.rs).

const NARROW = '(max-width: 1099px)'
const media = typeof matchMedia === 'function' ? matchMedia(NARROW) : undefined

interface PaneState {
  /** The tool that is open, by session. */
  open: Record<string, string | undefined>
  /** The same while the window is narrow. It does not last: widening brings the docked choice back. */
  drawer: Record<string, string | undefined>
  narrow: boolean
  /** Sessions whose pane takes the whole window. */
  max: Record<string, boolean | undefined>
}

/** What this device keeps of a session's pane. */
interface Kept {
  /** The tool it had when the person closed it. */
  last?: string
  /** The docked pane was open. It comes back so after a restart. */
  open?: boolean
  /** The width the person gave it. */
  width?: number
  /** The tabs the person or the agent opened beside the ones that are always there, in the order they opened. */
  tabs?: string[]
}

/** Tools that are a tab only once opened, and can be closed. The others are always there. */
export const CLOSABLE: ReadonlySet<string> = new Set(['browser', 'video'])
/** Tools with a view of their own that main lays over the page. It cannot slide with the pane, so the pane does not slide. */
export const LAID_OVER: ReadonlySet<string> = new Set(['browser', 'video'])

/** Tools that another part of the window may show instead: it answers true when it did. */
const elsewhere = new Map<string, (session: string) => boolean>()
export const showsElsewhere = (tool: string, show: (session: string) => boolean) => void elsewhere.set(tool, show)

export const usePane = scopedStore<PaneState>(() => ({ open: {}, drawer: {}, narrow: media?.matches ?? false, max: {} }))
const useKept = kept<Kept>('pane', { session: bySession })
const keptOf = (session: string): Kept => {
  const kept = useKept.getState()[session] ?? {}
  // Terminals were a tool of the pane once. They are in the panel under the page now.
  return kept.last === 'terminal' ? { ...kept, last: 'changes' } : kept
}
const keep = (session: string, change: Kept) => useKept.put(session, { ...keptOf(session), ...change })
/** The tool the pane had last, also when it is closed now. */
export const lastTool = (session: string) => keptOf(session).last
export const openTabs = (session: string) => keptOf(session).tabs
export const useOpenTabs = (session: string) => useKept((all) => all[session]?.tabs)

media?.addEventListener('change', ({ matches }) => usePane.setState({ narrow: matches, drawer: {}, max: {} }))

/** Which of the two choices the window goes by. */
const at = (narrow: boolean) => (narrow ? 'drawer' : 'open')
const shown = (s: PaneState, session: string) => s[at(s.narrow)][session]
/** The tool on screen beside a session. */
export const toolShown = (session: string) => shown(usePane.getState(), session)
const put = (s: PaneState, session: string, tool: string | undefined) => ({ [at(s.narrow)]: { ...s[at(s.narrow)], [session]: tool } })

/** A window that made no choice for a session takes the one this device kept. After that it goes its own way. */
export function restorePane(session: string) {
  const { open, last } = keptOf(session)
  if (open && !(session in usePane.getState().open)) usePane.setState((s) => ({ open: { ...s.open, [session]: last } }))
}
/** The drawer of a narrow window is not kept. */
const docked = (open: boolean) => (usePane.getState().narrow ? undefined : { open })

export function openTool(session: string, tool: string) {
  if (elsewhere.get(tool)?.(session)) return
  usePane.setState((s) => put(s, session, tool))
  const { last, tabs = [], open } = keptOf(session)
  const isNew = CLOSABLE.has(tool) && !tabs.includes(tool)
  if (last !== tool || isNew || (docked(true) && !open)) keep(session, { last: tool, ...docked(true), ...(isNew && { tabs: [...tabs, tool] }) })
}

/** Gives a tool its tab and shows nothing. The tab the person had stays the one they had. */
export function addTab(session: string, tool: string) {
  const { tabs = [] } = keptOf(session)
  if (CLOSABLE.has(tool) && !tabs.includes(tool)) keep(session, { tabs: [...tabs, tool] })
}

/** Takes a tab away. The one that was on screen gives way to `next`. */
export function closeTab(session: string, tool: string, next: string) {
  if (toolShown(session) === tool) usePane.setState((s) => put(s, session, next))
  const { last, tabs } = keptOf(session)
  keep(session, { tabs: tabs?.filter((one) => one !== tool), last: last === tool ? next : last })
}
export function closePane(session: string) {
  usePane.setState((s) => ({ ...put(s, session, undefined), max: { ...s.max, [session]: false } }))
  if (keptOf(session).open) keep(session, { ...docked(false) })
}
export const toggleTool = (session: string, tool: string) => (toolShown(session) === tool ? closePane(session) : openTool(session, tool))
/**
 * Closes the pane, or opens it with the tool it had, or with `usual`. `news`: a tool to show this time. The one the
 * person had is still kept, for the next time.
 */
export function togglePane(session: string, usual: string, news?: string) {
  if (toolShown(session)) closePane(session)
  else if (news) {
    addTab(session, news)
    usePane.setState((s) => put(s, session, news))
    keep(session, { last: lastTool(session) ?? usual, ...docked(true) })
  }
  else openTool(session, lastTool(session) ?? usual)
}
export function useOpenTool(session: string | undefined) {
  useEffect(() => {
    if (session) restorePane(session)
  }, [session])
  return usePane((s) => (session ? shown(s, session) : undefined))
}

export const setMaximized = (session: string, on: boolean) => usePane.setState(({ max }) => ({ max: { ...max, [session]: on } }))
export const useMaximized = (session: string | undefined) => usePane((s) => (session ? !!s.max[session] : false))
export const setSessionPaneWidth = (session: string, width: number) => keep(session, { width })
export const useSessionPaneWidth = (session: string) => useKept((all) => all[session]?.width)
