import type { Ability, ChatPolicy } from '@shared/rest/connections'
import { brief } from '@/lib/brief'
import { visible } from '@/lib/visible'

// What an agent can do with a connected service, in words for the person who decides about it. A server describes its
// tools for a model. So a list shows a short name, and the server's own text is one press away. None of these words may
// promise less than there is: a kind that is not known counts as a change.

/** `free`: runs without asking. `asks`: only after the person's approval. `off`: never. */
export type Group = 'free' | 'asks' | 'off'
export interface Action {
  key: string
  name: string
  group: Group
  /** The server did not say whether it changes something. */
  unsure: boolean
  /** The server's own words. */
  full: string
  /** Its exact name, if it is known. */
  id?: string
}

// ---- Names

const VERBS = new Set(['add', 'create', 'delete', 'remove', 'update', 'edit', 'export', 'start', 'stop', 'run', 'cancel', 'pause', 'resume'])
/** Verbs that are one wherever they stand in a name. "run" and "list" are also things. */
const ANYWHERE = new Set(['add', 'create', 'delete', 'remove', 'update', 'edit'])
const LAST = new Set([...VERBS, 'list', 'get', 'read', 'search', 'dismiss'])
const SPELLED: Record<string, string> = { api: 'API', ci: 'CI', csv: 'CSV', id: 'ID', oss: 'open source', pdf: 'PDF', pr: 'PR', prs: 'PRs', repo: 'repository', repos: 'repositories', sql: 'SQL', url: 'URL' }
/** What a name in words does not say well, for the services that people connect most. */
const KNOWN: Record<string, Record<string, string>> = {
  github: {
    repo: 'Read a repository',
    files: 'Read files',
    commit: 'Find the newest commit',
    pull: 'Read a pull request',
    pull_diff: "Read a pull request's changes",
    pull_threads: "Read a pull request's comments",
    pull_reviews: "Read a pull request's reviews",
    pulls_open: 'List open pull requests',
    pulls_search: 'Search pull requests',
    my_pulls: 'List your pull requests',
    collaborator_permission: "Check a person's role",
    open_counts: 'Count open pull requests and issues',
    checks: "Read a commit's checks",
    merge_state: 'Check if a pull request can merge',
    workflow_run: 'Read a workflow run',
    code_search: 'Search code',
    issues: 'List issues',
    issue: 'Read an issue',
    pull_review: 'Review a pull request',
    pull_review_dismiss: 'Dismiss a review',
    issue_comment: 'Comment on a pull request',
    reaction: 'React to a comment',
    resolve_thread: 'Resolve a review thread',
    check_run: 'Create or update a check',
    pull_create: 'Create a pull request',
    pull_ready: 'Mark a pull request as ready',
    pull_merge: 'Merge a pull request',
    pull_edit: "Edit a pull request's title and description",
    pull_state: 'Close or reopen a pull request',
    pull_reviewers: "Change a pull request's reviewers",
    pull_labels: "Change a pull request's labels",
    issue_create: 'Create an issue',
  },
  linear: {
    teams: 'List teams',
    users: 'List people',
    issues: 'List issues',
    issue: 'Read an issue',
    issue_create: 'Create an issue',
    comment_create: 'Comment on an issue',
    issue_update_state: "Change an issue's state",
    attachment_create: 'Attach a link to an issue',
    issue_relation_create: 'Link two issues',
    issue_relation_delete: 'Remove a link between issues',
  },
  slack: { channels: 'List channels', messages: 'Read messages' },
}

const words = (text: string) =>
  text
    .replace(/([a-z\d])([A-Z])/g, '$1 $2')
    .split(/[_.\-/:\s]+/)
    .filter(Boolean)
const capital = (text: string) => text.replace(/^./u, (first) => first.toUpperCase())
const plural = (word: string) => (word.endsWith('s') ? word : /[^aeiou]y$/.test(word) ? `${word.slice(0, -1)}ies` : `${word}s`)

/** A name's words, without the connector's own name in front. */
function parts(connector: string, id: string): string[] {
  const own = words(connector)
  const all = words(id)
  return all.length > own.length && own.every((word, at) => all[at] === word) ? all.slice(own.length) : all
}

/** What an operation is about: `file` of `drive_file_create` and of `drive_export_file`. */
export function resourceOf(connector: string, id: string): string {
  const [first, second] = parts(connector, id)
  return (first && second && VERBS.has(first) ? second : first) ?? id
}

/** A short name for a person: the service's own title, a known name, or the tool's name in words. */
export function actionName(connector: string, id: string, title = ''): string {
  if (title.trim()) return visible(title.trim())
  const known = Object.hasOwn(KNOWN, connector) ? KNOWN[connector]! : {}
  if (Object.hasOwn(known, id)) return known[id]!
  const all = parts(connector, id).map((word) => (/^[A-Z][a-z]/.test(word) ? word.toLowerCase() : word))
  if (all.length > 1 && !LAST.has(all[0]!)) {
    const at = LAST.has(all.at(-1)!) ? all.length - 1 : all.findIndex((word) => ANYWHERE.has(word))
    if (at > 0) all.unshift(...all.splice(at, 1))
  }
  if (all[0] === 'list' && all.length > 1) all.push(plural(all.pop()!))
  return visible(capital(all.map((word) => (Object.hasOwn(SPELLED, word) ? SPELLED[word]! : word)).join(' ')) || id)
}

// ---- Texts

/** "Write (needs a write grant): resolve a thread" is what Gateway tells an agent. The group says it to a person. */
const said = (full: string) => full.replace(/^Write \([^)]*\):\s*/, '')
export const briefOf = (full: string) => brief(said(full))
/** A name for an action of which only the description is known: how its first sentence begins. */
const nameOf = (full: string) => {
  const line = briefOf(full).replace(/[.…]$/, '')
  return line.length <= 40 ? line : (/^.{8,}?(?=[,:;] | \()/.exec(line)?.[0] ?? line)
}

// ---- Groups

const groupOf = (connector: string, ability: Ability, chat: ChatPolicy | null): Group => {
  if (ability.kind === 'read') return 'free'
  // What may not run is only what is known to be a change, and is known not to be on the organization's list.
  if (ability.kind === 'unknown' || !chat) return 'asks'
  return chat.enabled && chat.writes.some((one) => one.connector === connector && one.operation === ability.id) ? 'asks' : 'off'
}

/** Everything a connector lists. `chat`: what the organization allows. Null: it could not be read. */
export const actionsOf = (connector: string, abilities: readonly Ability[], chat: ChatPolicy | null): Action[] =>
  abilities.map((one, at) => ({ key: `${at}`, id: one.id, name: actionName(connector, one.id, one.title), group: groupOf(connector, one, chat), unsure: one.kind === 'unknown', full: one.full }))

/**
 * The same of one account, where the agent service has sorted them and sends only their texts. The names come from the
 * connector's own list; a text that is not in it stands for itself.
 */
export function accountActions(account: { connector: string; reads: readonly string[]; writes: readonly string[]; never: readonly string[] }, abilities: readonly Ability[]): Action[] {
  const left = [...abilities]
  const sorted = [...account.reads.map((full) => ['free', full] as const), ...account.writes.map((full) => ['asks', full] as const), ...account.never.map((full) => ['off', full] as const)]
  return sorted.map(([group, full], at) => {
    const found = left.findIndex((one) => one.full.trim() === full.trim())
    const ability = found < 0 ? undefined : left.splice(found, 1)[0]
    const unsure = ability?.kind === 'unknown'
    return { key: `${at}`, name: ability ? actionName(account.connector, ability.id, ability.title) : nameOf(full), group: unsure ? 'asks' : group, unsure, full, ...(ability && { id: ability.id }) }
  })
}

/** What Nexus does with an account by itself, in one line. */
export function accountLine({ reads, writes, never }: { reads: readonly unknown[]; writes: readonly unknown[]; never: readonly unknown[] }): string {
  if (writes.length) return reads.length ? 'Reads on its own. Asks before changes.' : 'Asks before each change.'
  return reads.length ? 'Read only' : never.length ? 'Everything is off' : 'No actions'
}

export const GROUPS: { id: Group; title: string }[] = [
  { id: 'free', title: 'Without asking' },
  { id: 'asks', title: 'Asks first' },
  { id: 'off', title: 'Off' },
]
/** The groups that have something. One that only reads says so, and nothing else. */
export const grouped = (actions: readonly Action[]) => {
  const groups = GROUPS.map((group) => ({ ...group, list: actions.filter((one) => one.group === group.id) })).filter(({ list }) => list.length)
  return groups.length === 1 && groups[0]!.id === 'free' ? [{ ...groups[0]!, title: 'Read only' }] : groups
}
