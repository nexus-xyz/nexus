import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { useDeferredValue, useEffect, useState } from 'react'
import { call } from '@/services/platform'
import { useIsSideChat, useLists, useLive, useServerOf, useHasMachine, readBack } from '@/models/sessions'
import { foldersOf, type Word } from './words'
import { useSignedIn } from '@/models/account'
import { inSession } from '@/models/change'
import { isOwn, OWN } from './commands'
import { core } from '@/services/core'
import { mentionable, type ProjectFiles } from './projectFiles'
import type { Match } from './sessionMatch'
import type * as SessionMatchModule from './sessionMatch'
import { pathMention } from '@/lib/pathMention'
import type { MentionTone } from '@/ui'

export interface Suggestion {
  id: string
  /** What goes into the text. */
  insert: string
  label: string
  hint?: string
  group: string
  /** An account's service, for its logo. */
  service?: string
  /** A session to name: what its row says besides its title. */
  session?: SessionHint
}

export interface SessionHint {
  tone: MentionTone
  /** The typed words in its title. */
  match?: Match
  project?: string
  /** The title of the session it is a subsession of. */
  under?: string
  where: string
  /** Since it last moved, in a few letters. */
  age: string
}

/** A line above the list: how the skills stand. */
export interface Note {
  text: string
  retry?(): void
}

/** What the person has that a message to Nexus can name. */
const MINE = { connector: 'Accounts', project: 'Projects', person: 'People', note: 'Notes', conversation: 'Sessions with Nexus' }

const NONE: ReturnType<typeof useLists.getState>['sessions'] = new Map()

/** Files found in a project before its session: more than are shown, as a cloud session drops some. */
const PROJECT_MATCHES = 60
const SHOWN = 20

type SessionMatch = Pick<typeof SessionMatchModule, 'sessionSuggestions' | 'watchDirectory'>

/** An engine from before `searchProjectFiles` finds no project's files. */
const findsProjectFiles = () => core('local').hello()?.features?.includes('projectFiles') ?? false

/** What "/" or "@" offers now. `before`: the project of a session that is not there yet. `matcher`: the sessions to
 *  name, once their code is here (it loads with the first "@"). */
export function useSuggestions(word: Word | undefined, session: string | undefined, nexus = false, before?: ProjectFiles, matcher?: SessionMatch): { items: Suggestion[]; loading: boolean; error?: string; note?: Note } {
  const slash = word?.kind === '/'
  const query = useDeferredValue(word?.query.toLowerCase() ?? '')
  const commands = useLive(session ?? '', (s) => s.commands)
  // The agent says them once, which can be long ago.
  const partly = useLive(session ?? '', (s) => s.from > 0 && !s.stuck && s.commands.length === 0)
  useEffect(() => {
    if (slash && session && partly) void readBack(session, (live) => live.commands.length > 0)
  }, [slash, session, partly])
  const server = useServerOf(session ?? '')
  const beside = useIsSideChat(session)
  // A side chat is beside a Code session, and has none of its own.
  const chat = !useHasMachine(session)
  const signedIn = !!useSignedIn()
  // Skills are kept in the account: without one there is nothing to load, and nothing went wrong.
  const skills = useQuery({ queryKey: ['skills'], enabled: slash && !nexus && signedIn, staleTime: 60_000, queryFn: () => call('skills.list') })
  const files = useQuery({
    queryKey: ['mention', session, query],
    enabled: word?.kind === '@' && !!session && !!server && !nexus && !chat,
    staleTime: 5_000,
    // The list keeps what it found while the next letter's search runs: an Enter then picks, and never sends.
    placeholderData: keepPreviousData,
    queryFn: () => inSession(session!, 'searchSessionFiles', { query, by: 'name', limit: SHOWN }),
  })
  const project = session || nexus ? undefined : before?.project
  const repositories = before?.repositories ?? []
  const inProject = useQuery({
    queryKey: ['mention', 'project', project, repositories, query],
    enabled: word?.kind === '@' && !!project && findsProjectFiles(),
    staleTime: 5_000,
    placeholderData: keepPreviousData,
    queryFn: () => core('local').call('searchProjectFiles', { project: project!, query, by: 'name', limit: PROJECT_MATCHES, ...(repositories.length > 0 && { repositories: [...repositories] }) }),
  })
  const own = useQuery({ queryKey: ['nexus', 'context'], enabled: nexus && !!word, staleTime: 60_000, retry: false, queryFn: () => call('nexus.context') })
  // Only while a name is being picked: with every push of the list, the box would draw again.
  const picking = word?.kind === '@' && !nexus
  const sessions = useLists((s) => (picking ? s.sessions : NONE))
  // Sessions on the person's other computers too: read again as the menu opens, and drawn when they come.
  const [, setCame] = useState(0)
  useEffect(() => (picking ? matcher?.watchDirectory(() => setCame((n) => n + 1)) : undefined), [picking, matcher])

  if (!word) return { items: [], loading: false }
  if (nexus && !slash) {
    const { items = [], missing = [] } = own.data ?? {}
    // By the start of any of its words, as names are looked for.
    const has = (text = '') => text.toLowerCase().split(/[\s/._-]+/).some((part) => part.startsWith(query)) || text.toLowerCase().startsWith(query)
    return {
      items: items.filter(({ label, detail }) => has(label) || has(detail)).map(({ kind, id, name, label, detail }) => ({ id: `${kind}:${id}`, insert: `@${name}`, label, hint: detail, group: MINE[kind], ...(kind === 'connector' && { service: id }) })),
      loading: own.isLoading,
      error: own.isError ? own.error.message : undefined,
      note: missing.length ? { text: `Did not load: ${missing.map((kind) => MINE[kind]).join(', ')}`, retry: () => void own.refetch() } : undefined,
    }
  }
  if (slash) {
    const all: Suggestion[] = [
      ...(session ? OWN : [])
        .filter(({ name, main }) => (name === 'compact' && (nexus || !chat)) || (!nexus && name !== 'compact' && (name === 'status' || !chat) && !(main && beside)))
        .map(({ name, hint }) => ({ id: name, insert: `/${name}`, label: `/${name}`, hint, group: 'Commands' })),
      ...commands.filter((name) => !isOwn(name)).map((name) => ({ id: `command:${name}`, insert: `/${name}`, label: `/${name}`, group: session && !nexus ? "The agent's commands" : 'Commands' })),
      ...(nexus ? (own.data?.skills ?? []) : []).map(({ id, hint }) => ({ id: `skill:${id}`, insert: `/${id}`, label: `/${id}`, hint, group: 'Commands' })),
      ...((!nexus && skills.data) || []).map(({ name, description, from }) => ({ id: `skill:${name}`, insert: `/${name}`, label: `/${name}`, hint: description, group: from === 'yours' ? 'Your skills' : from === 'team' ? 'Team skills' : 'Organization skills' })),
    ]
    const note: Note | undefined = nexus ? undefined : skills.isLoading
      ? { text: 'Loading skills…' }
      : skills.isError
        ? { text: `Couldn't load skills: ${skills.error.message}`, retry: () => void skills.refetch() }
        : skills.data?.length === 0 && !query
          ? { text: 'No skills yet. Add them in Settings › Skills.' }
          : undefined
    return { items: all.filter(({ label }) => label.toLowerCase().includes(query)), loading: false, note }
  }
  const paths = project ? mentionable(inProject.data?.matches ?? [], before?.cloud ?? false).slice(0, SHOWN) : (files.data?.matches ?? []).map(({ path }) => path)
  const matches: Suggestion[] = paths.map((path) => ({ id: `file:${path}`, insert: pathMention(path), label: path, group: 'Files' }))
  const found = project ? inProject : files
  const named = matcher?.sessionSuggestions(sessions, query, session) ?? []
  const folders: Suggestion[] = foldersOf(matches.map(({ label }) => label), query).map((path) => ({ id: `folder:${path}`, insert: pathMention(path), label: path, group: 'Folders' }))
  // A project that has no copy here has no files to name. Its sessions can still be named.
  const note = !session && !nexus && before && !before.project ? { text: 'Clone this project to this computer to mention its files.' } : undefined
  return { items: [...named, ...folders, ...matches], loading: found.isLoading, error: found.isError ? "Couldn't load files." : undefined, note }
}
