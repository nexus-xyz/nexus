// What the sidebar's rail shows: the Work list, the sessions that wait on the person, and the letter that stands for a
// project. A port of crates/nexus-desktop-sidebar/src/rail.rs and of sidebar_rail_work.rs.
import { ATTENTION_LABEL, attentionOf, markOf } from './attention'
import { arrange, movedAll, projectKey } from './lists'
import { type Sidebar, type SidebarGroup, type SidebarInput, type SidebarRow, sidebarOf } from './sidebar'

export interface RailModel {
  /** Sections and projects in one list, and the sessions put aside. */
  work: Sidebar
  /** The sessions that wait on the person, newest first. */
  waiting: SidebarRow[]
  /** By session id: the letter of its project, for a session shown in a section. */
  letters: Record<string, string>
}

export function railOf(input: SidebarInput): RailModel {
  const work = sidebarOf(input)
  return { work, waiting: waitingOf(input, input.sessions), letters: lettersOf(work.groups, input) }
}

/**
 * A request, a question, a plan, a limit or a failed turn waits for the person. A reply they have not read does not,
 * though its row has the same mark.
 */
const waitsForPerson = ({ mark, state }: SidebarRow) => mark === 'failed' || (mark === 'you' && state !== ATTENTION_LABEL.unread)

/** Every session that waits, wherever it is filed and however far its group is folded. */
function waitingOf(input: SidebarInput, sessions: SidebarInput['sessions']): SidebarRow[] {
  const arrangement = { ...input.arrangement, sections: [], inSection: {}, groupOrder: [], sessionOrder: {}, folded: [], showAll: ['section:default'], foldedSessions: [] }
  // Nearly all rest, and this runs at each change of any session.
  const may = sessions.filter((row) => ['you', 'failed'].includes(markOf(row, attentionOf(row, input.arrangement.seen[row.id]))))
  const alone = may.map((row) => ({ ...row, parent: null, project: null }))
  return sidebarOf({ ...input, sessions: alone, projects: [], arrangement, query: '', apart: undefined })
    .groups.flatMap((group) => group.rows)
    .filter(waitsForPerson)
}

function lettersOf(groups: readonly SidebarGroup[], { sessions, projects }: SidebarInput): Record<string, string> {
  const project = new Map(sessions.map((row) => [row.id, row.project]))
  const names = new Map(projects.map((one) => [one.id, one.name]))
  const letters: Record<string, string> = {}
  for (const group of groups) {
    if (group.kind !== 'section') continue
    for (const row of group.rows) {
      const letter = row.depth === 0 ? projectLetter(names.get(project.get(row.id) ?? '') ?? '') : undefined
      if (letter) letters[row.id] = letter
    }
  }
  return letters
}

/** The first letter or digit of a project's name, upper case. */
export function projectLetter(name: string): string | undefined {
  return /[\p{L}\p{N}]/u.exec(name)?.[0].toUpperCase()
}

export const groupKey = (group: Pick<SidebarGroup, 'kind' | 'id'>) => (group.kind === 'project' ? projectKey(group.id) : `section:${group.id}`)

/** The order of the sections and projects after one moves a step. Undefined: it is at that end already. */
export function steppedGroup(listed: readonly string[], key: string, step: -1 | 1): string[] | undefined {
  const target = listed[listed.indexOf(key) + step]
  return listed.includes(key) && target !== undefined ? movedAll(listed, [key], target, step > 0) : undefined
}

/** The ids of a group's sessions after `dragged` were dropped beside `target`. Pinned ones stay over the others. */
export function movedInGroup(rows: readonly SidebarRow[], dragged: readonly string[], target: string, after: boolean): string[] | undefined {
  const order = movedAll(rows.map((row) => row.id), dragged, target, after)
  if (!order) return undefined
  const pinned = new Set(rows.filter((row) => row.pinned).map((row) => row.id))
  return arrange(order, order, (id) => pinned.has(id), (id) => id)
}
