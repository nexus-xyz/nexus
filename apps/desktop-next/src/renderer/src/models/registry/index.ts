import type { RouteName } from '@/models/navigation/route'
import type { ComponentType } from 'react'
import type { LucideIcon } from 'lucide-react'
import type { Access } from '../access'
import type { Row } from '../sessions/timeline'
import type { Part } from './part'
import { ahead, whole } from './part'
import { createRegistry } from './registry'

export { ahead, holdParts, idle, loadPart, part, preloadParts, sessionParts, tryAgain, type Part, whole } from './part'
export { type Arrangement, currentArrangement, setArrangement, setThemeArrangement } from './registry'
export { ARRANGEMENT_VERSION, PUBLIC_IDS } from './public'

// A layout may hide and order the entries of commands, tools, menus, slots and the rail by `<registry>:<id>`, such as
// `tool:changes` (docs/ARRANGEMENT.md). `fixed`
// ones it never hides or moves: what a person must always reach, such as Settings, sign-in and cards that ask.

// ---- Commands: the palette, shortcuts, and the app menu --------------------------------------------------------

export interface Command {
  /** `<feature>.<verb>`, such as `session.new`. The app menu sends the same ids. */
  id: string
  label: string
  icon?: LucideIcon
  /** `Mod+Shift+N`. Mod is Cmd on a Mac and Ctrl elsewhere. Two commands with one shortcut fail a test. */
  keys?: string
  /** What the palette calls it now, where the label is only its place in a row. Undefined: another command says the same. */
  now?(): string | undefined
  /** More words that the palette finds it by. */
  words?: string
  /** The heading it goes under in the palette. */
  group?: string
  order?: number
  /** False: it has a shortcut or a menu item, and the palette does not list it. */
  palette?: boolean
  /** False: it does nothing now, and the palette hides it. */
  when?(): boolean
  /** False: this press of its keys is not meant for it. The palette and the app menu do not ask. */
  keyWhen?(event: KeyboardEvent): boolean
  /** A layout never hides or moves it. Hidden or not, its shortcut works and the palette finds it. */
  fixed?: true
  run(): void
}
export const commands = createRegistry<Command>('command')
export const defineCommand = commands.add

// ---- Side pane tools: files, changes, terminal, browser… -------------------------------------------------------

export interface Tool {
  id: string
  label: string
  icon: LucideIcon
  order?: number
  /** False: the pane does not offer it for this session. */
  when?(session: string): boolean
  fixed?: true
  component: Part<{ session: string }>
}
export const tools = createRegistry<Tool>('tool')
let withTools: (session: string) => boolean = () => true
/** Which sessions have side-pane tools at all. A chat has none. */
export const toolsOnlyWhere = (rule: (session: string) => boolean) => void (withTools = rule)
export const defineTool = (tool: Parameters<typeof tools.add>[0]) => tools.add({ ...tool, component: whole(tool.component), when: (session) => withTools(session) && (tool.when?.(session) ?? true) })

// ---- Settings sections -----------------------------------------------------------------------------------------

export interface SettingsRow {
  anchor: string
  /** What a person would call it, also when they do not see the page: "Claude account". */
  label: string
  /** Other words for it, and what someone wants who looks for it. */
  words?: string
  visible?(): boolean
  /** It comes after everything else that fits as well. */
  minor?: boolean
}
export interface SettingsSection {
  id: string
  label: string
  /** Beside it in search. Else the gear. */
  icon?: LucideIcon
  /** The row of the settings' list it is in (features/settings/rows.ts). More than one section there are tabs of its page. */
  row: string
  /** It is no tab: it opens from a row at the foot of that page, with a way back. What it is for, in a line; '' when the name says it. */
  under?: string
  /** A hook: a word beside the row in the list when it matters now, such as "Paused". */
  useSign?(): string | undefined
  /** Its place in the row. */
  order?: number
  /** Words that the settings search also finds it by. */
  words?: string
  /** Tables: the page is as wide as the desktop app makes those. */
  wide?: boolean
  /** False: the person may not see it, so the list leaves it out. */
  visible?(access: Access): boolean
  /** It needs a Nexus account: without one the page says so. */
  account?: boolean
  /** Rows the search finds and a link can open, by their `anchor`. */
  rows?: readonly SettingsRow[]
  /** The same for what only the running app knows: accounts, connectors, projects. Read on each key, so from memory. */
  finds?(): readonly SettingsRow[]
  /** Loads what `finds` reads. Called when the person starts to search. */
  loads?(): Promise<unknown>
  component: Part
}
export const settingsSections = createRegistry<SettingsSection>()
export const defineSettingsSection: typeof settingsSections.add = (section) => settingsSections.add({ ...section, component: whole(section.component) })
let sections: () => Promise<unknown> = () => Promise.resolve()
/** Where the pages come from (main.tsx). They are no part of the first load. */
export const loadSettingsWith = (load: () => Promise<unknown>) => ahead((sections = load))
/** What shows pages or searches them waits for this first. */
export const settingsPages = () => sections()

// ---- Overlays: one is open at a time (models/overlay.ts) -------------------------------------------------------

/**
 * Each overlay merges its props in:
 * `declare module '@/models/registry' { interface Overlays { 'rename-session': { session: string } } }`
 */
// eslint-disable-next-line @typescript-eslint/no-empty-object-type
export interface Overlays {}
export type OverlayProps<Id extends keyof Overlays> = Overlays[Id] & { close(): void }
interface OverlayEntry {
  id: string
  component: Part<never>
}
export const overlays = createRegistry<OverlayEntry>()
export const defineOverlay = <Id extends keyof Overlays>(overlay: { id: Id; component: Part<OverlayProps<Id>> }) => overlays.add(overlay as unknown as OverlayEntry)

// ---- Menus: what a right click or a "…" button offers ----------------------------------------------------------

/** What each menu is about. Merge a new menu in as with `Overlays`. */
export interface Menus {
  session: { session: string }
  project: { project: string }
  person: object
}
export interface MenuEntry<Name extends keyof Menus = keyof Menus> {
  id: string
  menu: Name
  /** The row that holds it, with the others that say the same: `MOVE` or `COPY` of features/menus. */
  under?: { label: string; icon: LucideIcon }
  /** Items of one group stay together, with a line between groups. */
  group?: number
  order?: number
  label: string | ((about: Menus[Name]) => string)
  icon?: LucideIcon
  /** Shown at the end of the item: the same `keys` as its command. */
  keys?: string
  destructive?: boolean
  /** `run` puts the focus somewhere, such as in a field: it runs once the menu is gone. */
  movesFocus?: boolean
  when?(about: Menus[Name]): boolean
  /** In the menu of a session: it changes nothing on the session's server, so one that can only be read has it too. Or
   *  for which of those the server does it. */
  reads?: true | ((about: Menus[Name]) => boolean)
  /** One of several choices: whether it is the one that is on. */
  checked?(about: Menus[Name]): boolean
  /** A layout never hides or moves it. Only a session's menu can lose items: the palette offers those. */
  fixed?: true
  run(about: Menus[Name]): void
}
export const menuEntries = createRegistry<MenuEntry<never>>('menu')
let menuFacts = 0
const menuWatchers = new Set<() => void>()
/** What an item's `when` or `label` reads changed, such as an answer read after the menu opened: an open menu draws
 *  its items again. */
export const menusChanged = () => {
  menuFacts++
  for (const watcher of menuWatchers) watcher()
}
export const watchMenuFacts = (watcher: () => void) => {
  menuWatchers.add(watcher)
  return () => void menuWatchers.delete(watcher)
}
export const menuFactsNow = () => menuFacts
export const defineMenuItem =<Name extends keyof Menus>(entry: MenuEntry<Name>) => menuEntries.add({ ...entry, fixed: entry.menu === 'session' ? entry.fixed : true } as unknown as MenuEntry<never>)

// ---- Slots: places inside another feature's view ---------------------------------------------------------------

/** What each slot tells the parts in it. `<Slot name="session.header" session={id} />` draws them. */
export interface Slots {
  /** The right side of the title bar while a session is open. */
  'session.header': { session: string }
  /** Between the transcript and the composer: cards that need an answer, notices, the queue. */
  'session.tray': { session: string }
  /** The right end of the message box, left of Stop and Send: 28 px buttons, such as the microphone. `session` is absent on the home screen. */
  'composer.tools': { draft: string; session?: string }
  /** Above the side pane's Agents tool. */
  'pane.agents': { session: string }
  /** On New session, for the project on this computer that it starts in: what has to be asked about it first. */
  'home.setup': { project: string; agent: string }
  /** Under the home screen's composer. */
  'home.below': object
  /** On Nexus's page, under its brief and its sessions. */
  'nexus.below': object
  /** The person menu, above the items of features: rows that end with a separator. */
  'person.menu': object
  /** On the person menu's button, its top right corner: a dot that asks for a look. */
  'person.mark': object
  /** Above the sessions in the sidebar's Work list: what is open but not listed, such as an incognito chat. */
  'sidebar.top': object
}
export interface SlotEntry<Name extends keyof Slots = keyof Slots> {
  id: string
  slot: Name
  order?: number
  /** A layout never hides or moves it. Give it to a part that nothing else opens. */
  fixed?: true
  component: ComponentType<Slots[Name]>
}
export const slotEntries = createRegistry<SlotEntry<never>>('slot')
/** What asks the person for an answer, or for trust in a folder, a layout never hides. */
const ASKING: readonly (keyof Slots)[] = ['session.tray', 'home.setup']
export const defineSlot = <Name extends keyof Slots>(entry: SlotEntry<Name>) => slotEntries.add({ ...entry, fixed: ASKING.includes(entry.slot) || entry.fixed } as unknown as SlotEntry<never>)

// ---- The sidebar's rail: its tabs, and the list beside each ----------------------------------------------------

export interface RailTab {
  id: string
  label: string
  icon: LucideIcon
  /** Top to bottom. Work is 10, Channels 20, Inbox 30, Artifacts 40. */
  order?: number
  /** It needs a Nexus account: without one, the rail leaves it out. With `needs` on its page it stays, and the page says so. */
  account?: boolean
  /** A hook: false while the tab has nothing to be there for. */
  useShown?(): boolean
  /** A hook: true while something in the tab is unread. */
  useDot?(): boolean
  /** The list beside the rail while the tab is picked. Draw it in `RailList` of the sidebar feature. */
  list: Part
  /** The pages that belong to it: with one of them open, the tab is marked and its list shows. */
  routes: readonly RouteName[]
  /** What a click does: opens one of those pages. */
  open(): void
  fixed?: true
}
export const railTabs = createRegistry<RailTab>('rail')
export const defineRailTab = railTabs.add

// ---- Tool calls in the transcript ------------------------------------------------------------------------------

export type ToolRow = Extract<Row, { kind: 'tool' }>
/** How an opened tool call shows, for the tools it names. Without one, it shows its input and output as text. */
export interface ToolBody {
  id: string
  /** The agent's names for the tool, such as `Edit`. */
  tools: readonly string[]
  component: ComponentType<{ row: ToolRow }>
}
export const toolBodies = createRegistry<ToolBody>()
export const defineToolBody = toolBodies.add

