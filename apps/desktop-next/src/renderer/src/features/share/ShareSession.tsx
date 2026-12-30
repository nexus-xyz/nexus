import { useQuery, useQueryClient } from '@tanstack/react-query'
import { ChevronRight } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { expiries } from '@/features/library'
import { useWeb, Waiting } from '@/features/settings'
import { exactTime } from '@/lib/format'
import { notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { now as clock } from '@/services/core'
import { call } from '@/services/platform'
import { Button, Collapse, Dialog, Icon } from '@/ui'
import type { SessionSharing } from '@shared/rest/share'
import { isOutside, KIND, latestOf, whoOf } from './choice'
import { Form } from './Form'
import { Readers } from './Readers'
import { Sure } from './Sure'

/** What a press does, and what to say when it fails. */
export type Run = (name: string, change: () => Promise<unknown>, failure: string) => Promise<void>

/** Who can open a session of the cloud. Nothing is shared before the person presses Share. */
export function ShareSession({ session, close }: OverlayProps<'share-session'>) {
  const row = useSessionRow(session)
  // Never from the cache: what it shows is what a change starts from.
  const sharing = useQuery({ queryKey: ['share', session], queryFn: () => call('share.read', { session }), gcTime: 0, staleTime: 0 })
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Share session" description={row?.title}>
      {sharing.error ? (
        <div className="flex flex-col items-start gap-3">
          <p role="alert" className="text-sm text-destructive">
            Couldn't check who can open this session. {sharing.error.message}
          </p>
          <Button loading={sharing.isFetching} onClick={() => void sharing.refetch()}>
            Try again
          </Button>
        </div>
      ) : !sharing.data ? (
        <Waiting what="who has access" rows={4} />
      ) : sharing.data.messages === 0 ? (
        <p className="text-sm text-muted-foreground">Nothing to share yet.</p>
      ) : (
        <Sharing session={session} sharing={sharing.data} answers={!!row?.busy} />
      )}
    </Dialog>
  )
}

function Sharing({ session, sharing, answers }: { session: string; sharing: SessionSharing; answers: boolean }) {
  const web = useWeb()
  const client = useQueryClient()
  const { now, versions } = sharing
  /** The press that is on its way. */
  const [busy, setBusy] = useState('')
  const [problem, setProblem] = useState('')
  const [changes, setChanges] = useState(false)
  const [history, setHistory] = useState(false)
  const here = useRef(true)
  useEffect(() => {
    here.current = true
    return () => void (here.current = false)
  }, [])
  // An end that has passed is no choice any more.
  const ends = expiries({ expiry: sharing.expiry, shares: now && !(Date.parse(now.expiresAt) <= clock()) ? [now] : [] })
  const working = versions.filter(({ active }) => active)

  const run: Run = async (name, change, failure) => {
    if (busy) return
    setBusy(name)
    setProblem('')
    try {
      await change()
      setChanges(false)
    } catch (error) {
      const words = `${failure} ${(error as Error).message}`
      if (here.current) setProblem(words)
      else notify(words, { tone: 'error' })
    }
    // What the server has now, also when an answer was lost on its way.
    await client.invalidateQueries({ queryKey: ['share', session] })
    void client.invalidateQueries({ queryKey: ['library'] })
    setBusy('')
  }
  const stop = () => run('stop', () => call('share.stop', { session }), "Couldn't stop sharing.")

  return (
    <div className="flex flex-col gap-4" aria-busy={!!busy}>
      {now && (
        <section aria-label="Shared" className="flex flex-col gap-3">
          <div className="flex flex-col gap-0.5">
            <p className="text-sm font-medium text-foreground">{whoOf(now, sharing)} can open it</p>
            <p className="text-xs text-muted-foreground">
              {[
                `Version ${now.version}`,
                now.audience === 'public' && (now.expiresAt ? `${Date.parse(now.expiresAt) > clock() ? 'Expires' : 'Expired'} ${exactTime(now.expiresAt)}` : 'Never expires'),
                now.allowContinue && 'Readers can continue in a copy',
              ]
                .filter(Boolean)
                .join(' · ')}
            </p>
            {working.length > 1 && <p className="text-xs text-muted-foreground">{working.length - 1 === 1 ? 'An earlier version is shared too.' : `${working.length - 1} earlier versions are shared too.`}</p>}
          </div>
          <div className="flex flex-wrap gap-2">
            <Button variant={changes ? 'secondary' : 'primary'} disabled={!now.link} onClick={() => void navigator.clipboard.writeText(new URL(now.link, web.url('/')).href).then(() => notify('Link copied'), () => setProblem("Couldn't copy the link."))}>
              Copy link
            </Button>
            <Button aria-expanded={changes} disabled={!!busy} onClick={() => setChanges(!changes)}>
              Change access
            </Button>
            <Sure label="Stop sharing" busy={busy === 'stop'} disabled={!!busy} run={stop} />
          </div>
          {!changes && !!sharing.newer && (
            <div className="flex items-center gap-3">
              <p className="min-w-0 flex-1 text-xs text-muted-foreground">{sharing.newer === 1 ? '1 newer message is private.' : `${sharing.newer} newer messages are private.`}</p>
              <Button size="sm" disabled={!!busy || answers} loading={busy === 'latest'} onClick={() => void run('latest', () => call('share.set', { session, ask: latestOf(now, ends[0]!.value) }), "Couldn't share the latest messages.")}>
                Share latest
              </Button>
            </div>
          )}
          {!changes && isOutside(now.audience) && <Readers id={now.id} />}
        </section>
      )}
      {/* A new share starts the form over. While it is open the rest makes room, so that its button is in sight. */}
      {(!now || changes) && <Form key={now?.id ?? ''} session={session} sharing={sharing} ends={ends} busy={busy} answers={answers} run={run} />}
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
      {!(now && changes) && versions.length > 0 && (
        <section className="border-t border-border pt-3">
          <button type="button" aria-expanded={history} className="flex items-center gap-1.5 rounded-sm text-sm text-muted-foreground hover:text-foreground" onClick={() => setHistory(!history)}>
            <Icon icon={ChevronRight} size={14} className={history ? 'rotate-90' : undefined} />
            Versions
          </button>
          <Collapse open={history}>
            <ul className="flex flex-col pt-1">
              {versions.map((one) => (
                <li key={one.id} className="flex min-h-10 items-center gap-3">
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="text-sm text-foreground">
                      Version {one.version} · {KIND[one.audience]}
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {one.active ? 'Shared' : 'Turned off'} {exactTime(one.at)}
                    </span>
                  </span>
                  {one.active && <Sure size="sm" label="Turn off" of={`version ${one.version}`} busy={busy === one.id} disabled={!!busy} run={() => run(one.id, () => call('share.end', { id: one.id }), `Couldn't turn off version ${one.version}.`)} />}
                </li>
              ))}
            </ul>
          </Collapse>
        </section>
      )}
    </div>
  )
}
