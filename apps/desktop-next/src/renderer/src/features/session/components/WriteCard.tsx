import { useRef, useState } from 'react'
import { ExternalLink } from 'lucide-react'
import type { Decision } from '@shared/nexus-kit/protocol/types'
import type { Write } from '@shared/nexus-agent/cards'
import { showHidden } from '@shared/links'
import { cn } from '@/lib/cn'
import { connectorName } from '@/lib/names'
import { useTick } from '@/lib/useTick'
import { failed } from '@/models/notices'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { Button, FieldLabel, Input, MenuItem, SplitButton, Textarea } from '@/ui'
import { amountOf, changesOf, expiresIn, fieldsOf, restOf } from '../nexusWrite'
import { Card, type CardProps, useAnswer, useGuard, useWhole, YesKeys } from './Card'
import { ServiceLogo } from './ServiceLogo'

/**
 * Nexus wants to send, book, buy or change something elsewhere. The card says exactly what goes out, and Allow comes
 * once all of it was in view. A write that Nexus always asks for is allowed on its own page in the browser, never here.
 */
export function WriteCard({ session, prompt, more, write }: CardProps & { write: Write }) {
  const { sent, error, answer } = useAnswer(session, prompt.requestId)
  const [editing, setEditing] = useState(false)
  const region = useRef<HTMLDivElement>(null)
  useTick(20_000)
  const whole = useWhole(region, editing ? '' : JSON.stringify(write)) && !editing
  const { element, allowing, aimed } = useGuard({ session, request: prompt.requestId, kind: 'permission', whole: whole && write.mayApprove, allow: () => void answer('allow') })
  const expires = expiresIn(write.expiresAt, now('nexus'))
  const { to, text, amountUsd, why, approveUrl } = write
  const review = () => approveUrl && void call('app.openExternal', { url: approveUrl }).catch(failed("Couldn't open the browser"))
  if (editing) return <Edit element={element} write={write} sent={sent} error={error} more={more} onCancel={() => setEditing(false)} onSave={(message) => void answer('edit' as Decision, { message })} />
  return (
    <Card
      element={element}
      title={showHidden(write.summary || 'Nexus asks for your approval')}
      agent="nexus"
      logo={write.connector && <ServiceLogo connector={write.connector} />}
      place={write.connector ? `With ${appName(write.connector)}` : undefined}
      note={sent ? 'Sending…' : expires}
      error={error}
      more={more}
      footer={
        <>
          <div className={cn('flex flex-wrap empty:hidden', !sent && !expires && 'mr-auto -ml-2.5')}>
            {write.edit.length > 0 && (
              <Button size="sm" variant="ghost" disabled={sent} className="text-muted-foreground" onClick={() => setEditing(true)}>
                Edit
              </Button>
            )}
          </div>
          {write.mayDecline && (
            <Button disabled={sent} onClick={() => void answer('deny')}>
              Decline
            </Button>
          )}
          {!whole && (
            <Button
              onClick={() => {
                region.current?.scrollBy({ top: region.current.clientHeight - 24 })
                region.current?.focus({ preventScroll: true })
              }}
            >
              Show the rest
            </Button>
          )}
          {whole && write.mayApprove && (
            <SplitButton
              variant="primary"
              disabled={sent}
              {...allowing}
              more="More ways to allow"
              menu={
                write.mayAlways && (
                  <MenuItem hint={to.length ? showHidden(to.map(({ name }) => name).join(', ')) : undefined} onSelect={() => aimed() && void answer('allowAlways')}>
                    Allow always
                  </MenuItem>
                )
              }
            >
              Allow
              <YesKeys />
            </SplitButton>
          )}
          {!write.mayApprove && approveUrl && (
            <Button variant="primary" icon={ExternalLink} onClick={review}>
              Review in browser
            </Button>
          )}
        </>
      }
    >
      <div ref={region} data-request tabIndex={0} role="region" aria-label="What Nexus would do" className="scroll-y selectable focus-ring flex min-h-0 flex-col gap-2.5 rounded-sm bg-well px-3 py-2.5 text-sm">
        <dl className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-4 gap-y-1 empty:hidden">
          {to.length > 0 && (
            <Fact name="To">
              {to.map(({ name, fresh }) => (
                <span key={name} className="mr-2 inline-flex items-baseline gap-1.5 break-all">
                  {showHidden(name)}
                  {fresh && <span className="rounded-full px-1.5 text-xs whitespace-nowrap text-warning ring-1 ring-ring-control ring-inset">New recipient</span>}
                </span>
              ))}
            </Fact>
          )}
          {amountUsd && (
            <Fact name="Amount">
              <span className="font-medium tabular-nums">{showHidden(amountOf(amountUsd))}</span>
            </Fact>
          )}
          {restOf(write).map(([name, value]) => (
            <Fact key={name} name={name}>
              {value}
            </Fact>
          ))}
        </dl>
        {text !== undefined && <p className="border-t border-border pt-2.5 leading-5 break-words whitespace-pre-wrap text-foreground first:border-0 first:pt-0">{showHidden(text)}</p>}
      </div>
      <p className="text-xs text-pretty text-muted-foreground">
        {[
          why && `You asked: “${showHidden(why.said)}”`,
          write.edited && 'You edited this.',
          !write.reversible && 'This cannot be undone.',
          !write.mayApprove && (approveUrl ? 'You can only approve this on the Nexus website, signed in.' : 'Open Nexus in your browser to answer this one.'),
        ]
          .filter(Boolean)
          .join(' ')}
      </p>
    </Card>
  )
}

const Fact = ({ name, children }: { name: string; children: React.ReactNode }) => (
  <>
    <dt className="text-muted-foreground">{name}</dt>
    <dd className="min-w-0 break-words whitespace-pre-wrap text-foreground">{children}</dd>
  </>
)

const appName = (connector: string) => showHidden(connectorName(connector))

/** What may be changed before it goes. Saving sends nothing: the card comes back with the new text, and asks again. */
function Edit({ element, write, sent, error, more, onCancel, onSave }: { element: React.RefObject<HTMLElement | null>; write: Write; sent: boolean; error?: string; more: number; onCancel(): void; onSave(changes: string): void }) {
  const [values, setValues] = useState(() => fieldsOf(write))
  const [problem, setProblem] = useState<string>()
  const save = () => {
    const changes = changesOf(write, values)
    if (typeof changes === 'string') return setProblem(changes)
    if (Object.keys(changes).length === 0) return onCancel()
    setProblem(undefined)
    onSave(JSON.stringify(changes))
  }
  return (
    <Card
      element={element}
      title="Edit before it goes"
      onKeyDown={(event) => {
        if (event.key !== 'Enter' || event.defaultPrevented || event.nativeEvent.isComposing || event.repeat || sent) return
        if (!(event.target instanceof HTMLInputElement || (event.target instanceof HTMLTextAreaElement && (event.metaKey || event.ctrlKey)))) return
        event.preventDefault()
        event.stopPropagation()
        save()
      }}
      agent="nexus"
      logo={write.connector && <ServiceLogo connector={write.connector} />}
      error={problem ?? error}
      more={more}
      footer={
        <>
          <Button disabled={sent} onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="primary" loading={sent} onClick={save}>
            Save changes
          </Button>
        </>
      }
    >
      <div className="scroll-y -m-1 flex min-h-0 flex-col gap-3 p-1">
        {write.edit.map(({ name, label, kind }, at) => {
          const field = { value: values[name] ?? '', disabled: sent, autoFocus: at === 0, onChange: ({ target }: { target: { value: string } }) => setValues({ ...values, [name]: target.value }) }
          return (
            <FieldLabel key={name} label={label} hint={kind === 'addresses' ? 'Separate addresses with a comma' : undefined}>
              {kind === 'lines' ? <Textarea rows={6} {...field} /> : <Input {...field} />}
            </FieldLabel>
          )
        })}
      </div>
      <p className="text-xs text-pretty text-muted-foreground">Nothing is sent yet. Nexus asks for your approval again.</p>
    </Card>
  )
}
