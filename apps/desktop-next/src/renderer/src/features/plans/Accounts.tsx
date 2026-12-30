import { ArrowLeftRight, Check, Ellipsis, LogOut, Plus, RotateCcw, Unplug } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { cn } from '@/lib/cn'
import type { LimitLeft } from '@/lib/limits'
import { startOn } from '@/models/agents'
import { useOwnCloud } from '@/models/cloudPlans'
import type { PlanAccount, PlanMaker } from '@/models/plans'
import { AgentMark, Button, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Switch } from '@/ui'
import { LimitBars, LimitsWaiting } from '@/ui/Meter'
import { endedWords, isHere, nameOf } from './words'

/** What is left of an account. No `limits` and no `state`: this computer does not know it, so nothing is said. */
export interface AccountLeft {
  limits: readonly LimitLeft[]
  /** "2 hours ago", if they were read long ago. */
  read?: string
  /** `none`: it was read, and its maker says nothing. */
  state?: 'reads' | 'failed' | 'none'
  /** Reads them again now. */
  again(): Promise<unknown>
}

/** What a page that manages the plans does with an account. The first days leave it out. */
export interface Manages {
  left(maker: PlanMaker, account: PlanAccount): AccountLeft
  /** Undefined: no cloud to disconnect it from. */
  disconnect?(maker: PlanMaker, account: PlanAccount): void
  /** Undefined: Nexus cannot sign this one out. */
  signOut(maker: PlanMaker, account: PlanAccount): (() => void) | undefined
  /** Whether sessions change to another of its accounts near a limit. Undefined: this agent's never do. */
  switches?(maker: PlanMaker): { on: boolean; /** One that was started on a picked account stays there. */ keepsPicked: boolean; set(on: boolean): void; skipped(account: PlanAccount): boolean; skip(account: PlanAccount, skip: boolean): void } | undefined
  /** The resets that its maker gave the account, which clear its limits at once. */
  resets?(maker: PlanMaker, account: PlanAccount): { text: string; use(): void } | undefined
}

/** A maker's accounts, each a block with what is left of it, and under them what goes for all. `children`: the ways to get more. */
export function Accounts({ maker, manage, cloudToo, connect, children }: { maker: PlanMaker; manage: Manages; cloudToo?: boolean; connect(account: PlanAccount): ReactNode; children?: ReactNode }) {
  const { agent, plan, accounts, missing, problem } = maker
  const choices = accounts.filter(isHere).length > 1
  const switches = choices ? manage.switches?.(maker) : undefined
  return (
    <>
      <div role={choices ? 'radiogroup' : undefined} aria-label={choices ? `${plan} account for new sessions` : undefined} className="divide-y divide-border">
        {accounts.map((one) => (
          <Block key={one.id} maker={maker} account={one} manage={manage} picks={choices && isHere(one)} skips={!!switches?.on}>
            {connect(one)}
          </Block>
        ))}
      </div>
      {(problem && !missing) || (cloudToo && !maker.onlyHere && !accounts.some(({ connected }) => connected)) ? (
        <div className="-mt-1 pb-3 pl-11">
          {problem && !missing && <div className="text-hint text-warning">{problem}</div>}
          {cloudToo && !maker.onlyHere && !accounts.some(({ connected }) => connected) && <CloudToo plan={plan} />}
        </div>
      ) : null}
      <div className="-mt-1 flex pb-2.5 pl-8.5 empty:hidden">{children}</div>
      {switches && (
        // It is about all of them, not the last one.
        <div className="ml-11 flex items-center gap-3 border-t border-border py-3">
          <div className="min-w-0 flex-1">
            <div className="text-sm text-foreground">Switch accounts near a limit</div>
            <div className="text-hint text-muted-foreground">{agent === 'codex' ? `At 90% of a limit, new sessions start on another account with more left, ${switches.keepsPicked ? 'unless you pick one for the session' : 'not on the one you picked'}.` : `At 90% of a limit, sessions move to another account with more left, ${switches.keepsPicked ? 'unless you picked one when you started them' : 'also from one you picked'}.`}</div>
          </div>
          <Switch label={`Switch ${plan} accounts near a limit`} checked={switches.on} onCheckedChange={switches.set} />
        </div>
      )}
    </>
  )
}

function Block({ maker, account, manage, picks, skips, children }: { maker: PlanMaker; account: PlanAccount; manage: Manages; /** New sessions can start on it, or on another one. */ picks: boolean; skips: boolean; children?: ReactNode }) {
  const { agent, plan } = maker
  const { limits, read, state, again } = manage.left(maker, account)
  const [tries, setTries] = useState(false)
  const ended = endedWords(maker, account)
  const here = isHere(account)
  const name = nameOf(maker, account)
  const ownCloud = useOwnCloud()
  const kept = !here && !ended && (ownCloud ? "Not used on your organization's machines" : account.off ? 'Not available in the cloud right now' : 'Cloud only')
  const local = here && !account.connected && !ended && !account.off && !ownCloud && 'Not connected for the cloud'
  return (
    <div
      className={cn(
        'group/account relative isolate py-3',
        picks && 'before:transition-state before:absolute before:inset-y-0 before:-inset-x-4 before:-z-1 has-[input:focus-visible]:before:ring-2 has-[input:focus-visible]:before:ring-ring has-[input:focus-visible]:before:ring-inset',
        picks && !account.starts && 'hover:before:bg-hover',
        // The card's own corners.
        'in-[li:first-child]:first:before:rounded-t-md',
      )}
    >
      <div className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-2">
        <MarkTile agent={agent} />
        <div className="min-w-40 flex-1">
          <div className="flex items-center gap-1.5 text-base leading-5 text-foreground">
            <span className="truncate" title={name}>
              {name}
            </span>
            {account.connected && (here || !ownCloud) && <Yes />}
          </div>
          <About words={[account.email && (account.plan ?? plan), kept || local, manage.resets?.(maker, account)?.text, skips && here && manage.switches?.(maker)?.skipped(account) && 'Skipped when switching', !ended && state === 'none' && 'Limits not available', !ended && !!limits.length && read && `Last read ${read}`]} ended={ended} />
        </div>
        <div className="ml-auto flex flex-wrap items-center justify-end gap-3">
          {picks && (
            // The whole block picks it. What else can be pressed stands over this.
            <label className="shrink-0 text-xs after:absolute after:inset-y-0 after:-inset-x-4">
              <input type="radio" name={`account-${agent}`} aria-label={[name, account.email && account.plan].filter(Boolean).join(', ')} className="peer sr-only" checked={account.starts} onChange={() => startOn(agent, account.id)} />
              {account.starts ? (
                <span className="flex h-5 items-center rounded-full bg-muted px-2 text-foreground">Default</span>
              ) : (
                <span className="transition-state text-muted-foreground opacity-0 group-hover/account:opacity-100 peer-focus-visible:opacity-100 pointer-coarse:opacity-100">Make default</span>
              )}
            </label>
          )}
          <div className="relative z-1 flex shrink-0 items-center gap-1.5 empty:hidden">
            {children}
            <More maker={maker} account={account} manage={manage} />
          </div>
        </div>
      </div>
      {!ended && (limits.length > 0 || state === 'reads') && (limits.length ? <LimitBars of={limits} old={!!read} className="mt-2 ml-11" /> : <LimitsWaiting className="mt-2 ml-11" />)}
      {!ended && state === 'failed' && (
        <div className="relative z-1 mt-1 ml-11 flex min-h-7 w-fit items-center gap-2 text-hint text-muted-foreground">
          Couldn&apos;t load the limits
          <Button size="sm" variant="ghost" loading={tries} aria-label={`Try to load the limits of ${name} again`} onClick={() => (setTries(true), void again().finally(() => setTries(false)))}>
            Try again
          </Button>
        </div>
      )}
    </div>
  )
}

export const MarkTile = ({ agent }: { agent: string }) => (
  <span data-joins={agent} className="flex size-8 shrink-0 items-center justify-center rounded-control bg-control shadow-raised">
    <AgentMark of={agent} size={16} />
  </span>
)

export const AddAccount = ({ plan, add }: { plan: string; add(): void }) => (
  <Button size="sm" variant="ghost" icon={Plus} className="text-muted-foreground" onClick={add}>
    Add {plan} account
  </Button>
)

export const CloudToo = ({ plan }: { plan: string }) => <div className="mt-0.5 text-hint text-pretty text-foreground">Use your {plan} plan in the cloud too</div>

export const Yes = () => (
  <>
    <Icon icon={Check} size={15} className="animate-pop shrink-0 text-success" />
    <span className="sr-only">Connected</span>
  </>
)

/** The quiet line under an account's name, or that it must be connected again. */
export function About({ words, ended }: { words: readonly (string | false | null | undefined)[]; ended?: string }) {
  const line = words.filter(Boolean).join(' · ')
  if (!line && !ended) return null
  return (
    <span className="mt-0.5 block text-hint text-pretty text-muted-foreground">
      {line}
      {line && ended && ' · '}
      {ended && <span className="text-waiting">{ended}</span>}
    </span>
  )
}

/** The small actions of one account. */
function More({ maker, account, manage }: { maker: PlanMaker; account: PlanAccount; manage: Manages }) {
  const signOut = manage.signOut(maker, account)
  const { disconnect } = manage
  const kept = disconnect && (account.off || (!maker.onlyHere && (account.connected || account.ended)))
  const resets = manage.resets?.(maker, account)
  const switches = isHere(account) && maker.accounts.filter(isHere).length > 1 ? manage.switches?.(maker) : undefined
  if (!kept && !signOut && !resets && !switches?.on) return null
  return (
    <Menu>
      <MenuTrigger asChild>
        <IconButton icon={Ellipsis} size="sm" label={`More for ${nameOf(maker, account)}`} tooltip={false} />
      </MenuTrigger>
      <MenuContent align="end">
        {resets && (
          <MenuItem icon={RotateCcw} onSelect={resets.use}>
            Use a reset…
          </MenuItem>
        )}
        {switches?.on && (
          <MenuCheckItem checked={switches.skipped(account)} mark={<Icon icon={ArrowLeftRight} className="text-icon" />} onSelect={() => switches.skip(account, !switches.skipped(account))}>
            Skip when switching
          </MenuCheckItem>
        )}
        {(resets || switches?.on) && (kept || signOut) && <MenuSeparator />}
        {kept && (
          <MenuItem icon={Unplug} onSelect={() => disconnect(maker, account)}>
            Disconnect
          </MenuItem>
        )}
        {signOut && (
          <MenuItem icon={LogOut} onSelect={signOut}>
            Sign out on this computer
          </MenuItem>
        )}
      </MenuContent>
    </Menu>
  )
}
