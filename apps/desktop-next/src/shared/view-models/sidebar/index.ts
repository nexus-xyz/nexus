// The sidebar: sections and projects with their sessions, then the ones put aside and the archived ones. A view draws
// it as it is. A port of crates/nexus-view-models/src/sidebar: change the rules there first, then here.
import type { HandoffFrom, Project, SessionRow } from '../../nexus-kit/protocol/types'
import { asksOf, ATTENTION_LABEL, type Attention, attentionOf, loudest, type Mark, markOf } from '../attention'
import { drawnFamilies, type Family, NO_FAMILY, sessionTree } from '../families'
import { matches } from '../find'
import { arrange, limited, mixed, projectKey, sectionKey, sortedBy } from '../lists'
import { sectionOf } from '../sections'
import { millis, optionalMillis } from '../time'
import { type Arrangement, DEFAULT_SECTION, DEFAULT_SECTION_NAME, isPinned, putAside } from './arrangement'

export * from './arrangement'

export interface SidebarInput {
  /** In any order. */
  sessions: readonly SessionRow[]
  projects: readonly Project[]
  arrangement: Arrangement
  /** The session on screen. */
  open?: string
  /** A search folds nothing, and finds the sessions put aside in their place. */
  query: string
  /** Ms since 1970. */
  now: number
  /** Sessions with a list of their own, outside the groups: those with Nexus, under its row. One the person filed in a
   * section of theirs stays there. */
  apart?(row: SessionRow): boolean
}

/** What the list of the sessions set apart is named by in the person's order and folds. */
export const APART = 'nexus'
/** So many of them show before "Show N more". */
const PER_APART = 3

export interface Sidebar {
  groups: SidebarGroup[]
  /** `SidebarInput.apart`. Undefined: there are none. */
  apart?: SidebarGroup
  snoozed: SidebarRow[]
  settled: SidebarRow[]
  archived: SidebarRow[]
  /** How many sessions wait on the person, for a badge. */
  needsYou: number
}

export interface SidebarGroup {
  key: string
  kind: 'section' | 'project'
  id: string
  name: string
  pinned: boolean
  folded: boolean
  /** While it is folded: the strongest state behind it. */
  mark?: Mark
  /** The rows in sight when the group is open: parents before their subsessions, then the chats. */
  rows: SidebarRow[]
  /** How many wait behind "Show N more". */
  hidden: number
  /** Whether the list is cut when it is not shown whole: "Show less" would hide rows. */
  cut: boolean
}

export interface SidebarRow {
  id: string
  kind: SessionRow['kind']
  title: string
  name?: string
  /** The server keeps a name for it. False: do not offer one. */
  keepsName: boolean
  agent?: string
  depth: number
  mark: Mark
  /** The state in words. Undefined at rest. */
  state?: string
  open: boolean
  pinned: boolean
  /** The server keeps a pin, a snooze and a settle for it. False: do not offer them. */
  keepsListing: boolean
  /** "from a Claude session". */
  from?: string
  folded: boolean
  family: Family
}

/** When the sidebar changes with only the time: the end of the first snooze. */
export function nextWake({ sessions, arrangement, now }: SidebarInput): number | undefined {
  const ends = sessions.map((row) => putAside(arrangement, row).snoozedUntil).filter((until) => until !== undefined && until > now)
  return ends.length === 0 ? undefined : Math.min(...(ends as number[]))
}

export function sidebarOf(input: SidebarInput): Sidebar {
  const { sessions, projects, arrangement, open, query, now } = input
  const searching = query.trim() !== ''
  const projectById = new Map(projects.map((project) => [project.id, project]))
  const isOpen = (row: SessionRow) => row.id === open

  const states = new Map<string, { attention?: Attention; mark: Mark }>()
  const stateOf = (row: SessionRow) => {
    let state = states.get(row.id)
    if (!state) {
      const rests = asksOf(row) === 0 && row.state !== 'failed' && !row.busy && row.state !== 'starting'
      // The person reads the open session as it moves.
      const attention = isOpen(row) && rests ? undefined : attentionOf(row, arrangement.seen[row.id])
      states.set(row.id, (state = { attention, mark: markOf(row, attention) }))
    }
    return state
  }

  /** An open snoozed session stays in its place. A settled one stays settled. */
  const ownAside = (row: SessionRow): 'snoozed' | 'settled' | undefined => {
    const { snoozedUntil, settled } = putAside(arrangement, row)
    if (snoozedUntil !== undefined && snoozedUntil > now) return isOpen(row) ? undefined : 'snoozed'
    return settled ? 'settled' : undefined
  }
  /** Where its top session put aside is, so a parent takes its subsessions along and brings them back, or else its own. */
  const asideOf = (row: SessionRow): 'snoozed' | 'settled' | undefined => {
    const line = [row]
    for (let up = byId.get(parentOf(row) ?? ''); up && !line.includes(up); up = byId.get(parentOf(up) ?? '')) line.push(up)
    return line.reverse().map(ownAside).find((aside) => aside !== undefined)
  }

  const folds = (row: SessionRow) => !searching && arrangement.foldedSessions.includes(row.id)
  const parentOf = (row: SessionRow) => (row.parent && !arrangement.detached.includes(row.id) ? row.parent : undefined)
  const drawRow = (row: SessionRow, depth = 0, family = NO_FAMILY): SidebarRow => {
    const { attention, mark } = stateOf(row)
    return {
      id: row.id,
      kind: row.kind,
      title: row.title.trim() || 'New session',
      name: row.name || undefined,
      keepsName: typeof row.name === 'string',
      agent: row.agent ?? undefined,
      depth,
      mark,
      state: stateWords(row, attention, mark),
      open: isOpen(row),
      pinned: isPinned(arrangement, row),
      keepsListing: !!row.listing,
      from: row.handoffFrom ? handoffLine(row.handoffFrom) : undefined,
      folded: family.children > 0 && folds(row),
      family,
    }
  }

  // What an agent does never moves a row, so its last activity does not count.
  const listed = sortedBy(
    sessions.filter((row) => !row.archived),
    (row) => [!isPinned(arrangement, row), -(millis(row.actedAt ?? row.createdAt)), row.id],
  )
  const byId = new Map(listed.map((row) => [row.id, row]))

  const group = (key: string, kind: SidebarGroup['kind'], id: string, name: string, members: SessionRow[], per?: number): SidebarGroup => {
    const order = searching ? undefined : arrangement.sessionOrder[key]
    let rows = members.filter((row) => row.kind !== 'chat')
    if (order) rows = arrange(rows, order, (row) => isPinned(arrangement, row), (row) => row.id)
    // A question moves a chat, and so does its answer. A new name or model does not.
    const chats = sortedBy(
      members.filter((row) => row.kind === 'chat'),
      (row) => {
        const used = [row.actedAt, row.attentionAt].map(optionalMillis).filter((at) => at !== undefined)
        return [-(used.length > 0 ? Math.max(...used) : millis(row.updatedAt)), row.id]
      },
    )
    const tree = sessionTree(rows, (row) => ({ id: row.id, parent: parentOf(row), project: row.project ?? '' }))
    const folded = !searching && arrangement.folded.includes(key)
    const all = searching || arrangement.showAll.includes(key)

    const stays = (row: SessionRow) => isOpen(row) || isPinned(arrangement, row) || stateOf(row).mark === 'you' || stateOf(row).mark === 'running'
    /** Whether each family must stay in sight, by its top row. */
    const keep: boolean[] = []
    const familyOf = tree.map(({ row, depth }) => {
      if (depth === 0) keep.push(stays(row))
      else keep[keep.length - 1] ||= stays(row)
      return keep.length - 1
    })
    const families = limited(keep, all, per)
    // The chats have five places of their own.
    const chatsShown = limited(chats.map(isOpen), all)
    const drawn = drawnFamilies(tree.map(({ row, depth }) => ({ depth, waits: asksOf(row) > 0, folded: folds(row) })))
    return {
      key,
      kind,
      id,
      name,
      pinned: kind === 'project' && arrangement.pinnedProjects.includes(id),
      folded,
      mark: folded ? loudest([...tree.map(({ row }) => row), ...chats].map((row) => stateOf(row).mark)) : undefined,
      rows: [
        ...tree.flatMap(({ row, depth }, at) => (families.shown[familyOf[at]!] && drawn[at]!.shows ? [drawRow(row, depth, drawn[at]!.family)] : [])),
        ...chats.filter((_, at) => chatsShown.shown[at]).map((row) => drawRow(row)),
      ],
      hidden: families.hidden + chatsShown.hidden,
      // Nothing, when the list fits or all that would go must stay in sight.
      cut: (all ? limited(keep, false, per).hidden + limited(chats.map(isOpen), false).hidden : families.hidden + chatsShown.hidden) > 0,
    }
  }

  const grouped = (): Pick<Sidebar, 'groups' | 'apart'> => {
    const projectOf = (row: SessionRow) => (row.project ? projectById.get(row.project) : undefined)
    const kept = listed.filter((row) => (searching ? matches(query, [row.title, projectOf(row)?.name ?? '', row.details?.worktree?.branch ?? '']) : !asideOf(row)))
    const ids = new Set(kept.map((row) => row.id))
    const links = (rows: readonly SessionRow[]) => rows.flatMap((row) => (parentOf(row) ? [[row.id, parentOf(row)!] as const] : []))
    const known = new Map(links(sessions))
    const parents = new Map(links(kept).filter(([, parent]) => ids.has(parent)))
    const sections = arrangement.sections.map((section) => ({ ...section, rows: [] as SessionRow[] }))
    const filed = (id: string) => sections.find((section) => section.id === arrangement.inSection[id])?.id
    const sectionIds = new Map(kept.map((row) => [row.id, sectionOf(filed, parents, known, row.id)]))
    if (!sections.some(({ id }) => id === DEFAULT_SECTION)) sections.push({ id: DEFAULT_SECTION, name: DEFAULT_SECTION_NAME, rows: [] })

    const inProject = new Map<string, SessionRow[]>()
    const apart: SessionRow[] = []
    for (const row of kept) {
      const section = sectionIds.get(row.id)
      const project = projectOf(row)
      if (input.apart?.(row) && !project && (section ?? DEFAULT_SECTION) === DEFAULT_SECTION) apart.push(row)
      else if (section === undefined && project) {
        const rows = inProject.get(project.id)
        if (rows) rows.push(row)
        else inProject.set(project.id, [row])
      } else sections.find(({ id }) => id === (section ?? DEFAULT_SECTION))?.rows.push(row)
    }

    // An empty section still shows, to file sessions in. The default one has nothing to say while it is empty.
    const shownSections = sections.filter(({ id, rows }) => rows.length > 0 || (!searching && id !== DEFAULT_SECTION))
    const shownProjects = projects.filter(
      ({ id, name }) => !searching || inProject.has(id) || (listed.every((row) => row.project !== id) && matches(query, [name])),
    )
    const ordered = arrange(
      sortedBy(shownProjects, ({ name, id }) => [name, id]),
      arrangement.groupOrder,
      ({ id }) => arrangement.pinnedProjects.includes(id),
      ({ id }) => projectKey(id),
    )
    const byKey = new Map<string, SidebarGroup>()
    for (const { id, name, rows } of shownSections) byKey.set(sectionKey(id), group(sectionKey(id), 'section', id, name, rows))
    for (const { id, name } of ordered) byKey.set(projectKey(id), group(projectKey(id), 'project', id, name, inProject.get(id) ?? []))
    const keys = mixed(
      arrangement.groupOrder,
      shownSections.map(({ id }) => sectionKey(id)),
      ordered.map(({ id }) => projectKey(id)),
    )
    return {
      groups: keys.map((key) => byKey.get(key)!),
      ...(apart.length > 0 && { apart: group(APART, 'section', APART, 'Nexus', apart, PER_APART) }),
    }
  }

  /** Each subsession under its parent. */
  const aside = (kind: 'snoozed' | 'settled') => {
    if (searching) return []
    const tree = sessionTree(
      listed.filter((row) => asideOf(row) === kind),
      (row) => ({ id: row.id, parent: parentOf(row), project: row.project ?? '' }),
    )
    const drawn = drawnFamilies(tree.map(({ row, depth }) => ({ depth, waits: asksOf(row) > 0, folded: folds(row) })))
    return tree.flatMap(({ row, depth }, at) => (drawn[at]!.shows ? [drawRow(row, depth, drawn[at]!.family)] : []))
  }
  const archived = searching ? [] : sortedBy(sessions.filter((row) => row.archived), (row) => [-millis(row.attentionAt ?? row.updatedAt), row.id])
  return {
    ...grouped(),
    snoozed: aside('snoozed'),
    settled: aside('settled'),
    archived: archived.map((row) => drawRow(row)),
    needsYou: listed.filter((row) => stateOf(row).attention === 'needs').length,
  }
}

/** The mark decides, so the words and the mark never disagree. */
export function stateWords(row: SessionRow, attention: Attention | undefined, mark: Mark): string | undefined {
  switch (mark) {
    case 'background':
    case 'backgroundUnread': {
      const waiting = row.background?.waiting ?? 0
      return waiting === 0 ? 'In background' : `Waiting on ${waiting} ${waiting === 1 ? 'task' : 'tasks'}`
    }
    case 'scheduled':
    case 'scheduledUnread':
      return 'Scheduled'
    default:
      return attention && ATTENTION_LABEL[attention]
  }
}

const AGENT_WORDS: Record<string, string> = {
  claude: 'a Claude',
  codex: 'a Codex',
  nexus: 'a Nexus',
  grok: 'a Grok',
  opencode: 'an OpenCode',
  antigravity: 'an Antigravity',
}

const handoffLine = ({ agent }: HandoffFrom) => `from ${AGENT_WORDS[agent] ?? 'another'} session`
