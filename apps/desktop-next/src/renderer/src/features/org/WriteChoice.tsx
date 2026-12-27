import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { call } from '@/services/platform'
import { actionName, useAbilities } from '@/features/connector-actions'
import { Waiting } from '@/features/settings'
import { Button, Checkbox, Chevron, Collapse, Dialog } from '@/ui'
import type { ChatPolicy, Connector } from '@shared/rest/connections'
import { choose, unlisted, writeGroups } from './connectorWrites'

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
  const [reviewing, setReviewing] = useState(false)
  const [busy, setBusy] = useState(false)
  const [refused, setRefused] = useState('')
  const listed = (abilities.data ?? []).filter((a) => a.changes && (add || mine.includes(a.id)))
  const groups = writeGroups(connector.id, listed)
  // Not said to be gone while the list is on its way.
  const gone = abilities.isPending ? [] : unlisted(connector.id, base.writes, abilities.data ?? [])
  const { added, removed, writes } = choose(connector.id, base.writes, picked, listed)
  const nameOf = (id: string) => actionName(connector.id, id, abilities.data?.find((a) => a.id === id)?.title)
  const pick = (ids: string[], on: boolean) => setPicked((was) => (on ? new Set([...was, ...ids]) : new Set([...was].filter((id) => !ids.includes(id)))))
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
      <Checkbox className="mt-0.5" label={name} checked={picked.has(id)} onCheckedChange={(on) => pick([id], on === true)} />
      <span className="min-w-0">
        <span className="block break-words text-foreground">{name}</span>
        <span className="font-hint text-xs break-all text-faint">{id}</span>
      </span>
    </label>
  )
  const all = listed.map((a) => a.id)
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={reviewing ? `Save write permissions of ${connector.name}?` : `Write permissions of ${connector.name}`}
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
      <div className="scroll-y flex max-h-80 flex-col gap-3 text-sm text-muted-foreground">
        {abilities.isError && <p className="text-destructive">Couldn&apos;t load what it can change: {abilities.error.message}</p>}
        {abilities.isPending && <Waiting what="what it can change" />}
        {reviewing ? (
          <>
            {lines('Allow', added)}
            {lines('Remove', removed)}
          </>
        ) : (
          <>
            {all.length > 1 && (
              <div className="flex gap-2">
                <Button size="sm" onClick={() => pick(all, true)}>
                  All
                </Button>
                <Button size="sm" onClick={() => pick(all, false)}>
                  None
                </Button>
              </div>
            )}
            {gone.length > 0 && (
              <div>
                <p className="font-medium text-foreground">No longer listed</p>
                <p className="text-xs">{connector.name} doesn&apos;t list {gone.length === 1 ? 'this' : 'these'} now, so what {gone.length === 1 ? 'it does' : 'they do'} can&apos;t be checked. Once saved without {gone.length === 1 ? 'it, it' : 'them, they'} can&apos;t be allowed again.</p>
                {gone.map((id) => choice(id, nameOf(id)))}
              </div>
            )}
            {groups.length === 1 && <div>{listed.map((a) => choice(a.id, nameOf(a.id)))}</div>}
            {groups.length > 1 &&
              groups.map((group, at) => {
                const ids = group.writes.map((a) => a.id)
                const count = ids.filter((id) => picked.has(id)).length
                const open = !(shut[group.name] ?? at > 0)
                return (
                  <div key={group.name}>
                    <div className="flex items-center gap-2">
                      <Checkbox label={`All of ${group.name}`} checked={count === ids.length ? true : count ? 'indeterminate' : false} onCheckedChange={(on) => pick(ids, on === true)} />
                      <button type="button" aria-expanded={open} className="flex min-h-7 flex-1 items-center gap-2 rounded-sm text-left font-medium text-foreground" onClick={() => setShut({ ...shut, [group.name]: open })}>
                        {group.name}
                        <span className="font-normal text-faint tabular-nums">
                          {count} of {ids.length}
                        </span>
                        <Chevron open={open} className="ml-auto text-faint" />
                      </button>
                    </div>
                    <Collapse open={open} className="pl-6">
                      {ids.map((id) => choice(id, nameOf(id)))}
                    </Collapse>
                  </div>
                )
              })}
            {abilities.data && !listed.length && !gone.length && <p>{connector.name} has no actions that make changes.</p>}
          </>
        )}
        {refused && (
          <p role="alert" className="text-destructive">
            {refused}
          </p>
        )}
      </div>
    </Dialog>
  )
}
