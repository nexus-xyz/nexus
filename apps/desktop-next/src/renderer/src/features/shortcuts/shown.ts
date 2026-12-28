import type { Command } from '@/models/registry'
import { platform } from '@/services/platform'

/** Whether a command has its own line where shortcuts are listed. Second keys and the other eight jumps do not. */
export const listedShortcut = (command: Command) => possible(command) && !command.id.endsWith('.alias') && !/^session\.jump[2-9]$/.test(command.id)

/** What only the installed app can do has no line in a browser. */
const POWERS: Record<string, 'folderPicker' | 'desktop' | 'newWindow'> = { 'project.open': 'folderPicker', 'browser.toggle': 'desktop', 'window.new': 'newWindow' }
const possible = ({ id }: Command) => !POWERS[id] || platform().has[POWERS[id]]

/** The parts of the app that keys belong to, in the order they are listed: those of today's app (GPUI's shortcuts_page.rs). */
export const AREAS = ['App', 'Session list', 'In a session', 'Message box', 'Workbench', 'Navigation'] as const
export type Area = (typeof AREAS)[number]

const OF_GROUP: Record<string, Area> = { Sessions: 'Session list', Projects: 'Session list', Session: 'In a session', 'Go to': 'Navigation' }
const OF_ID: [RegExp, Area][] = [
  [/^(pane|terminal|files|changes|browser|tool)\./, 'Workbench'],
  [/^(composer|model)\./, 'Message box'],
  [/^session\.new$/, 'Session list'],
  [/^nav\./, 'Navigation'],
]
/** Groups of the search box say what a command is about. A list of keys says where one works. */
export const areaOf = ({ id, group = '' }: Pick<Command, 'id' | 'group'>): Area => OF_ID.find(([ids]) => ids.test(id))?.[1] ?? OF_GROUP[group] ?? 'App'
