import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { duration, timeOfDay } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { navigate } from '@/models/navigation'
import { startInCloud } from '@/features/home'
import { useCloudNotYet } from '@/features/safety'
import { Row, Section, SHARED, useFailure } from '@/features/settings'
import { now } from '@/services/core'
import { Button, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuLabel, MenuTrigger, Tooltip } from '@/ui'
import { Ellipsis } from 'lucide-react'
import type { CloudMachine } from '@shared/rest/cloud'
import { keepAwake, useMachineAction } from './actions'
import { useMachines } from './machines'
import { useMachineSettings } from './sizes'
import { SizeMark } from './SizeMark'
import { nowRow } from './words'

const clock = (at: number) => timeOfDay(new Date(at).toISOString())
const DOT = { awake: 'bg-success', soon: 'bg-waiting', other: 'bg-icon' }
/** One width beside the times, so that these line up. */
const BUTTONS = 'flex items-center justify-end gap-2 @lg:min-w-40'

/** Each of the person's machines now. A list that cannot be had shows nothing: machines are off, or not for them. */
export function Now() {
  const machines = useMachines()
  const { data: known } = useMachineSettings()
  const { act, busy, error } = useMachineAction()
  const failure = useFailure(machines.isError && !machines.data ? machines.error.message : undefined, () => machines.refetch())
  const notYet = useCloudNotYet()
  useTick(30_000)
  if (machines.isPending || machines.data === null || failure.said) return null
  const listed = machines.data?.reduce((sum, { id }) => sum + (known?.machines.find((one) => one.id === id)?.ranMs ?? 0), 0) ?? 0
  return (
    <Section title="Your machines" foot="A sleeping machine costs nothing. Deleting a session deletes its machine." anchor="now" action={
        <>
          {error && <span role="alert" className="text-sm text-destructive">{error}</span>}
          {!notYet && (
            <Button size="sm" onClick={() => (startInCloud(), navigate('home', {}))}>
              Start a session
            </Button>
          )}
        </>
      }>
      {machines.isError && !machines.data ? (
        <Row label={failure.shared ? SHARED : "Couldn't load your cloud machines"} hint={machines.error.message}>
          <Button size="sm" onClick={failure.retryAll}>
            Try again
          </Button>
        </Row>
      ) : (
        <div className="@container divide-y divide-border">
          {!machines.data?.length && <Row label="You have no cloud machines" hint="Each session you start in the cloud gets one." />}
          {machines.data?.map((machine) => {
            const { id, name, state, tone, line, more, action } = nowRow(machine, now(), clock)
            const use = known?.machines.find((one) => one.id === id)
            return (
              <Row
                key={id}
                label={name}
                lead={use && <SizeMark size={use.size} sizes={known!.sizes} />}
                below={!!use}
                hint={
                  <Told more={more}>
                    <span aria-hidden className={cn('mr-1.5 inline-block size-2 rounded-full', DOT[tone])} />
                    {[state, line].filter(Boolean).join(' · ')}
                  </Told>
                }
              >
                {!!use?.ranMs && <Ran ms={use.ranMs} />}
                <span className={BUTTONS}>
                  {machine.session && (
                    <Button size="sm" variant="ghost" aria-label={`Open ${name}`} onClick={() => navigate('session', { session: machine.session! })}>
                      Open
                    </Button>
                  )}
                  {action && (
                    <Button size="sm" aria-label={`${action === 'wake' ? 'Wake' : 'Put to sleep'}: ${name}`} disabled={!!busy} onClick={() => void act(action, id)}>
                      {action === 'wake' ? 'Wake' : 'Put to sleep'}
                    </Button>
                  )}
                  {machine.state === 'ready' && machine.hold !== undefined && <AwakeMenu name={name} machine={machine} />}
                </span>
              </Row>
            )
          })}
          {!!known?.ranMs && (
            <Row label="This month" hint={known.ranMs - listed >= 60_000 && 'With deleted machines'} lead={<span className="size-8 shrink-0" />} level>
              <Ran ms={known.ranMs} all />
              <span className="hidden min-w-40 @lg:block" />
            </Row>
          )}
        </div>
      )}
    </Section>
  )
}

/** The state in a few words. The rest shows on hover, and a screen reader reads it. */
const Told = ({ more, children }: { more?: string; children: ReactNode }) =>
  more ? (
    <Tooltip label={more}>
      <span>
        {children}
        <span className="sr-only">. {more}</span>
      </span>
    </Tooltip>
  ) : (
    children
  )

/** How long one machine, or all of them, ran. The times stand in one column, over their total. */
function Ran({ ms, all }: { ms: number; all?: boolean }) {
  const words = `${all ? 'Your machines ran' : 'Ran'} ${duration(ms)} this month`
  return (
    <Tooltip label={words}>
      <span className={cn('text-sm leading-5 tabular-nums @lg:mr-1', all ? 'text-foreground' : 'text-muted-foreground @max-lg:mr-auto')}>
        <span aria-hidden>{duration(ms)}</span>
        <span className="sr-only">{words}</span>
      </span>
    </Tooltip>
  )
}

function AwakeMenu({ name, machine: { id, hold } }: { name: string; machine: CloudMachine }) {
  return (
    <Menu>
      <MenuTrigger asChild>
        <IconButton size="sm" icon={Ellipsis} label={`Keep awake: ${name}`} />
      </MenuTrigger>
      <MenuContent align="end">
        <MenuLabel>Keep awake</MenuLabel>
        <MenuCheckItem checked={!hold} onSelect={() => keepAwake(id, null)}>
          Use my settings
        </MenuCheckItem>
        <MenuItem onSelect={() => keepAwake(id, { minutes: 60 })}>For 1 hour</MenuItem>
        <MenuItem onSelect={() => keepAwake(id, { minutes: 240 })}>For 4 hours</MenuItem>
        <MenuCheckItem checked={!!hold && hold.until === undefined} onSelect={() => keepAwake(id, {})}>
          Until I archive the session
        </MenuCheckItem>
      </MenuContent>
    </Menu>
  )
}
