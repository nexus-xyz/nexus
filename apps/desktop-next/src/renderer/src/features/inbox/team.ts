import { useQueries, useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import type { Connector, ConnectorRequest } from '@shared/rest/connections'
import type { Notification } from '@shared/rest/inbox'
import type { Reader } from '@shared/rest/share'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { countedTitle, needsPerson, type Target, targetOf } from './items'

// What people and services wait for, from the notifications that say so. The person answers on the card where this app
// can send the answer, and the card leads to the right place for the rest.

export type TeamAsk = { key: string; notes: readonly string[] } & (
  | { kind: 'access'; artifact: string; reader: Reader }
  | { kind: 'connector'; request: ConnectorRequest }
  | { kind: 'notice'; what: string; title: string; button: string; target?: Target; approval?: string }
)

/** What the button of a notice leads to. */
const BUTTONS: Record<string, string> = { 'usage.hard_stop_reached': 'See spending', 'billing.payment_failed': 'Update payment', 'integrations.provider_key_rejected': 'Replace the key' }
const ACCESS = 'requests.artifact_access_requested'
const CONNECTOR = 'requests.connector_requested'
/** The notifications about one of these are one card: ten calls that a limit stopped are one thing to do. */
const ONCE = new Set(['usage.hard_stop_reached', 'billing.payment_failed', 'integrations.provider_key_rejected'])

export const noticesOf = (items: readonly Notification[]): TeamAsk[] => {
  const groups = new Map<string, Notification[]>()
  for (const item of items) {
    if (item.kind === ACCESS || item.kind === CONNECTOR) continue
    const key = ONCE.has(item.kind) ? item.kind : item.id
    const group = groups.get(key)
    if (group) group.push(item)
    else groups.set(key, [item])
  }
  return [...groups].map(([key, group]) => {
    const item = group[0]!
    const approval = item.sources.find(({ type }) => type === 'approval')?.approvalId
    const title = item.kind === 'usage.hard_stop_reached' ? countedTitle(item.text, group) : item.text
    return { kind: 'notice', key, notes: group.map(({ id }) => id), what: item.kind, title, button: BUTTONS[item.kind] ?? 'Review', target: targetOf(item), ...(approval && { approval }) }
  })
}

const artifactOf = (item: Notification) => item.sources.find(({ artifactId }) => artifactId)?.artifactId ?? (item.subject.type === 'artifact' ? item.subject.id : '')

/** What waits, and the notifications (`over`) of what somebody answered in another place. */
export function useWaiting(items: readonly Notification[]): { asks: TeamAsk[]; over: string[] } {
  const mine = items.filter((item) => needsPerson(item, now()))
  const byArtifact = new Map<string, string[]>()
  for (const item of mine) if (item.kind === ACCESS && artifactOf(item)) byArtifact.set(artifactOf(item), [...(byArtifact.get(artifactOf(item)) ?? []), item.id])
  const shares = [...byArtifact]
  const wanted = mine.filter(({ kind }) => kind === CONNECTOR).map(({ id }) => id)
  const readers = useQueries({ queries: shares.map(([id]) => ({ queryKey: ['share-readers', id], queryFn: () => call('share.readers', { id }), retry: false })) })
  const requests = useQuery({ queryKey: ['connections', 'requests'], queryFn: () => call('connections.requests'), enabled: wanted.length > 0, retry: false })

  const asks: TeamAsk[] = []
  const over: string[] = []
  shares.forEach(([artifact, notes], at) => {
    const { data, isError } = readers[at]!
    // Who may not read the list any more still hears of the request.
    if (isError) asks.push({ kind: 'notice', key: `access ${artifact}`, notes, what: ACCESS, title: mine.find(({ id }) => id === notes[0])!.text, button: 'Review', target: { artifact } })
    if (!data) return
    const waiting = data.people.filter(({ status }) => status === 'requested')
    if (waiting.length === 0) over.push(...notes)
    for (const reader of waiting) asks.push({ kind: 'access', key: `access ${artifact} ${reader.email}`, notes: waiting.length === 1 ? notes : [], artifact, reader })
  })
  if (wanted.length > 0) {
    const waiting = requests.data?.filter(({ state }) => state === 'held') ?? []
    if (requests.data && waiting.length === 0) over.push(...wanted)
    if (requests.isError) asks.push({ kind: 'notice', key: CONNECTOR, notes: wanted, what: CONNECTOR, title: 'Someone asked to use a connector', button: 'Review', target: { settings: 'connector-rules', row: 'requests' } })
    for (const request of waiting) asks.push({ kind: 'connector', key: `connector ${request.id}`, notes: waiting.length === 1 ? wanted : [], request })
  }
  asks.push(...noticesOf(mine))
  return { asks, over }
}

export function useTeamAsks(items: readonly Notification[]) {
  const client = useQueryClient()
  const { asks, over } = useWaiting(items)

  const put = async (notes: readonly string[]) => {
    try {
      for (const id of notes) await call('inbox.mark', { id, mark: 'done' })
    } finally {
      await client.invalidateQueries({ queryKey: ['inbox'] })
    }
  }
  const gone = over.join(' ')
  useEffect(() => {
    if (gone) void put(gone.split(' ')).catch(() => {})
    // Once for the same ones.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gone])
  return { asks, put }
}
export type PutNotes = ReturnType<typeof useTeamAsks>['put']

/** The names behind the ids of a request. */
export function useNames(on: boolean) {
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false, enabled: on }).data
  const catalog = useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog'), retry: false, enabled: on }).data
  return {
    person: (id: string) => members?.find((one) => one.userId === id || one.email === id)?.name,
    connector: (id: string): Connector | undefined => catalog?.find((one) => one.id === id),
  }
}
