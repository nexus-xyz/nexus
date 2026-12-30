import { cn } from '@/lib/cn'
import { duration, timeOfDay } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { navigate } from '@/models/navigation'
import { startInCloud } from '@/features/home'
import { useCloudNotYet } from '@/features/safety'
import { Row, Section, SHARED, useFailure } from '@/features/settings'
import { now } from '@/services/core'
import { Button, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuLabel, MenuTrigger } from '@/ui'
import { Ellipsis } from 'lucide-react'
import type { CloudMachine } from '@shared/rest/cloud'
import { keepAwake, useMachineAction } from './actions'
import { useMachines } from './machines'
import { useMachineSettings } from './sizes'
import { SizeMark } from './SizeMark'
import { nowRow } from './words'

const clock = (at: number) => timeOfDay(new Date(at).toISOString())
const DOT = { awake: 'bg-success', soon: 'bg-waiting', other: 'bg-icon' }

/** Each of the person's machines now. A list that cannot be had shows nothing: machines are off, or not for them. */
export function Now() {
  const machines = useMachines()
  const { data: known } = useMachineSettings()
  const { act, busy, error } = useMachineAction()
  const failure = useFailure(machines.isError && !machines.data ? machines.error.message : undefined, () => machines.refetch())
  const notYet = useCloudNotYet()
  useTick(30_000)
  if (machines.isPending || machines.data === null || failure.said) return null
  return (
    <Section title="Your machines" foot="A sleeping machine costs nothing. Deleting a session deletes its machine." anchor="now" action={
        <>
          {error && <span role="alert" className="text-sm text-destructive">{error}</span>}
          {!error && !!known?.ranMs && <span className="text-sm text-muted-foreground tabular-nums">{duration(known.ranMs)} this month</span>}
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
      ) : machines.data?.length ? (
        machines.data.map((machine) => {
          const { id, name, state, tone, line, action } = nowRow(machine, now(), clock)
          const use = known?.machines.find((one) => one.id === id)
          return (
            <Row
              key={id}
              label={name}
              lead={use && <SizeMark size={use.size} sizes={known!.sizes} />}
              hint={
                <>
                  <span aria-hidden className={cn('mr-1.5 inline-block size-2 rounded-full', DOT[tone])} />
                  {[state, line].filter(Boolean).join(' · ')}
                </>
              }
            >
              {!!use?.ranMs && (
                <span className="mr-1 text-sm text-muted-foreground tabular-nums" title="Time it ran this month">
                  {duration(use.ranMs)}
                </span>
              )}
              {/* One width, so that the times line up. */}
              <span className="flex min-w-40 items-center justify-end gap-2">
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
        })
      ) : (
        <Row label="You have no cloud machines" hint="Each session you start in the cloud gets one." />
      )}
    </Section>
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
