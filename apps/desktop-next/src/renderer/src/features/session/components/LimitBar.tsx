import { ChevronDown } from 'lucide-react'
import { CONTINUE, CONTINUE_NOW, limitBar, limitText, resetsOn } from '@shared/view-models'
import { useMachine } from '@/features/cloud-machines'
import type { Next } from '@/features/model-picker'
import { planOf } from '@/lib/format'
import { letNexusGoOn, useNexusGoesOn } from '@/models/nexusGoesOn'
import { useOwnKey } from '@/models/ownKey'
import { configureSession, sendMessage, updateSession, useKeeps, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { Button, Icon, Menu, MenuContent, MenuItem, MenuTrigger, Pill } from '@/ui'
import { switchAtLimit, useLimitLogins } from '../login'
import { moveTo, useNextAccounts, useWaitsOn } from '../move'

/** The agent keeps the account it started on. It ends with its machine, and else about half an hour after the last message. */
const uses = (asleep: boolean) => (asleep ? 'This session uses it from your next message.' : 'This session uses it once its agent starts again, about half an hour after the last message.')

function Accounts({ of, label = 'Switch account', onPick }: { of: readonly Next[]; label?: string; onPick(one: Next): void }) {
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm">
          {label}
          <Icon icon={ChevronDown} size={14} />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        {of.map((one) => (
          <MenuItem key={one.id} detail={one.left} onSelect={() => onPick(one)}>
            {one.name}
          </MenuItem>
        ))}
      </MenuContent>
    </Menu>
  )
}

/** The person's plan stopped the last turn at its usage limit. */
export function LimitBar({ session }: { session: string }) {
  const row = useSessionRow(session)
  const bar = row && limitBar(row)
  const next = useNextAccounts(session, !!bar)
  const waitsOn = useWaitsOn(session)
  const keeps = useKeeps(session)
  const asleep = useMachine(session)?.state === 'sleeping'
  const limit = bar && String(row.limited?.resetsAt ?? '')
  const { others, switched } = useLimitLogins(session, limit)
  const key = useOwnKey(session)
  const nexus = useNexusGoesOn(session).can
  if (!bar) return null
  // The agent starts again on the other account, and what it left running would end with it: the engine waits for that.
  const waits = !!row.background
  /** Until the reset nothing goes on here but on another account, and only the person picks one. */
  const stands = waitsOn !== undefined && bar.resetsAt !== undefined && bar.resetsAt > now()
  const resets = bar.resetsAt === undefined ? '' : resetsOn(bar.resetsAt, now())
  const only = next.length === 1 && !stands ? next[0] : undefined
  /** One press goes on now, on the organization's own key. The plan has nothing left to go on with before its reset. */
  const paid = key && !key.until && !waits ? key : undefined
  /** Claude or Codex would take the next call from the credits that the person bought. The engine keeps messages until they say so. */
  const credits = !!row.limited?.credits && bar.resetsAt !== undefined && bar.resetsAt > now()
  const plan = planOf(row.agent)
  /** The last answer was whole, so only what the person sends now waits. */
  const whole = credits && row.lastTurn?.state === 'done'
  const spent = stands || credits || ((!!paid || nexus) && bar.resetsAt !== undefined && bar.resetsAt > now())
  const stays = [...new Set(next.map(({ id }) => keeps(id)))]
  return (
    <Pill role="status" className="flex-col items-stretch gap-1">
      <div className="flex items-center gap-2 max-sm:flex-wrap max-sm:justify-end">
        <span className="min-w-0 flex-1 max-sm:basis-full">{credits ? `Your ${plan} plan is used up. ${whole ? 'What you send now goes' : bar.scheduled ? 'This session continues by itself' : 'The limit resets'} ${resets}.` : stands ? `${waitsOn || 'Your plan'} is used up, so this session waits. ${bar.scheduled ? 'It continues by itself' : 'The limit resets'} ${resets}.` : limitText(bar, resets)}</span>
        {bar.atReset && !whole && (
          <Button size="sm" onClick={() => void updateSession(session, { continueAtReset: bar.atReset!.sends })}>
            {bar.atReset.label}
          </Button>
        )}
        {!spent && (
          <Button size="sm" onClick={() => sendMessage(session, CONTINUE)}>
            {CONTINUE_NOW}
          </Button>
        )}
      </div>
      {next.length > 0 && (
        <div className="flex items-center gap-2 border-t border-border pt-1">
          <span className="min-w-0 flex-1 text-pretty">
            {waits ? 'You can continue on another account once the background tasks of this session end.' : only ? `Or continue on ${only.name}${only.left ? `, ${only.left}` : ''}. ${stays[0]}` : `Or continue on ${next.length === 1 ? 'your other account' : 'another of your accounts'}. ${stays.length === 1 ? stays[0] : 'The files stay. On an account that this session ran on before, the agent may not remember what was done since.'}`}
          </span>
          {waits ? null : only ? (
            <Button size="sm" onClick={() => void moveTo(session, only, CONTINUE)}>
              Switch and continue
            </Button>
          ) : (
            <Accounts of={next} label={stands ? 'Pick another account' : undefined} onPick={(one) => void moveTo(session, one, CONTINUE)} />
          )}
        </div>
      )}
      {(paid || credits) && (
        <div className="flex items-center gap-2 border-t border-border pt-1 max-sm:flex-col max-sm:items-stretch">
          <span className="min-w-0 flex-1 text-pretty">Or go on now. Your plan pays again once it resets.</span>
          {paid && (
            <Button size="sm" onClick={() => void configureSession(session, { via: 'nexus' })}>
              Continue on {paid.name}
            </Button>
          )}
          {credits && (
            <Button size="sm" onClick={() => void configureSession(session, { via: 'planCredits' })}>
              Continue on {plan} usage credits
            </Button>
          )}
        </div>
      )}
      {nexus && (
        <div className="flex items-center gap-2 border-t border-border pt-1 max-sm:flex-col max-sm:items-stretch">
          <span className="min-w-0 flex-1 text-pretty">Or let Nexus go on now. It uses Nexus credits until your plan resets.</span>
          <Button size="sm" onClick={() => void letNexusGoOn(session)}>
            Continue with Nexus
          </Button>
        </div>
      )}
      {/* In the cloud the agent that runs keeps the account it started on, so nothing goes on by itself here. */}
      {(switched || others.length > 0) && (
        <div className="flex items-center gap-2 border-t border-border pt-1">
          <span className="min-w-0 flex-1 text-pretty">
            {switched ? `Switched to ${switched}.` : others.length === 1 ? `Or switch to ${others[0]!.name}.` : 'Or switch to another of your accounts.'} {uses(asleep)}
          </span>
          {others.length === 1 ? (
            <Button size="sm" onClick={() => void switchAtLimit(session, row.agent ?? '', others[0]!, limit!)}>
              Switch account
            </Button>
          ) : (
            others.length > 1 && <Accounts of={others} onPick={(one) => void switchAtLimit(session, row.agent ?? '', one, limit!)} />
          )}
        </div>
      )}
    </Pill>
  )
}
