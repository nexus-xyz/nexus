import { botKey } from '@shared/botNews'
import { type Route, useNavigation } from './navigation'
import { kept } from './kept'
import { RAIL, useSidebarOver } from './settings'
import { closePane, openTool, setMaximized, showsElsewhere, toolShown, usePane } from './pane'
import { scopedStore } from './scope'
import { sessionOf } from './sessions/sidebar'
import { isStart } from './sessions/starts'
import { bringBack, isElsewhere, useElsewhere } from './workbench/detach'
import { filesView, setFilesView } from './workbench/files'
import { useWindowWidth } from './workbench/panel'
import { botPlaceOf, isProjectPlace, placeOfProject, useBotPlace, useHomeProject } from './workbench/place'

// The IDE: the files and the editor take the page, with the session beside them. Which places
// have it open, and the widths, stay on this device.

export interface IdeSizes {
  /** The session is beside the editor. */
  session: boolean
  /** Its width. Absent: a share of the window. */
  width?: number
  files: boolean
  filesWidth?: number
}
const USUAL: IdeSizes = { session: true, files: true }

/** Adds what is selected to the message box. */
export const ADD_KEYS = 'Add+L'

const SESSION_MIN = 240
const EDITOR_MIN = 300
export const FILES_MIN = 140
const between = (low: number, value: number, high: number) => Math.min(Math.max(value, low), high)

/** The window's width without the ground at the sides of its card. */
export function useIdeRoom(): number {
  const window = useWindowWidth()
  return useSidebarOver() ? window : window - RAIL - 8
}

/** How wide the session is beside an editor in `room`. The editor and the files keep their least width first. */
export function sessionWidth(room: number, wanted?: number, files = true): number {
  const usual = Math.min(between(280, room * 0.32, 420), room * 0.46)
  const [least, share] = files ? [EDITOR_MIN + FILES_MIN, 0.42] : [EDITOR_MIN, 0.58]
  const most = Math.min(Math.max(room - least, room * share), room * 0.72)
  return Math.round(between(Math.min(SESSION_MIN, room * 0.34), wanted ?? usual, most))
}
/** How wide the files are in the room that the session leaves. */
export function filesWidth(room: number, wanted?: number): number {
  const most = room * 0.4
  return Math.round(wanted === undefined ? Math.min(room * 0.32, 224) : between(Math.min(FILES_MIN, most), wanted, most))
}

const open = kept<true>('ide', { session: (place) => (isProjectPlace(place) ? undefined : place) })
const sizes = kept<IdeSizes>('ide-sizes')
const ALL = 'all'
export const ideSizes = () => sizes.getState()[ALL] ?? USUAL
export const useIdeSizes = () => sizes((all) => all[ALL]) ?? USUAL
export const setIdeSizes = (change: Partial<IdeSizes>) => sizes.put(ALL, { ...ideSizes(), ...change })

export const isIde = (place: string | undefined) => place !== undefined && !!open.getState()[place]
export const useIsIde = (place: string | undefined) => open((all) => place !== undefined && !!all[place])

/** The bot whose page is open. */
export const botOf = (route: Route) => (route.name === 'bot' ? route.params.bot : undefined)
/** The session whose tools stand beside the page: the open session, or the one that the open bot's page looks into. */
export const paneSessionOf = (route: Route) => sessionOf(route) ?? botPlaceOf(botOf(route), useBotPlace.getState())
export const paneSessionNow = () => paneSessionOf(useNavigation.getState().route)
export function usePaneSession(): string | undefined {
  const session = useNavigation((s) => sessionOf(s.route))
  const bot = useNavigation((s) => botOf(s.route))
  const place = useBotPlace((s) => botPlaceOf(bot, s))
  return session ?? place
}
/** The bot whose open page looks into `place`: words for the message go into its box. */
export const botAt = (place: string) => {
  const bot = botOf(useNavigation.getState().route)
  return bot !== undefined && botPlaceOf(bot, useBotPlace.getState()) === place ? bot : undefined
}
export function useBotAt(place: string): string | undefined {
  const bot = useNavigation((s) => botOf(s.route))
  return useBotPlace((s) => (bot !== undefined && botPlaceOf(bot, s) === place ? bot : undefined))
}
/** The message box that words from the tools of `place` go into: the open bot's, New session's, or the session's. */
export const draftOf = (place: string) => {
  const bot = botAt(place)
  return bot !== undefined ? botKey(bot) : isProjectPlace(place) ? 'home' : place
}

/** The place on screen: the open session, the session of the open bot, or the project that New session starts in. */
/** New session, or the page of one that starts there: no session's own folder yet. */
const begins = ({ name, params }: Route) => name === 'home' || name === 'new-schedule' || isStart((params as { session?: string }).session)
export function placeNow(): string | undefined {
  const { route } = useNavigation.getState()
  const project = begins(route) ? useHomeProject.getState().project : undefined
  return paneSessionOf(route) ?? (project && placeOfProject(project.id))
}
export function usePlace(): string | undefined {
  const session = usePaneSession()
  const home = useNavigation((s) => begins(s.route))
  const project = useHomeProject((s) => s.project?.id)
  return session ?? (home && project ? placeOfProject(project) : undefined)
}
/** The place has the IDE on screen: a bot's page never has it, even for a session that has it on its own page. */
export const ideOn = (place: string | undefined) => botOf(useNavigation.getState().route) === undefined && isIde(place)
export function useIdeOn(place: string | undefined): boolean {
  const onBot = useNavigation((s) => botOf(s.route) !== undefined)
  return useIsIde(place) && !onBot
}
/** The IDE is on screen now. */
export const ideShown = () => ideOn(placeNow())

/** The pane as it was when the IDE opened. */
const before = scopedStore<Record<string, { tool: string; max: boolean } | undefined>>(() => ({}))
/** Who wants the cursor once it is drawn. */
export const useIdeFocus = scopedStore<{ asked: number }>(() => ({ asked: -Infinity }))
export const focusEditor = () => useIdeFocus.setState({ asked: performance.now() })
export function focusComposer() {
  if (typeof document === 'undefined') return
  setTimeout(() => document.querySelector<HTMLElement>('[data-view]:not([inert]) textarea[data-composer]')?.focus(), 50)
}

export function enterIde(place: string) {
  if (isIde(place)) return
  const tool = toolShown(place)
  before.setState({ [place]: tool ? { tool, max: !!usePane.getState().max[place] } : undefined })
  if (tool) closePane(place)
  // The editor is Files: one that has a window of its own comes back.
  if (isElsewhere(useElsewhere.getState(), place, 'files')) bringBack(place, 'files')
  open.put(place, true)
  focusEditor()
}
export function leaveIde(place: string) {
  if (!isIde(place)) return
  open.put(place, undefined)
  const was = before.getState()[place]
  before.setState({ [place]: undefined })
  if (was && !toolShown(place)) {
    openTool(place, was.tool)
    if (was.max) setMaximized(place, true)
  }
  focusComposer()
}
export const toggleIde = (place: string) => (isIde(place) ? leaveIde(place) : enterIde(place))

/** A project's IDE goes on in the session that starts there, with the files that were open. */
export function handOver(project: string, session: string) {
  if (!isIde(placeOfProject(project))) return
  const { tabs, path, expanded } = filesView(placeOfProject(project))
  setFilesView(session, () => ({ tabs, path, expanded }))
  open.putAll({ [placeOfProject(project)]: undefined, [session]: true })
}
export const toggleIdeFiles = () => setIdeSizes({ files: !ideSizes().files })
export function toggleIdeSession() {
  const { session } = ideSizes()
  setIdeSizes({ session: !session })
  if (session) focusEditor()
}

// In the IDE the editor is the Files tool, so what opens Files goes to it.
// The cursor stays where it is: following the agent opens files too. Who wants it there asks (`focusFile`).
showsElsewhere('files', isIde)
