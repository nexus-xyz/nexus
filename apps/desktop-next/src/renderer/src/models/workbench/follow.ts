import { bySession, kept } from '../kept'
import { isIde } from '../ide'
import { addTab, CLOSABLE, openTool, togglePane, toolShown } from '../pane'
import { scopedStore } from '../scope'
import { artifactOf, pageKey, showArtifact } from './artifacts'
import { filesView, openFile } from './files'

// Following the agent: the side pane goes to what the agent touches. Once the person does something in the pane it
// stays where it is, and counts what it did not show.

export interface Target {
  tool: 'changes' | 'files' | 'agents' | 'commands' | 'browser' | 'video' | 'artifacts'
  /** The file, for changes and files. */
  path?: string
  line?: number
  /** The page that the agent wrote, for artifacts. */
  page?: string
}

interface Follow {
  /** The newest thing the agent touched. A new object each time. */
  target: Record<string, Target | undefined>
  missed: Record<string, number | undefined>
  /** Tools with something the person did not see, by session. */
  dots: Record<string, Record<string, true | undefined> | undefined>
  /** A comment box is open: the pane stays. */
  commenting: Record<string, boolean | undefined>
}

export const useFollow = scopedStore<Follow>(() => ({ target: {}, missed: {}, dots: {}, commenting: {} }))
/** By session: true once the person took over. Kept on this device. */
const useManual = kept<true>('manual', { session: bySession })
export const isManual = (session: string) => !!useManual.getState()[session]
export const useIsManual = (session: string) => useManual((all) => !!all[session])

export const setCommenting = (session: string, open: boolean) =>
  !!useFollow.getState().commenting[session] !== open && useFollow.setState((s) => ({ commenting: { ...s.commenting, [session]: open } }))

export function pauseFollowing(session: string) {
  if (!isManual(session)) useManual.put(session, true)
}

/** The words of the way back: the tooltip and the name of the pane's icon, and the pill in the IDE. */
export const resumeLabel = (missed: number) => `Resume following${missed > 0 ? ` · ${missed} new` : ''}`

export function resumeFollowing(session: string) {
  const target = useFollow.getState().target[session]
  if (isManual(session)) useManual.put(session, undefined)
  useFollow.setState((s) => ({ missed: { ...s.missed, [session]: 0 }, target: { ...s.target, [session]: target && { ...target } } }))
  if (target) show(session, target)
}

export function seen(session: string, tool: string) {
  if (useFollow.getState().dots[session]?.[tool]) useFollow.setState((s) => ({ dots: { ...s.dots, [session]: { ...s.dots[session], [tool]: undefined } } }))
}

function dot(session: string, tool: string) {
  // A dot leads somewhere: a tool that is no tab until it is opened gets its tab.
  addTab(session, tool)
  useFollow.setState((s) => ({ dots: { ...s.dots, [session]: { ...s.dots[session], [tool]: true } } }))
}

/** The pane's button. With news in a tab that comes and goes, such as the agent's page in the Browser, it opens there. */
export function togglePaneToNews(session: string, usual: string) {
  const { dots, target } = useFollow.getState()
  const news = toolShown(session) ? undefined : [...CLOSABLE].find((tool) => dots[session]?.[tool])
  togglePane(session, usual, news)
  // The newest thing is on screen now, so it is not one that the person missed.
  if (news && target[session]?.tool === news) useFollow.setState((s) => ({ missed: { ...s.missed, [session]: 0 } }))
}

function show(session: string, { tool, path, line, page }: Target) {
  if (page) showArtifact(session, pageKey(page))
  openTool(session, tool)
  seen(session, tool)
  if (tool !== 'files' || !path) return
  // The person's unsaved work stays on the screen.
  const view = filesView(session)
  if (!view.path || !view.drafts[view.path]) openFile(session, path, { line })
}

/** The agent touched `target`. `automatic` false: the person turned following off for this kind. */
export function touched(session: string, target: Target, automatic = true) {
  const { commenting, missed } = useFollow.getState()
  // In the IDE the editor is Files, and a tool that is not open there stays closed.
  const open = toolShown(session) ?? (target.tool === 'files' && isIde(session) ? 'files' : undefined)
  const follows = automatic && !isManual(session) && !commenting[session]
  // The page that is open at its newest version shows the next one by itself: nothing is missed.
  const shown = artifactOf(session)
  const sees = !!target.page && open === 'artifacts' && shown.open === pageKey(target.page) && shown.version === undefined
  useFollow.setState((s) => ({ target: { ...s.target, [session]: target }, missed: { ...s.missed, [session]: follows ? 0 : (missed[session] ?? 0) + (sees ? 0 : 1) } }))
  // A closed pane stays closed.
  if (open && follows && document.hasFocus()) show(session, target)
  else if (open !== target.tool) dot(session, target.tool)
}
