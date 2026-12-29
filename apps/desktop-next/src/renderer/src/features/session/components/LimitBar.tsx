import { ChevronDown, MoreHorizontal } from 'lucide-react'
import { CONTINUE, CONTINUE_NOW, limitBar, resetsSoon } from '@shared/view-models'
import { useMachine } from '@/features/cloud-machines'
import { planOf } from '@/lib/format'
import { letNexusGoOn, useNexusGoesOn } from '@/models/nexusGoesOn'
import { useOwnKey } from '@/models/ownKey'
import { configureSession, sendMessage, updateSession, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { Button, Icon, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, Pill } from '@/ui'
import { switchAtLimit, useLimitLogins } from '../login'
import { moveTo, useNextAccounts, useWaitsOn } from '../move'

/** One way to go on before the reset, by the name of who pays for it. */
interface Way {
  name: string
  left?: string
  go(): void
}

/** The person's plan stopped the last turn at its usage limit: when it goes on by itself, and one press to go on now. */
export function LimitBar({ session }: { session: string }) {
  const row = useSessionRow(session)
  const bar = row && limitBar(row)
  const next = useNextAccounts(session, !!bar)
  const waitsOn = useWaitsOn(session)
  const asleep = useMachine(session)?.state === 'sleeping'
  const limit = bar && String(row.limited?.resetsAt ?? '')
  const { others, switched } = useLimitLogins(session, limit)
  const key = useOwnKey(session)
  const nexus = useNexusGoesOn(session).can
  if (!bar) return null
  const plan = planOf(row.agent)
  const ends = bar.resetsAt !== undefined && bar.resetsAt > now() ? bar.resetsAt : undefined
  const credits = !!row.limited?.credits && ends !== undefined
  // An agent that starts again would end what it left running: the engine waits for that.
  const free = !row.background

  const ways: Way[] = [
    ...(free ? next.map((one): Way => ({ name: one.name, left: one.left, go: () => void moveTo(session, one, CONTINUE) })) : []),
    ...(key && !key.until && free ? [{ name: key.name, go: () => void configureSession(session, { via: 'nexus' }) }] : []),
    ...(credits ? [{ name: `${plan} usage credits`, go: () => void configureSession(session, { via: 'planCredits' }) }] : []),
    ...(nexus ? [{ name: 'Nexus credits', go: () => void letNexusGoOn(session) }] : []),
  ]
  const goOn = () => void sendMessage(session, CONTINUE)
  // The plan itself has room again, or nobody says when.
  if (ways.length && ends === undefined) ways.unshift({ name: `your ${plan} plan`, go: goOn })
  // In the cloud the agent that runs keeps its account, so another one is for later, and nothing goes on with the press.
  const logins = others.map((one): Way => ({ name: one.name, go: () => void switchAtLimit(session, row.agent ?? '', one, limit!) }))
  /** Until the reset nothing goes on without another payer, and only the person picks one. */
  const stands = ends !== undefined && (waitsOn !== undefined || credits)
  /** The last answer was whole, so only what the person sends now waits. */
  const whole = credits && row.lastTurn?.state === 'done'
  const atReset = whole ? undefined : bar.atReset

  const when = bar.resetsAt === undefined ? '' : ` ${bar.scheduled && !whole ? 'Continues' : 'Resets'} ${resetsSoon(bar.resetsAt, now())}.`
  const says = switched ? `Switched to ${switched}. In use ${asleep ? 'from your next message' : 'after half an hour without messages'}.` : `${plan} plan used up.${when}`
  return (
    <Pill role="status" className="max-sm:flex-wrap max-sm:gap-y-1 max-sm:py-2">
      <span className="min-w-0 flex-1 text-pretty max-sm:basis-32">{says}</span>
      <span className="ml-auto flex max-w-full shrink-0 items-center gap-1">
        {logins.length > 0 ? <Ways of={logins} verb="Switch to" label="Switch account" /> : ways.length > 0 ? <Ways of={ways} verb="Continue on" label={CONTINUE_NOW} /> : !stands && <Button size="sm" onClick={goOn}>{CONTINUE_NOW}</Button>}
        {(atReset || logins.length > 0) && (
          <Menu>
            <MenuTrigger asChild>
              <IconButton size="sm" icon={MoreHorizontal} label="More for this limit" tooltip={false} />
            </MenuTrigger>
            <MenuContent align="end">
              {logins.length > 0 && <MenuItem onSelect={goOn}>{CONTINUE_NOW}</MenuItem>}
              {atReset && <MenuItem onSelect={() => void updateSession(session, { continueAtReset: atReset.sends })}>{atReset.label}</MenuItem>}
            </MenuContent>
          </Menu>
        )}
      </span>
    </Pill>
  )
}

/** One way is a button that names it. More are a menu, and the press on a name is the choice. */
function Ways({ of, verb, label }: { of: readonly Way[]; verb: string; label: string }) {
  if (of.length === 1)
    return (
      <Button size="sm" className="min-w-0" onClick={of[0]!.go}>
        <span className="truncate">
          {verb} {of[0]!.name}
        </span>
      </Button>
    )
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm">
          {label}
          <Icon icon={ChevronDown} size={14} />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        {of.map(({ name, left, go }) => (
          <MenuItem key={name} detail={left} onSelect={go}>
            {name.replace(/^your /, 'Your ')}
          </MenuItem>
        ))}
      </MenuContent>
    </Menu>
  )
}
