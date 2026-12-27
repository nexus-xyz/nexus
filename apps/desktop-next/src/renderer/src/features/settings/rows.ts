import { AudioLines, Bell, Blocks, BookMarked, Bot, Building2, CalendarClock, ChartColumn, CircleUser, Cloud, Hexagon, Keyboard, Laptop, LayoutDashboard, Lock, type LucideIcon, NotebookPen, Palette, Plug, ScrollText, ShieldCheck, Sparkles, SquareStack, SwatchBook, Users, Wrench } from 'lucide-react'
import { ProjectIcon } from '@/ui/ProjectIcon'
import type { Access } from '@/models/access'

// The list of the settings, by what a person wants to do. Each row opens a page, and none unfolds. A section says which
// row it is in (`row`): more than one there are tabs of the page, and one with `under` opens from a row on it.

/** `you`: this person, here or in their account. `org`: for everybody in the organization. */
export type Scope = 'you' | 'org'

export interface NavRow {
  id: string
  label: string
  /** Its name with a personal account, where both lists are one and two rows would be called the same. */
  alone?: string
  icon: LucideIcon
  scope: Scope
  /** The heading it stands under. Without one: with the rows around it. */
  group?: string
  /** The pages of it that the website has and the app does not, below the person's organization. */
  web?: readonly WebPage[]
}
export interface WebPage {
  id: string
  label: string
  path: string
  /** What it is for, on its row. */
  hint?: string
  words?: string
  /** False: only the search finds it. */
  listed?: boolean
  visible?(access: Access): boolean
}

const AGENTS = 'Agents'
const USE = 'Tools'
const WORK = 'Environments'
const RULES = 'Policies'
const SHARED = 'Resources'

export const ROWS: readonly NavRow[] = [
  { id: 'account', label: 'Account', icon: CircleUser, scope: 'you' },
  { id: 'appearance', label: 'Appearance', icon: Palette, scope: 'you' },
  { id: 'notifications', label: 'Notifications', icon: Bell, scope: 'you' },
  { id: 'voice', label: 'Voice', icon: AudioLines, scope: 'you' },
  { id: 'shortcuts', label: 'Shortcuts', icon: Keyboard, scope: 'you' },

  { id: 'agents', label: 'Agents and plans', icon: Bot, scope: 'you', group: AGENTS },
  { id: 'instructions', label: 'Instructions', icon: NotebookPen, scope: 'you', group: AGENTS },
  { id: 'approvals', label: 'Approvals and memory', icon: ShieldCheck, scope: 'you', group: AGENTS },

  { id: 'connectors', label: 'Connectors', icon: Plug, scope: 'you', group: USE },
  { id: 'mcp', label: 'MCP servers', icon: Blocks, scope: 'you', group: USE },
  { id: 'skills', label: 'Skills', icon: Sparkles, scope: 'you', group: USE, web: [{ id: 'installed', label: 'Installed', path: '/settings/installed', hint: 'What you added from the catalog', words: 'setups plugins themes added catalog' }] },

  { id: 'projects', label: 'Projects', icon: ProjectIcon, scope: 'you', group: WORK },
  { id: 'schedules', label: 'Schedules', icon: CalendarClock, scope: 'you', group: WORK },
  { id: 'computer', label: 'This computer', icon: Laptop, scope: 'you', group: WORK },
  { id: 'cloud', label: 'Cloud machines', icon: Cloud, scope: 'you', group: WORK },

  { id: 'privacy', label: 'Privacy', icon: Lock, scope: 'you', group: '', web: [{ id: 'devices', label: 'Trusted devices', path: '/settings/devices', words: 'devices computers phones sync approve reset', listed: false }] },
  { id: 'advanced', label: 'Advanced', icon: Wrench, scope: 'you', group: '', web: [{ id: 'developer', label: 'Developer apps', path: '/settings/developer', words: 'developer client id fork oauth', listed: false }] },

  { id: 'overview', label: 'Overview', icon: LayoutDashboard, scope: 'org' },
  { id: 'general', label: 'General', icon: Building2, scope: 'org' },
  { id: 'people', label: 'People', icon: Users, scope: 'org' },
  { id: 'usage', label: 'Usage and billing', icon: ChartColumn, scope: 'org' },

  { id: 'models', label: 'Models', icon: SquareStack, scope: 'org', group: RULES },
  {
    id: 'connector-rules',
    label: 'Connectors',
    icon: Plug,
    scope: 'org',
    group: RULES,
    web: [{ id: 'slack', label: 'Slack', path: '/settings/connectors/slack', words: 'chat app workspace channel', listed: false, visible: (a) => !a.personal && a.can('chat_apps.manage') }],
  },
  { id: 'cloud-rules', label: 'Cloud machines', alone: 'Cloud machine policy', icon: Cloud, scope: 'org', group: RULES },

  { id: 'skill-library', label: 'Skills', alone: 'Skill library', icon: Sparkles, scope: 'org', group: SHARED },
  { id: 'bots', label: 'Bots', icon: Hexagon, scope: 'org', group: SHARED },
  { id: 'repositories', label: 'Repositories', icon: BookMarked, scope: 'org', group: SHARED },
  { id: 'design', label: 'Design systems', icon: SwatchBook, scope: 'org', group: SHARED },

  { id: 'audit', label: 'Audit log', icon: ScrollText, scope: 'org', group: '' },
]
