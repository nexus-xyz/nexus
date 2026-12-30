import { Plus } from 'lucide-react'
import { useEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { startOn } from '@/models/agents'
import { useSignInAgain } from '@/models/cloudPlans'
import type { PlanAccount, PlanMaker } from '@/models/plans'
import { Button, Collapse, IconButton, Skeleton } from '@/ui'
import { LimitsWaiting } from '@/ui/Meter'
import { About, Accounts, AddAccount, CloudToo, type Manages, MarkTile, Yes } from './Accounts'
import { ConnectingPlan } from './ConnectingPlan'
import { InstallStep } from './InstallStep'
import { nextStep } from './next'
import type { Connects } from './useConnecting'
import { about, endedWords, isConnected, isHere, nameOf } from './words'

/** One maker's plan with its accounts, and the approval under it. An `li` as wide as its list. */
export function PlanRow({ maker, connects, locked, cloudToo, manage }: { maker: PlanMaker; connects: Connects; /** The organization allows none: nothing can be connected. */ locked?: boolean; /** It runs here, from before they had an account. */ cloudToo?: boolean; manage?: Manages }) {
  const { agent, plan, name, accounts, missing, signsIn, adds, problem } = maker
  const next = nextStep(maker)
  const signInAgain = useSignInAgain()
  const busy = connects.agent === agent
  const several = accounts.length > 1
  const connected = isConnected(maker)
  const [only] = accounts
  const choices = accounts.filter(isHere).length > 1
  const can = !busy && !missing && !locked
  const more = can && adds && (connected || several || only?.off)
  // On the page that manages them, each account is a block of its own.
  const blocks = !!manage && accounts.length > 0

  // The button that opened the approval is gone while it runs. After it, the keyboard is in the row again.
  const row = useRef<HTMLLIElement>(null)
  const was = useRef(busy)
  useEffect(() => {
    if (was.current && !busy && (document.activeElement === document.body || row.current?.contains(document.activeElement))) row.current?.querySelector<HTMLElement>('button:not([inert] *)')?.focus()
    was.current = busy
  }, [busy])

  const connect = (account: PlanAccount | undefined, label: string) => (
    <Button size="sm" aria-label={`${account?.ended ? 'Connect again' : 'Connect'} ${label}`} onClick={() => connects.connect(maker, account?.id)}>
      {account?.ended ? 'Connect again' : 'Connect'}
    </Button>
  )
  return (
    <li ref={row} data-anchor={`plan-${agent}`} aria-label={plan} className={several && !blocks ? 'pb-3' : undefined}>
      {blocks ? (
        <Accounts maker={maker} manage={manage} cloudToo={cloudToo && can} connect={(one) => !one.connected && !one.off && can && signsIn && !signInAgain && connect(one, several ? nameOf(maker, one) : plan)}>
          {next?.kind === 'install' && <InstallStep name={name} command={next.command} />}
          {more && <AddAccount plan={plan} add={() => connects.connect(maker)} />}
        </Accounts>
      ) : (
        <div className="flex min-h-15 items-center gap-3 py-2.5">
          <MarkTile agent={agent} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5 text-base leading-5 text-foreground">
              <span className="truncate">{plan}</span>
              {connected && !several && <Yes />}
            </div>
            <div className="mt-0.5 text-hint text-muted-foreground max-sm:wrap-anywhere sm:truncate">{about(maker)}</div>
            {problem && !missing && <div className="mt-0.5 text-hint text-warning">{problem}</div>}
            {cloudToo && can && !connected && !maker.onlyHere && <CloudToo plan={plan} />}
            {only && !several && <About words={[only.off && !isHere(only) && !only.ended && 'Not available in the cloud right now']} ended={endedWords(maker, only)} />}
          </div>
          {can && !several && next?.kind === 'connect' && connect(only, plan)}
          {/* Its words would take the room of the plan's name. */}
          {more && <IconButton icon={Plus} label={`Add ${plan} account`} onClick={() => connects.connect(maker)} />}
          {next?.kind === 'install' && <InstallStep name={name} command={next.command} />}
        </div>
      )}
      {!manage && several && (
        <div role={choices ? 'radiogroup' : undefined} aria-label={choices ? `${plan} account for new sessions` : undefined} className="ml-11 flex flex-col gap-0.5 rounded-control bg-sunk p-0.5 shadow-sunk">
          {accounts.map((one) => {
            const picks = choices && isHere(one)
            const words = one.off && !isHere(one) && !one.ended && 'Not available in the cloud right now'
            const text = (
              <span className="min-w-0 flex-1 py-1.5">
                <span className="flex items-center gap-1.5 text-sm text-foreground">
                  <span title={nameOf(maker, one)} className="truncate">{nameOf(maker, one)}</span>
                  {one.connected && <Yes />}
                </span>
                <About words={[one.email && one.plan, words]} ended={endedWords(maker, one)} />
              </span>
            )
            return (
              <div key={one.id} className={cn('transition-state flex min-h-11 items-center gap-1.5 rounded-sm pr-2 has-[input:focus-visible]:outline-2 has-[input:focus-visible]:outline-focus', picks && one.starts ? 'bg-control shadow-raised' : picks && 'hover:bg-hover')}>
                {picks ? (
                  <label className="flex min-w-0 flex-1 items-center gap-2.5 pl-3">
                    <input type="radio" name={`account-${agent}`} className="sr-only" checked={one.starts} onChange={() => startOn(agent, one.id)} />
                    {text}
                  </label>
                ) : (
                  <div className="flex min-w-0 flex-1 items-center pl-3">{text}</div>
                )}
                {!one.connected && !one.off && can && signsIn && connect(one, nameOf(maker, one))}
              </div>
            )
          })}
        </div>
      )}
      <Collapse open={busy} className={several && !blocks ? 'pt-3 pl-11' : 'pl-11'}>
        <ConnectingPlan maker={maker} account={connects.account} leaves={!busy} close={connects.close} />
      </Collapse>
    </li>
  )
}

/** Stands for a plan that is still being read. `limits`: with what is left of it. */
export const PlanWaiting = ({ limits }: { limits?: boolean }) => (
  <li aria-hidden className={limits ? 'py-3' : undefined}>
    <div className={cn('flex items-center gap-3', limits ? 'min-h-9' : 'min-h-15')}>
      <span className="size-8 shrink-0 rounded-control bg-muted" />
      <span className="flex flex-1 flex-col gap-1.5">
        <Skeleton width={90} />
        <Skeleton width={150} />
      </span>
    </div>
    {limits && <LimitsWaiting className="mt-2 ml-11" />}
  </li>
)
