import { openTool } from '@/models/pane'
import { type Command, commands, menuEntries, type MenuEntry, type RailTab, railTabs, type Tool, tools } from '@/models/registry'
import type { Group, Item } from './rows'

/** What the layout shows: `all()` or `use()` of each registry. */
export interface Shown {
  commands: readonly Command[]
  menus: readonly MenuEntry<never>[]
  tools: readonly Tool[]
  rail: readonly RailTab[]
}

const missing = <T>(every: readonly T[], shown: readonly T[]) => every.filter((one) => !shown.includes(one))

/** What the layout hides and the palette still opens: its commands, the session's menu items, side-pane tools and rail tabs. */
export function hiddenGroup(session: string | undefined, signedIn: boolean, shown: Shown): Group {
  const items: Item[] = []
  for (const command of missing(commands.every(), shown.commands)) {
    if (command.palette === false || command.when?.() === false) continue
    const label = command.now ? command.now() : command.label
    if (label) items.push({ id: command.id, label, words: command.words, icon: command.icon, keys: command.keys, run: command.run })
  }
  if (session) {
    const about = { session }
    for (const entry of missing(menuEntries.every(), shown.menus) as unknown as MenuEntry<'session'>[]) {
      if (entry.menu !== 'session' || entry.when?.(about) === false || commands.get(entry.id)) continue
      items.push({ id: entry.id, label: typeof entry.label === 'function' ? entry.label(about) : entry.label, icon: entry.icon, keys: entry.keys, run: () => entry.run(about) })
    }
    for (const tool of missing(tools.every(), shown.tools))
      if (tool.when?.(session) !== false) items.push({ id: `tool.${tool.id}`, label: tool.label, hint: 'Side pane', icon: tool.icon, run: () => openTool(session, tool.id) })
  }
  for (const tab of missing(railTabs.every(), shown.rail))
    if (signedIn || !tab.account) items.push({ id: `rail.${tab.id}`, label: tab.label, hint: 'Sidebar', icon: tab.icon, run: tab.open })
  return { head: 'Hidden by this layout', items }
}
