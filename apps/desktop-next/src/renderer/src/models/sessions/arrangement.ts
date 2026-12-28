import { type Arrangement, DEFAULT_SECTION, DEFAULT_SECTION_NAME, emptyArrangement, follow, keepMissing, movedAt, moves } from '@shared/view-models'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { bySession, kept } from '../kept'
import { scopedStore } from '../scope'
import { takeRow, useLists } from './lists'
import { ask } from '../change'

// What the person chose about their sidebar, kept on this device (../kept.ts): each field is an entry, and so is each
// session they saw. Change it only by `arrangeBy` and `see`.

type Fields = Omit<Arrangement, 'seen'>
const fields = kept<Fields[keyof Fields]>('arrangement')
const seen = kept<number>('seen', { session: bySession })

const whole = () => ({ ...emptyArrangement(), ...fields.getState(), seen: seen.getState() }) as Arrangement
export const useArrangement = scopedStore<Arrangement>(whole)

/** What the group of the sessions in no project is called, as in New session. The person can name it otherwise. */
const NO_PROJECT = 'No project'
/** The sections by the names this app shows. The shared rules, made for another app, call the first one "General". */
export const namedSections = (sections: Arrangement['sections']): Arrangement['sections'] =>
  sections.some(({ id }) => id === DEFAULT_SECTION)
    ? sections.map((one) => (one.id === DEFAULT_SECTION && one.name === DEFAULT_SECTION_NAME ? { ...one, name: NO_PROJECT } : one))
    : [...sections, { id: DEFAULT_SECTION, name: NO_PROJECT }]
fields.subscribe(() => useArrangement.setState(whole(), true))
seen.subscribe(() => useArrangement.setState({ seen: seen.getState() as Arrangement['seen'] }))

export function startArrangement() {
  useLists.subscribe(({ sessions }, was) => {
    if (sessions !== was.sessions) takeRows([...sessions.values()].map(({ row }) => row))
  })
}

export const arrangeBy = (change: (now: Arrangement) => Partial<Fields>) => fields.putAll(change(useArrangement.getState()))

const without = (list: readonly string[], one: string) => list.filter((other) => other !== one)
const toggled = (list: readonly string[], one: string) => (list.includes(one) ? without(list, one) : [...list, one])

export const toggleGroup = (group: string) => arrangeBy(({ folded }) => ({ folded: toggled(folded, group) }))
export const toggleShowAll = (group: string) => arrangeBy(({ showAll }) => ({ showAll: toggled(showAll, group) }))
export const toggleFamily = (session: string) => arrangeBy(({ foldedSessions }) => ({ foldedSessions: toggled(foldedSessions, session) }))
const belongs = (project: string, id: string) => (useLists.getState().joined.aliases.get(id) ?? id) === project
export const pinnedProject = (project: string) => useArrangement.getState().pinnedProjects.some((id) => belongs(project, id))
export const togglePinnedProject = (project: string) => arrangeBy(({ pinnedProjects }) => ({
  pinnedProjects: pinnedProject(project) ? pinnedProjects.filter((id) => !belongs(project, id)) : [...pinnedProjects, project],
}))
export const orderGroups = (order: string[]) => arrangeBy(({ groupOrder }) => ({ groupOrder: keepMissing(groupOrder, order) }))

/** A new section at the end of the list. Answers its id. */
export function addSection(name: string): string {
  const id = crypto.randomUUID()
  arrangeBy(({ sections }) => ({ sections: [...sections, { id, name }] }))
  return id
}
export const renameSection = (section: string, name: string) => arrangeBy(({ sections }) => ({ sections: sections.map((one) => (one.id === section ? { ...one, name } : one)) }))

/** Its sessions go back to their projects. Answers how to undo it. */
export function removeSection(section: string): () => void {
  const { sections, inSection, groupOrder } = useArrangement.getState()
  arrangeBy(() => ({
    sections: sections.filter(({ id }) => id !== section),
    inSection: Object.fromEntries(Object.entries(inSection).filter(([, to]) => to !== section)),
  }))
  return () => arrangeBy(() => ({ sections, inSection, groupOrder }))
}

export const sectionOf = (session: string): string | undefined => useArrangement.getState().inSection[session]

/** Files sessions in a section, or in none. */
export const fileSessions = (sessions: readonly string[], section: string | undefined) =>
  arrangeBy(({ inSection }) => {
    const next = Object.fromEntries(Object.entries(inSection).filter(([id]) => !sessions.includes(id)))
    if (section !== undefined) for (const id of sessions) next[id] = section
    return { inSection: next }
  })

/** The person's order inside one group. */
export const orderSessions = (group: string, order: string[]) => arrangeBy(({ sessionOrder }) => ({ sessionOrder: { ...sessionOrder, [group]: keepMissing(sessionOrder[group] ?? [], order) } }))

/** The person looks at the session now. */
export function markSeen(row: SessionRow) {
  const at = movedAt(row)
  if (seen.getState()[row.id] !== at) seen.put(row.id, at)
}

const moving = new Set<string>()

function takeRows(rows: readonly SessionRow[]) {
  const now = useArrangement.getState()
  const next = follow(now, rows)
  if (next !== now) arrangeBy(() => ({ pinnedSessions: next.pinnedSessions, aside: next.aside }))
  // A session this device meets for the first time counts as seen: only what happens next is news.
  const met = rows.filter((row) => now.seen[row.id] === undefined)
  if (met.length > 0) seen.putAll(Object.fromEntries(met.map((row) => [row.id, movedAt(row)])))

  // What this device kept for a session whose server keeps it now goes there, once.
  for (const { session, ...change } of moves(next, rows, Date.now())) {
    const server = useLists.getState().sessions.get(session)?.server
    if (!server || moving.has(session)) continue
    moving.add(session)
    void ask(server, 'updateSession', { session, ...change })
      .then(({ row }) => takeRow(server, row))
      // Refused: this device keeps it until the next start.
      .catch(() => {})
  }
}
