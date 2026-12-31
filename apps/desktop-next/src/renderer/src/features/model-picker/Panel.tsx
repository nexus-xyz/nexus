import { type KeyboardEvent, type ReactNode, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { KeyRound, Pin, PinOff, Star } from 'lucide-react'
import { Install } from '@/features/plans'
import { NeedsAccount } from '@/features/needs-account'
import { useStanding } from '@/models/account'
import { useOwnCloud } from '@/models/cloudPlans'
import { OWN } from '@/models/ownAgents'
import { connectPlan } from '@/models/plans'
import { OWN_CLOUD } from '@shared/planLogins'
import { navigate } from '@/models/navigation'
import { keyCaps } from '@/models/keys'
import { type Budget, useBudget } from '@/models/budget'
import { cn } from '@/lib/cn'
import { agentName } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { now as serverNow } from '@/services/core'
import { AgentMark, Button, Icon, IconButton, Keys, markOfModel, PickerList, PickerRow, SearchRow, Segmented, Skeleton, Switch, Tooltip } from '@/ui'
import { type Account, NEXUS, type Offer, staysOn } from './accounts'
import { leftOf, modelSpent } from './goesOn'
import { Connect } from './Connect'
import { effortsOf } from './efforts'
import { useOffers } from './offers'
import { isPhone } from '@/models/settings'
import { notify } from '@/models/notices'
import { MOST, togglePin, usePins } from './pins'
import { PINS, Rail } from './Rail'
import { accountRows, foundRows, isPinned, olderOf, type PickRow, pinOf, pinRows, shownRows } from './rows'
import type { PickerProps } from './types'

/** Where the arrow keys are: Left and Right go from one to the next. */
type Zone = 'rail' | 'models'
const MORE = 'more'
const LIMIT = `You can pin up to ${MOST} models. Unpin one to add another.`

export type PanelProps = PickerProps & { onClose(): void }

/** What the button opens: the accounts, the models of the one that is looked at, and how hard the model thinks. One size, always. */
export function Panel({ at, agent, model, effort, fast, provider, account, session, moving, login, ownKey, creditsUntil, nexusCan, choices, refuses, main, onPick, onClose }: PanelProps) {
  const id = useId()
  const body = useRef<HTMLDivElement>(null)
  const pins = usePins((s) => s.pins)
  const [search, setSearch] = useState('')
  const [viewed, setView] = useState<string>()
  const [zone, setZone] = useState<Zone>('models')
  /** The row that the pointer or the keys went to, by its key. */
  const [on, setOn] = useState<string>()
  const [all, setAll] = useState(false)
  useTick(60_000)
  const { accounts, moves, connect, current, offers: every, named, reading } = useOffers({ at, agent, provider, account, session, login, ownKey, nexusCan, creditsUntil, choices, view: viewed, open: true })
  // The key pays for the agent of this session. The others show only where the session can go to them.
  // Nexus credits that end at a reset pay for Nexus's own agent alone. The plan's agent goes on with the plan, at its account.
  const offers = every.filter(({ account, agent: runs }) => runs === agent || (account.ownKey ? !refuses?.(runs) : !(account.key === NEXUS && account.ends)))
  const now = serverNow()
  const without = useStanding() === 'none'
  const ownCloud = useOwnCloud()

  const views = [...(pins.length ? [PINS] : []), ...accounts.map(({ key }) => key), ...connect.map(({ key }) => key)]
  const view = viewed && views.includes(viewed) ? viewed : views.includes(current) ? current : NEXUS
  const shown = accounts.find(({ key }) => key === view)
  const payer = accounts.find((one) => one.key === NEXUS && !one.why && !one.ownKey && !one.ends)
  const budget = useBudget(!!payer)
  // A disabled query can still have a cached budget. It applies only to the account that spends it.
  const budgetOf = (one: Account | undefined) => (one && one === payer ? budget : undefined)
  const isSpent = (one: Account) => !!usedUp(one, now, budgetOf(one))
  const joining = connect.find(({ key }) => key === view)
  const used = `${current}/${agent}/${model}`

  const stays = (to: Account, runs: string) => (session && agent ? staysOn({ agent, current, moves, ownKey: !!ownKey }, to, runs, agentName, refuses) : undefined)
  const whyOf = (row: PickRow) => row.why ?? stays(row.account, row.agent)
  const { rows, older } = useMemo(() => {
    if (search) return { rows: foundRows(offers, search, agentName, current), older: new Set<string>() }
    if (view === PINS) return { rows: pinRows(offers, pins, accounts), older: new Set<string>() }
    const list = accountRows(offers, view)
    const older = olderOf(list, used)
    return { rows: shownRows(list, older, all), older }
  }, [offers, accounts, pins, search, view, current, used, all])
  const more = !all && older.size > 0
  const keys = [...rows.map(({ key }) => key), ...(more ? [MORE] : [])]
  const inUse = (row: PickRow) => row.key === used
  // On another account the same model is the likely one: then a change of account is one more press.
  const active = on !== undefined && keys.includes(on) ? on : ((search ? undefined : (rows.find(inUse) ?? rows.find((row) => row.agent === agent && row.model === model))?.key) ?? keys[0])

  // A program of the person's own picks these itself, also while another agent is still the one in use.
  const own = !search && shown?.agent === OWN
  const efforts = own ? [] : effortsOf(choices?.effort ?? [], effort)
  const speed = own ? undefined : fast

  const show = useCallback((key: string) => {
    setView(key)
    setSearch('')
    setOn(undefined)
    setAll(false)
  }, [])
  const goConnect = (offer: Offer) => {
    if (offer.install) return show(offer.key)
    if (!offer.signsIn) return onClose(), navigate('settings', { section: 'agents' })
    show(offer.key)
    if (view !== offer.key) void connectPlan(offer.agent, { account: offer.account })
  }

  useEffect(() => void body.current?.querySelector(`[data-row="${CSS.escape(active ?? '')}"]`)?.scrollIntoView({ block: 'nearest' }), [active])

  const pick = (row: PickRow | undefined) => {
    if (!row || whyOf(row)) return false
    if (inUse(row)) return true
    if (row.agent === OWN) return onPick({ agent: OWN, model: row.model, name: row.name }), true
    const same = row.account.key === current && row.agent === agent
    onPick(same ? { model: row.model } : { ...(row.agent !== agent && { agent: row.agent }), model: row.model, payer: row.account.agent ? 'subscription' : 'gateway', provider: named(row.account, row.agent), account: row.account.id })
    return true
  }
  const pin = (row: PickRow | undefined) => {
    if (row && !togglePin(pinOf(row))) notify(LIMIT)
  }

  const step = (by: number) => {
    const next = <T,>(list: readonly T[], from: T | undefined) => list[(list.indexOf(from as T) + by + list.length) % list.length]
    if (zone === 'rail') show(next(views, view)!)
    else if (keys.length) setOn(next(keys, active))
  }
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    const row = rows.find(({ key }) => key === active)
    const digit = !search && !event.ctrlKey && !event.metaKey && !event.altKey && /^[1-9]$/.test(event.key) ? rows.find((one) => one.digit === Number(event.key)) : undefined
    if (event.key === 'ArrowDown') step(1)
    else if (event.key === 'ArrowUp') step(-1)
    // While words are typed, Left and Right move in them.
    else if (event.key === 'ArrowLeft' && !search) setZone('rail')
    else if (event.key === 'ArrowRight' && !search) setZone('models')
    else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) pin(row)
    else if (event.key === 'Enter') {
      if (zone === 'rail') joining ? goConnect(joining) : setZone('models')
      else if (active === MORE) setAll(true)
      else if (pick(row) || pickBare()) onClose()
    } else if (digit) {
      if (pick(digit)) onClose()
    } else return
    event.preventDefault()
    event.stopPropagation()
  }

  // One reason for the whole list is said once, over it.
  const whys = new Set(rows.map(whyOf))
  const whole = !search && view !== PINS ? (shown?.why ?? (whys.size === 1 ? [...whys][0] : !rows.length && shown?.agent ? stays(shown, shown.agent) : undefined)) : undefined
  /** An account whose agent lists no models can still be picked. */
  const bare = !rows.length && !reading && !search && !whole && shown?.agent && shown.agent !== OWN && shown.key !== current ? shown : undefined
  const pickBare = () => {
    if (!bare) return false
    onPick({ ...(bare.agent !== agent && { agent: bare.agent }), payer: 'subscription', provider: named(bare, bare.agent!), account: bare.id })
    return true
  }
  const goes = session && view !== NEXUS && !whole && agent && shown?.agent === agent && shown.key !== current ? moving?.(shown.id ?? '') : ownCloud && !session && at?.server === 'cloud' && view === NEXUS ? OWN_CLOUD : undefined
  /** Rows of several agents, or of several accounts, each say whose they are. */
  const marked = !!search || !shown?.agent
  const noKey = connect.length
    ? 'There is no provider key yet. Connect your own plan on the left, or ask an admin to add a key in Settings.'
    : 'There is no provider key yet. An admin can add one in Settings.'
  const rowId = (key: string) => `${id}-row-${key}`
  return (
    <div className="@container flex h-96 min-h-0 shrink flex-col">
      <div className="grid min-h-0 flex-1 grid-cols-[52px_minmax(0,1fr)]">
        <Rail id={id} pins={pins.length > 0} accounts={accounts} connect={connect} view={search ? '' : view} current={current} active={zone === 'rail'} spent={isSpent} hintOf={(one) => hintOf(one, isSpent(one))} onView={(key) => (show(key), setZone('models'))} onConnect={goConnect} />
        <div className="flex min-h-0 min-w-0 flex-col">
          <SearchRow
            autoFocus
            role="combobox"
            className="h-11"
            aria-expanded
            aria-controls={id}
            aria-activedescendant={zone === 'rail' ? `${id}-${view}` : active && rowId(active)}
            aria-label="Search models"
            placeholder="Search models"
            value={search}
            onKeyDown={press}
            onChange={(event) => (setSearch(event.target.value), setOn(undefined), setZone('models'))}
            trailing={main !== false && !search ? <Keys quiet caps={keyCaps('Mod+/')} /> : undefined}
          />
          {joining?.install && !search ? (
            <Install key={joining.key} agent={joining.agent} {...joining.install} />
          ) : joining && !search ? (
            <Connect key={joining.key} agent={joining.agent} plan={joining.plan} account={joining.account} onDone={() => show(current)} />
          ) : without && view === NEXUS && !search ? (
            <NeedsAccount what="models" look="plain" className="m-auto max-w-72" />
          ) : (
            <>
              {!search && <Head account={shown} budget={budgetOf(shown)} now={now} says={[whole, goes].filter(Boolean).join(' ')} />}
              <div ref={body} className="flex min-h-0 flex-1 flex-col">
                <PickerList id={id} aria-label="Models" onMouseDown={(e) => e.target !== e.currentTarget && e.preventDefault()} aria-busy={reading && rows.length === 0} resting={zone !== 'models'} className={cn('flex-1', !search && 'pt-0')}>
                  {rows.length === 0 && (reading ? <Reading /> : <div className="m-auto flex max-w-60 flex-col items-center gap-3 px-2 py-3 text-center text-sm text-pretty text-muted-foreground"><p>{search ? 'No model matches.' : (whole ?? (shown?.agent ? `${agentName(shown.agent)} chooses its own model.` : noKey))}</p>{bare && <Button size="sm" onClick={() => pickBare() && onClose()}>Use this account</Button>}</div>)}
                  {rows.map((row) => {
                    const why = whyOf(row)
                    const spent = modelSpent(row.account.limits, { id: row.model, name: row.name }, now)
                    // In a list of many accounts each row says whose it is. On Nexus, which agent runs it.
                    const whose = search || view === PINS ? (row.account.agent ? row.account.name : `Nexus · ${agentName(row.agent)}`) : row.account.key === NEXUS ? agentName(row.agent) : undefined
                    const pinned = isPinned(pins, row)
                    return (
                      <PickerRow
                        key={row.key}
                        id={rowId(row.key)}
                        data-row={row.key}
                        // The rows of one plan have one agent: its logo is over them, beside the account.
                        mark={marked ? <AgentMark of={markOfModel(row.model, row.agent)} /> : <span />}
                        label={
                          <span className="flex min-w-0 items-baseline gap-2">
                            <CutName className="max-w-full shrink-0">{row.name}</CutName>
                            {whose && <CutName className="text-xs text-muted-foreground">{whose}</CutName>}
                          </span>
                        }
                        detail={why && why !== whole ? <span className="block text-pretty whitespace-normal">{why}</span> : spent}
                        checked={inUse(row)}
                        active={row.key === active}
                        aria-disabled={!!why}
                        onPointerMove={() => (active !== row.key && setOn(row.key), zone !== 'models' && setZone('models'))}
                        onClick={() => pick(row)}
                        onDoubleClick={() => pick(row) && onClose()}
                        trailing={!!row.digit && !search && !why && <span className="w-[22px] text-center tabular-nums">{row.digit}</span>}
                        action={
                          <IconButton
                            icon={pinned ? PinOff : Pin}
                            size="sm"
                            tabIndex={-1}
                            label={pinned ? 'Unpin' : pins.length >= MOST ? LIMIT : 'Pin'}
                            shortcut={keyCaps('Mod+Enter')}
                            aria-disabled={!pinned && pins.length >= MOST}
                            className="aria-disabled:opacity-40"
                            onClick={() => pin(row)}
                          />
                        }
                      />
                    )
                  })}
                  {more && (
                    <PickerRow id={rowId(MORE)} data-row={MORE} label={<span className="pl-6.5 text-muted-foreground">Show more</span>} active={active === MORE} onPointerMove={() => active !== MORE && setOn(MORE)} onClick={() => (setAll(true), setOn(undefined))} />
                  )}
                </PickerList>
              </div>
            </>
          )}
        </div>
      </div>
      {(efforts.length > 0 || typeof speed === 'boolean') && (
        <div className="flex shrink-0 flex-col gap-2 border-t border-border px-3 pt-2.5 pb-3">
          <div className="flex h-5 items-center gap-2 text-xs text-muted-foreground">
            {efforts.length > 0 && 'Effort'}
            {typeof speed === 'boolean' && (
              <Tooltip label="Answers sooner and costs more" side="top">
                <label className="ml-auto flex items-center gap-2">
                  Fast mode
                  <Switch label="Fast mode" checked={speed} onCheckedChange={(next) => onPick({ fast: next })} />
                </label>
              </Tooltip>
            )}
          </div>
          {efforts.length > 0 && <Segmented size="sm" label="Effort" className="w-full [&>button]:min-w-0 [&>button]:flex-auto [&>button]:px-1.5" value={effort ?? ''} options={efforts} onValueChange={(value) => value !== (effort ?? '') && onPick({ effort: value })} />}
        </div>
      )}
    </div>
  )
}

function usedUp(account: Account, now: number, budget?: Budget) {
  if (budget?.spent) return budget.resets ? `Used up until ${budget.resets}` : 'Used up. Ask an admin about your budget.'
  const plan = leftOf(account.limits, now)
  return plan?.spent ? plan.text : undefined
}

/** "ana@acme.com · Claude Max", and "Used up" when a pick there would stop at once. */
const hintOf = (account: Account, spent: boolean) => [account.name, account.about, account.why ?? (spent && 'Used up')].filter(Boolean).join(' · ')

/** Whose models these are, and what is left to pay with. Without an account: the pins. */
function Head({ account, budget, now, says }: { account: Account | undefined; budget?: Budget; now: number; /** Why nothing can be picked, or what comes of a pick. */ says: string }): ReactNode {
  const about = budget ? `${budget.figure} ${budget.rest}` : account?.about
  const spent = account && usedUp(account, now, budget)
  return (
    <div className="flex shrink-0 flex-col gap-1 px-3.5 pt-2.5 pb-1.5 text-xs text-muted-foreground">
      <p className="flex min-h-5 min-w-0 flex-wrap items-center gap-x-2.5">
        <span className="flex size-4 shrink-0 items-center justify-center text-icon">{account && !account.ownKey ? <AgentMark of={account.agent ?? 'nexus'} /> : <Icon icon={account ? KeyRound : Star} />}</span>
        <CutName className="text-sm font-medium text-foreground">{account?.name ?? 'Pinned'}</CutName>
        <span className="ml-auto text-right text-pretty">
          {about ?? (isPhone() ? '' : 'Press a number to pick one')}
          {spent && <span className="text-destructive"> · {spent}</span>}
        </span>
      </p>
      {says && <p className="pl-6.5 text-pretty">{says}</p>}
    </div>
  )
}

/** A name that ends early in a narrow window says the rest of itself. One that is readable says nothing twice. */
function CutName({ children, className }: { children: string; className?: string }) {
  const name = useRef<HTMLSpanElement>(null)
  const [cut, setCut] = useState(false)
  useLayoutEffect(() => {
    const one = name.current!
    const watch = new ResizeObserver(() => one.isConnected && setCut(one.scrollWidth > one.clientWidth))
    watch.observe(one)
    return () => watch.disconnect()
  }, [children, cut])
  const text = (
    <span ref={name} className={cn('fade-end min-w-0', className)}>
      {children}
    </span>
  )
  return cut ? <Tooltip label={children}>{text}</Tooltip> : text
}

const Reading = () => (
  <div role="status" aria-label="Loading the models…" className="animate-wait flex flex-col">
    {[96, 72, 84].map((width) => (
      <span key={width} className="flex h-8 items-center gap-2.5 px-2">
        <Skeleton width={16} />
        <Skeleton width={width} />
      </span>
    ))}
  </div>
)
