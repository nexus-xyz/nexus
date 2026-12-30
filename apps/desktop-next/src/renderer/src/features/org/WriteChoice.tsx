import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { call } from '@/services/platform'
import { actionName, useAbilities } from '@/features/connector-actions'
import { Waiting } from '@/features/settings'
import { Button, Checkbox, Chevron, Collapse, Dialog, SearchField } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import type { ChatPolicy, Connector } from '@shared/rest/connections'
import { choose, foundGroups, foundIds, foundWrites, pick, unlisted, writeGroups } from './connectorWrites'

/** From this many actions, a search helps find one. */
const SEARCH_FROM = 13

/**
 * Which of one connector's changes Nexus may make in a session. Chosen, then read back once, then saved as one change.
 * The other connectors' choices go with it as they were. `add` false: it can only be taken away from, for a connector
 * that is off or not offered.
 */
export function WriteChoice({ connector, base: now, add, close }: { connector: Connector; base: ChatPolicy; add: boolean; close(): void }) {
  const client = useQueryClient()
  const abilities = useAbilities(connector.id)
  // As it was when the dialog opened: the save is refused if it changed meanwhile.
  const [base] = useState(now)
  const mine = base.writes.filter((w) => w.connector === connector.id).map((w) => w.operation)
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set(mine))
  const [shut, setShut] = useState<Record<string, boolean>>({})
  const [query, setQuery] = useState('')
  const [reviewing, setReviewing] = useState(false)
  const [busy, setBusy] = useState(false)
  const [refused, setRefused] = useState('')
  const listed = (abilities.data ?? []).filter((a) => a.changes && (add || mine.includes(a.id)))
  const groups = writeGroups(connector.id, listed)
  // Only a list that arrived can tell us an action is gone.
  const gone = abilities.data ? unlisted(connector.id, base.writes, abilities.data) : []
  const nameOf = (id: string) => actionName(connector.id, id, abilities.data?.find((a) => a.id === id)?.title)
  const found = foundWrites(listed, query, nameOf)
  const shownGroups = foundGroups(groups, query, nameOf)
  const shownGone = foundIds(gone, query, nameOf)
  const { added, removed, writes } = choose(connector.id, base.writes, picked, listed)
  const save = async () => {
    setBusy(true)
    setRefused('')
    try {
      await call('connections.setChatWrites', { base, writes })
      close()
    } catch (error) {
      setRefused((error as Error).message)
      setBusy(false)
    } finally {
      await client.invalidateQueries({ queryKey: ['connections', 'rules'] })
    }
  }
  const lines = (title: string, ids: string[]) =>
    ids.length > 0 && (
      <div>
        <p className="font-medium text-foreground">{title}</p>
        {ids.map((id) => (
          <p key={id}>
            {nameOf(id)} <span className="font-hint text-xs text-faint">{id}</span>
          </p>
        ))}
      </div>
    )
  const choice = (id: string, name: string) => (
    <label key={id} className="flex items-start gap-2 py-1">
      <Checkbox className="mt-0.5" label={name} checked={picked.has(id)} onCheckedChange={(on) => setPicked((was) => pick(was, [id], on === true))} />
      <span className="min-w-0">
        <span className="block break-words text-foreground">{name}</span>
        <span className="font-hint text-xs break-all text-faint">{id}</span>
      </span>
    </label>
  )
  const shown = found.map((a) => a.id)
  const searching = !!query.trim()
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={reviewing ? `Save write permissions of ${connector.name}?` : `Write permissions of ${connector.name}`}
      mark={<ServiceGlyph id={connector.id} name={connector.name} drawn={connector.drawn} />}
      description={reviewing ? `For everyone in your organization. ${mine.length} allowed now, ${mine.length + added.length - removed.length} after.` : 'What Nexus can change in sessions. It asks the person before each change.'}
      footer={
        <>
          <Button onClick={() => (reviewing ? setReviewing(false) : close())}>{reviewing ? 'Back' : 'Cancel'}</Button>
          {reviewing ? (
            <Button variant="primary" loading={busy} onClick={() => void save()}>
              Save
            </Button>
          ) : (
            <Button variant="primary" disabled={!added.length && !removed.length} onClick={() => setReviewing(true)}>
              Review
            </Button>
          )}
        </>
      }
    >
      <div className="scroll-y -mx-1 -mb-1 flex max-h-80 flex-col gap-3 p-1 text-sm text-muted-foreground">
        {abilities.isError && !abilities.data && (
          <div role="alert" className="flex items-center gap-3">
            <p className="min-w-0 flex-1 text-destructive">Couldn&apos;t load what it can change.</p>
            <Button size="sm" loading={abilities.isFetching} onClick={() => void abilities.refetch()}>Try again</Button>
          </div>
        )}
        {abilities.isPending && <Waiting what="what it can change" />}
        {reviewing ? (
          <>
            {lines('Allow', added)}
            {lines('Remove', removed)}
          </>
        ) : (
          <>
            {listed.length >= SEARCH_FROM && (
              <SearchField className="shrink-0" aria-label="Search write permissions" placeholder="Search write permissions" value={query} onChange={(e) => setQuery(e.target.value)} />
            )}
            {listed.length > 1 && shown.length > 0 && (
              <div className="flex gap-2">
                <Button size="sm" onClick={() => setPicked((was) => pick(was, shown, true))}>
                  {searching ? 'Select shown' : 'All'}
                </Button>
                <Button size="sm" onClick={() => setPicked((was) => pick(was, shown, false))}>
                  {searching ? 'Clear shown' : 'None'}
                </Button>
              </div>
            )}
            {shownGone.length > 0 && (
              <div>
                <p className="font-medium text-foreground">No longer listed</p>
                <p className="text-xs">{connector.name} doesn&apos;t list {shownGone.length === 1 ? 'this' : 'these'} now, so what {shownGone.length === 1 ? 'it does' : 'they do'} can&apos;t be checked. Once saved without {shownGone.length === 1 ? 'it, it' : 'them, they'} can&apos;t be allowed again.</p>
                {shownGone.map((id) => choice(id, nameOf(id)))}
              </div>
            )}
            {groups.length === 1 && <div>{found.map((a) => choice(a.id, nameOf(a.id)))}</div>}
            {groups.length > 1 &&
              shownGroups.map((group, at) => {
                const ids = group.writes.map((a) => a.id)
                const count = ids.filter((id) => picked.has(id)).length
                const open = searching || !(shut[group.name] ?? at > 0)
                return (
                  <div key={group.name}>
                    <div className="flex items-center gap-2">
                      <Checkbox label={`All ${searching ? 'shown ' : ''}of ${group.name}`} checked={count === ids.length ? true : count ? 'indeterminate' : false} onCheckedChange={(on) => setPicked((was) => pick(was, ids, on === true))} />
                      {searching ? (
                        <span className="flex min-h-7 flex-1 items-center gap-2 font-medium text-foreground">
                          {group.name}
                          <span className="font-normal text-faint tabular-nums">
                            {count} of {ids.length}
                          </span>
                        </span>
                      ) : (
                        <button type="button" aria-expanded={open} className="flex min-h-7 flex-1 items-center gap-2 rounded-sm text-left font-medium text-foreground" onClick={() => setShut({ ...shut, [group.name]: open })}>
                          {group.name}
                          <span className="font-normal text-faint tabular-nums">
                            {count} of {ids.length}
                          </span>
                          <Chevron open={open} className="ml-auto text-faint" />
                        </button>
                      )}
                    </div>
                    <Collapse open={open} className="pl-6">
                      {ids.map((id) => choice(id, nameOf(id)))}
                    </Collapse>
                  </div>
                )
              })}
            {abilities.data && !listed.length && !gone.length && <p>{connector.name} has no actions that make changes.</p>}
            {searching && !shownGroups.length && !shownGone.length && (listed.length > 0 || gone.length > 0) && <p>Nothing found for “{query.trim()}”.</p>}
          </>
        )}
      </div>
      {refused && (
        <p role="alert" className="shrink-0 text-sm break-words text-destructive">
          {refused}
        </p>
      )}
    </Dialog>
  )
}
