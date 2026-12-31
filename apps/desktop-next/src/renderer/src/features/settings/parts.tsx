import { type ComponentProps, type InputHTMLAttributes, type ReactNode, useId, useState } from 'react'
import { useQueryClient, type QueryKey, type UseQueryResult } from '@tanstack/react-query'
import { ArrowUpRight, ChevronLeft, ChevronRight, Info, Lock } from 'lucide-react'
import { cn } from '@/lib/cn'
import { notify } from '@/models/notices'
import { useNavigation } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { site } from '@/services/site'
import { Button, Chevron, Collapse, EmptyState, Icon, type IconType, SearchField, Skeleton, Spinner, useLate } from '@/ui'
import { SHARED, useFailure } from './failure'

// The parts every settings page and every page like it is made of, so they all look the same.

// 14 px names over 12 px hints, rows of 48 and more, a rule as wide as what stands in the card. A name carries its
// setting: a hint is for where a person would choose wrong without it (docs/CONTRIBUTING.md, "A page of settings").

/** The name over a card. Quieter than the names in the card, as the groups in the list of settings are. */
export const CardTitle = ({ className, children }: { className?: string; children: ReactNode }) => <h3 className={cn('text-sm font-medium text-muted-foreground', className)}>{children}</h3>

/** A card of rows. Its name stands over it, `hint` under the name, `foot` under the card. */
export function Section({ title, hint, foot, action, anchor, children }: { title?: string; hint?: ReactNode; foot?: ReactNode; action?: ReactNode; anchor?: string; children: ReactNode }) {
  return (
    // A card with nothing but failures that are said elsewhere on the page is left out.
    <section aria-label={title} data-anchor={anchor} className={cn('mb-5 rounded-md [&:has(>[data-card]>[data-said]):not(:has(>[data-card]>:not([data-said])))]:hidden', title && 'not-first:mt-8')}>
      {(title || action) && (
        // Without a title or a button there is only "Saved", which shows in the gap over the card.
        <div className={cn('mb-2.5 flex gap-3', title && 'flex-wrap gap-y-2', hint ? 'items-end' : 'min-h-5 items-center', !title && 'not-has-[button]:mb-0 not-has-[button]:h-0 not-has-[button]:min-h-0 not-has-[button]:items-end')}>
          <div className={cn('flex-1', title ? 'min-w-40' : 'min-w-0')}>
            {title && <CardTitle>{title}</CardTitle>}
            {hint && <p className="mt-0.5 text-hint text-faint">{hint}</p>}
          </div>
          {title && action ? <div className="ml-auto flex max-w-full flex-wrap items-center justify-end gap-2">{action}</div> : action}
        </div>
      )}
      <div data-card className={cn(card, 'empty:hidden')}>
        {children}
      </div>
      {foot && <p className="mt-2 px-4 text-hint text-pretty text-muted-foreground">{foot}</p>}
    </section>
  )
}

const card = 'divide-y divide-border rounded-md bg-card px-4 ring-1 ring-ring-panel shadow-sm'

/** The search over what a page lists. `lead` stands before it, `trailing` beside it: what else narrows the list. */
export const PageSearch = ({ label, lead, trailing, wrap, ...rest }: { label: string; lead?: ReactNode; trailing?: ReactNode; /** In a narrow place, or only on a phone, `trailing` goes under it. */ wrap?: boolean | 'phone' } & InputHTMLAttributes<HTMLInputElement>) => (
  <div className={cn('mb-5 flex items-center gap-2', wrap === 'phone' ? 'phone:flex-col phone:items-stretch phone:*:flex-none' : wrap && '@max-2xl:flex-col @max-2xl:items-stretch @max-2xl:*:flex-none')}>
    {lead}
    <SearchField aria-label={label} placeholder={label} className="min-w-0 flex-1" {...rest} />
    {trailing}
  </div>
)

/** Rows that stand for the ones to come: in the card they come into, or as a card. What follows on the page waits with
 * them, since how tall the answer is moves it. */
export function Waiting({ what, rows = 3 }: { what?: string; rows?: number }) {
  return (
    <div role="status" aria-label={what ? `Loading ${what}` : 'Loading'} className="animate-wait divide-y [&~*]:invisible divide-border rounded-md px-4 ring-1 ring-ring-panel [[data-card]>&]:px-0 [[data-card]>&]:ring-0">
      {Array.from({ length: rows }, (_, at) => (
        <div key={at} className="flex min-h-12 items-center justify-between gap-6">
          <Skeleton width={['34%', '46%', '28%'][at % 3]} />
          <Skeleton width={56} />
        </div>
      ))}
    </div>
  )
}

/** A line over a page that says what it is for. */
export const Lead = ({ children }: { children: ReactNode }) => <p className="mb-5 text-base text-pretty text-faint [&+section]:mt-7!">{children}</p>

/** A note under or between sections. */
export const Note = ({ children, tone }: { children: ReactNode; tone?: 'warning' | 'danger' }) => (
  <div className={cn('mb-5 flex gap-2.5 rounded-md bg-hover p-3 text-sm', tone === 'danger' ? 'text-destructive' : tone === 'warning' ? 'text-warning' : 'text-muted-foreground')}>
    <Icon icon={Info} size={15} className="mt-px shrink-0" />
    <div className="min-w-0 flex-1">{children}</div>
  </div>
)

/** One thing of a page's list, open: a way back, then its name as the title. The page's own title and tabs step aside. */
export const One = ({ from, back, mark, title, hint, action, children }: { from: string; back?(): void; mark?: ReactNode; title?: string; hint?: ReactNode; action?: ReactNode; children: ReactNode }) => (
  <div data-one>
    {back && (
      <Button variant="ghost" size="sm" icon={ChevronLeft} className="-mt-2 mb-3 -ml-2 text-muted-foreground hover:text-foreground" onClick={back}>
        {from}
      </Button>
    )}
    {title && (
      <div className="mb-5 flex flex-wrap items-center gap-x-3 gap-y-3">
        {mark}
        <div className="min-w-60 flex-1">
          <h2 className="text-lg font-semibold break-words text-foreground">{title}</h2>
          {hint && <p className="mt-0.5 text-sm text-pretty break-words text-muted-foreground">{hint}</p>}
        </div>
        {action && <div className="flex shrink-0 items-center gap-2">{action}</div>}
      </div>
    )}
    {children}
  </div>
)

export interface RowProps {
  label: ReactNode
  hint?: ReactNode
  /** Why it cannot be changed. True: the page says it once, for all of them. */
  lock?: string | boolean
  anchor?: string
  lead?: ReactNode
  /** A mark in a tile before the name: of a row that goes somewhere. */
  icon?: IconType
  /** Under the row above, which it is a part of. */
  nested?: boolean
  /** The whole row is a button named `label`. */
  open?(): void
  /** `open` goes to the browser, and in a browser on the website to a new tab. */
  away?: boolean
  /** In a narrow `@container` the controls take a line of their own, which starts under the name. It needs a `lead` of 32 px. */
  below?: boolean
  /** In a narrow `@container` what stands on the right is on the name's line, not in the middle. */
  level?: boolean
  children?: ReactNode
}

/** One setting: its name, what it does, and its control on the right. */
export function Row({ label, hint, lock, anchor, lead, icon, nested, open, away, below, level, children }: RowProps) {
  return (
    <div
      data-anchor={anchor}
      className={cn(
        'group/setting relative flex min-h-12 flex-wrap items-center gap-x-4 gap-y-2 py-2.5',
        nested && 'pl-7',
        open && 'before:transition-state isolate before:absolute before:inset-y-0 before:-inset-x-4 before:-z-1 first:before:rounded-t-md last:before:rounded-b-md hover:before:bg-hover',
      )}
    >
      {lead}
      {icon && (
        <span className="flex size-7 shrink-0 items-center justify-center rounded-sm bg-hover text-icon">
          <Icon icon={icon} size={15} />
        </span>
      )}
      <div className="min-w-40 flex-1">
        <div className="text-base leading-5 break-words text-foreground">
          {open ? (
            <button type="button" className="text-left outline-none after:absolute after:inset-y-0 after:-inset-x-4 after:rounded-md focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset" onClick={open}>
              {label}
            </button>
          ) : (
            label
          )}
        </div>
        {hint && <div className="mt-0.5 text-hint text-pretty break-words text-muted-foreground">{hint}</div>}
        {typeof lock === 'string' && lock && (
          <div className="mt-0.5 flex items-center gap-1 text-xs text-muted-foreground">
            <Icon icon={Lock} size={12} />
            {lock}
          </div>
        )}
      </div>
      {/* One height for what stands in a row: the small button's. On a line of its own it stays at the right. */}
      <fieldset
        disabled={!!lock}
        className={cn(
          'ml-auto flex min-w-0 max-w-full shrink-0 flex-wrap items-center justify-end gap-2 disabled:opacity-60 disabled:[&_:disabled]:opacity-100 [&_[role=combobox]]:h-7 [&_[role=combobox]]:rounded-sm [&_input:not([type=range])]:h-7 [&_input]:rounded-sm phone:[&_[role=combobox]]:h-11 phone:[&_input:not([type=range])]:h-11',
          // On a phone a long field takes the line, and its button stands after it.
          'phone:has-[[data-long]]:w-full phone:[&_[data-long]]:w-auto! phone:[&_[data-long]]:min-w-0 phone:[&_[data-long]]:order-[-10000] phone:[&_[data-long]]:flex-1',
          below && '@max-lg:basis-full @max-lg:pl-12',
          level && '@max-lg:self-start',
          // A control of a row that opens stands over that button, and the rest of the row is still the button.
          open && 'pointer-events-none relative [&_button]:pointer-events-auto',
        )}
      >
        {children}
        {open && away && <span className="text-xs text-muted-foreground">{site ? 'Website' : 'Browser'}</span>}
        {open && <Icon icon={away ? ArrowUpRight : ChevronRight} size={15} className="text-faint" />}
      </fieldset>
    </div>
  )
}

/** A block of a card that is no row: its name, and under it what it is chosen from. */
export const Block = ({ label, hint, anchor, action, children }: { label: string; hint?: ReactNode; anchor?: string; action?: ReactNode; children: ReactNode }) => (
  <div data-anchor={anchor} className="py-3.5">
    <div className="mb-2.5 flex items-center gap-4">
      <div className="min-w-0 flex-1">
        <div className="text-base leading-5 text-foreground">{label}</div>
        {hint && <div className="mt-0.5 text-hint text-pretty text-muted-foreground">{hint}</div>}
      </div>
      {action}
    </div>
    {children}
  </div>
)

/** The number that a page of money is about, first and large. */
export const Figure = ({ label, value, of, children }: { label?: string; value: string; of?: ReactNode; children?: ReactNode }) => (
  <div className="flex flex-col gap-1.5 py-5">
    {label && <span className="text-sm text-muted-foreground">{label}</span>}
    <span className="font-mono text-figure tracking-[-0.02em] break-all text-foreground tabular-nums">
      {value}
      <span className="ml-1.5 text-[0.5em] tracking-normal text-faint">USD</span>
    </span>
    {of && <span className="text-sm text-muted-foreground">{of}</span>}
    {children}
  </div>
)

/** The settings that few people need, behind one row at the end of a page. A link to one of them (`holds`) opens it. */
export function More({ holds, children }: { holds: readonly string[]; children: ReactNode }) {
  const row = useNavigation((s) => (s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined))
  const [open, setOpen] = useState(false)
  const [asked, setAsked] = useState<string>()
  if (row !== asked) {
    setAsked(row)
    if (row && holds.includes(row)) setOpen(true)
  }
  return (
    <section aria-label="More options" className="mb-5">
      <Button variant="ghost" size="sm" aria-expanded={open} className="-ml-2 text-muted-foreground hover:text-foreground" onClick={() => setOpen(!open)}>
        More options
        <Chevron open={open} />
      </Button>
      <Collapse open={open} className="p-px pt-2.5">
        <div data-card className={card}>
          {children}
        </div>
      </Collapse>
    </section>
  )
}

export interface Option<V extends string> {
  value: V
  label: ReactNode
  hint?: ReactNode
  /** Why it cannot be picked. */
  lock?: string
}
/** One of a few that each need a line of their own. Rows of a card. */
export function Options<V extends string>({ label, value, options, disabled, locked, onPick }: { label: string; value: V; options: readonly Option<V>[]; disabled?: boolean; locked?: boolean; onPick(value: V): void }) {
  const name = useId()
  return (
    <fieldset aria-label={label} disabled={disabled || locked} className="divide-y divide-border">
      {options.map((one) => {
        const picked = one.value === value
        const dim = (locked || one.lock) && 'opacity-60'
        return (
          <label key={one.value} className="flex min-h-12 items-start gap-3 py-3">
            <input type="radio" name={name} value={one.value} checked={picked} disabled={!!one.lock} onChange={() => onPick(one.value)} className="peer sr-only" />
            <span aria-hidden className={cn('transition-state mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full ring-1 ring-inset peer-focus-visible:ring-2 peer-focus-visible:ring-focus', dim, picked ? 'bg-primary ring-transparent' : 'ring-track')}>
              {picked && <span className="size-1.5 rounded-full bg-primary-foreground" />}
            </span>
            <span className="min-w-0 flex-1">
              <span className={cn('block text-base leading-5 text-foreground', dim)}>{one.label}</span>
              {(one.lock || one.hint) && <span className="mt-0.5 block text-hint text-pretty text-muted-foreground">{one.lock || one.hint}</span>}
            </span>
          </label>
        )
      })}
    </fieldset>
  )
}

const DOTS = { good: 'bg-success', waiting: 'bg-waiting', bad: 'bg-failed', quiet: 'bg-icon' }
/** How a thing is, in a row: a dot and a word. */
export const Status = ({ tone = 'quiet', children }: { tone?: keyof typeof DOTS; children: ReactNode }) => (
  <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
    <span aria-hidden className={cn('size-[7px] shrink-0 rounded-full', DOTS[tone])} />
    {children}
  </span>
)

/** Saves what was typed in a row. Here only once something changed, and before the field, which stays where it is. */
export const SaveButton = ({ changed, ...rest }: { changed: boolean } & ComponentProps<typeof Button>) =>
  changed && (
    <Button size="sm" className="order-first animate-fade" {...rest}>
      Save
    </Button>
  )

/** A label above a control, inside a section. */
export function FormRow({ label, hint, error, children }: { label: string; hint?: string; error?: string; children: (id: string) => ReactNode }) {
  const id = useId()
  return (
    <div className="flex flex-col gap-1.5 py-3">
      <label htmlFor={id} className="text-sm font-medium text-foreground">
        {label}
      </label>
      {children(id)}
      {hint && <div className="text-xs text-muted-foreground">{hint}</div>}
      {error && (
        <div role="alert" className="text-xs text-destructive">
          {error}
        </div>
      )}
    </div>
  )
}

/** A row whose button takes something away. It asks first. */
export function DangerRow({ label, hint, lock, action, confirm: ask }: { label: ReactNode; hint?: ReactNode; lock?: string | boolean; action: string; confirm: Omit<Ask, 'action' | 'danger'> }) {
  return (
    <Row label={label} hint={hint} lock={lock}>
      <Button size="sm" onClick={() => confirm({ ...ask, action, danger: true })}>
        {action}
      </Button>
    </Row>
  )
}

export interface Ask {
  title: string
  body?: string
  action: string
  danger?: boolean
  /** Gateway's refusal shows in the dialog, which stays open. */
  run(): Promise<unknown>
  /** A second way to go on, beside the first. */
  other?: { label: string; run(): Promise<unknown> }
  /** What leaves it as it is says, instead of "Cancel". */
  cancel?: string
}
/** Asks before a change of money, of who may do what, or one that cannot be undone. */
export const confirm = (ask: Ask) => openOverlay('confirm', { ask })

export interface Column<T> {
  head: string
  cell(row: T): ReactNode
  /** Right aligned, for numbers. */
  end?: boolean
  grow?: boolean
  /** The column is left out in a narrow table. `very`: of a table with many, already in a middling one. */
  wide?: boolean | 'very'
  /** Under the column, in the line of the sum. */
  foot?: ReactNode
}

/**
 * Rows of things with more than one fact each. It scrolls sideways when its place is narrower than its columns.
 * `figures`: a table of money and counts, as the receipts of Billing are: its heads and its numbers are in figures.
 */
export function Table<T>({ label, figures, columns, rows, rowKey, empty }: { label: string; figures?: boolean; columns: Column<T>[]; rows: readonly T[]; rowKey(row: T): string; empty: string }) {
  if (rows.length === 0) return <div className="py-6 text-center text-sm text-muted-foreground">{empty}</div>
  return (
    <div className="@container -mx-4 overflow-x-auto px-4">
      <table aria-label={label} className="selectable w-full text-left text-sm">
        <thead>
          <tr className={cn('text-xs text-faint', figures && 'border-b border-border font-mono tracking-[0.06em] uppercase')}>
            {columns.map((column) => (
              <th key={column.head} className={cn('py-2 pr-3 font-normal whitespace-nowrap last:pr-0', column.end && 'text-right', column.grow && 'min-w-40 @max-xl:min-w-28', column.wide && (column.wide === 'very' ? '@max-3xl:hidden' : '@max-xl:hidden'))}>
                {column.head}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-border">
          {rows.map((row) => (
            <tr key={rowKey(row)}>
              {columns.map((column) => (
                <td key={column.head} className={cn('py-2 pr-3 align-middle last:pr-0', column.end && cn('text-right tabular-nums', figures && 'font-mono'), column.grow ? 'w-full max-w-0 min-w-40 text-foreground [overflow-wrap:anywhere] @max-xl:min-w-28' : 'whitespace-nowrap text-secondary', column.wide && (column.wide === 'very' ? '@max-3xl:hidden' : '@max-xl:hidden'))}>
                  {column.cell(row)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
        {columns.some((column) => column.foot !== undefined) && (
          <tfoot>
            <tr className="border-t border-border font-medium text-foreground">
              {columns.map((column) => (
                <td key={column.head} className={cn('py-2 pr-3 whitespace-nowrap last:pr-0', column.end && cn('text-right tabular-nums', figures && 'font-mono'), column.wide && (column.wide === 'very' ? '@max-3xl:hidden' : '@max-xl:hidden'))}>
                  {column.foot}
                </td>
              ))}
            </tr>
          </tfoot>
        )}
      </table>
    </div>
  )
}

/** A query's loading, failed and empty states, then its data. */
export function Loaded<T>({ query, what, rows, empty, isEmpty, children }: { query: UseQueryResult<T>; what: string; /** About how many come. */ rows?: number; empty?: ReactNode; isEmpty?(data: T): boolean; children: (data: T) => ReactNode }) {
  const late = useLate(query.data !== undefined)
  const failure = useFailure(query.data === undefined && query.isError ? query.error.message : undefined, () => query.refetch())
  if (query.data === undefined) {
    if (query.isError)
      return failure.said ? (
        <span hidden data-said />
      ) : (
        <div role="alert">
          <EmptyState
            title={failure.shared ? SHARED : `Couldn't load ${what}`}
            description={query.error.message}
            action={
              <Button size="sm" loading={query.isFetching} onClick={failure.retryAll}>
                Try again
              </Button>
            }
          />
        </div>
      )
    return <Waiting what={what} rows={rows} />
  }
  // A card with a title keeps its distance from what stands over it, in here too.
  return <div className={cn('divide-border not-first:has-[>section:first-child>div>div>h3]:mt-8 [[data-card]>&]:divide-y', late && 'animate-fade')}>{empty && isEmpty?.(query.data) ? empty : children(query.data)}</div>
}

/** A change that shows "Saving…", "Saved" or Gateway's refusal beside its control, then reads `keys` again. */
export function useSave(...keys: QueryKey[]) {
  const client = useQueryClient()
  const [state, setState] = useState<{ busy?: boolean; saved?: boolean; error?: string }>({})
  const save = async (change: () => Promise<unknown>, done?: string) => {
    setState({ busy: true })
    const read = () => Promise.all(keys.map((queryKey) => client.invalidateQueries({ queryKey })))
    try {
      await change()
      // Until the new value is read, the old one is on the page, and Save would show once more.
      await read()
      setState({ saved: true })
      if (done) notify(done, { tone: 'success' })
      setTimeout(() => setState((now) => (now.saved ? {} : now)), 2000)
      return true
    } catch (error) {
      setState({ error: (error as Error).message })
      await read()
      return false
    }
  }
  const status = (
    <span role="status" className={cn('text-sm', state.error ? 'max-w-80 text-destructive' : 'text-muted-foreground')}>
      {state.busy ? <Spinner size={14} /> : state.saved ? 'Saved' : state.error ? `Not saved. ${state.error}` : ''}
    </span>
  )
  return { save, status, busy: !!state.busy, error: state.error }
}
