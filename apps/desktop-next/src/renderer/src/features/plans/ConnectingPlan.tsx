import { ExternalLink } from 'lucide-react'
import { type ReactNode, useEffect, useState } from 'react'
import { openSignIn } from '@/models/agents'
import { cancelPlan, connectPlan, type PlanMaker, sendPlanCode } from '@/models/plans'
import { Button, Input, RunDown, Spinner } from '@/ui'
import { CopyButton, GiveToken, TokenCommand } from './TokenCommand'
import { carries } from './words'

/** A code that ran out makes place for a new one, so many times. After that the person is away. */
const RENEWALS = 3

/** The approval of one plan, under its row. It ends by itself: the row then shows the account. */
export function ConnectingPlan({ maker, account, leaves, close }: { maker: PlanMaker; account?: string; /** It is over, and folds away: it keeps its last words meanwhile. */ leaves?: boolean; close(): void }) {
  const { agent, plan, connecting } = maker
  const [last, setLast] = useState(connecting)
  if (connecting && connecting !== last) setLast(connecting)
  const now = connecting ?? (leaves ? last : undefined)
  const [code, setCode] = useState('')
  const [renewed, setRenewed] = useState(0)
  /** This one was by code: only there a new try needs no new page. */
  const [byCode, setByCode] = useState(false)
  if (now?.code && !byCode) setByCode(true)
  const renews = !!now?.late && byCode && renewed < RENEWALS
  const id = now?.id
  useEffect(() => {
    if (!renews) return
    const again = () => {
      if (document.hidden) return
      document.removeEventListener('visibilitychange', again)
      void connectPlan(agent, { account, renews: true })
      setRenewed((times) => times + 1)
    }
    document.addEventListener('visibilitychange', again)
    again()
    return () => document.removeEventListener('visibilitychange', again)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once for each one that ran out
  }, [id, now?.late])

  const failed = now?.state === 'failed' && !renews
  const quit = (
    <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={() => (cancelPlan(agent), close())}>
      {failed && !now.byCopy ? 'Close' : 'Cancel'}
    </Button>
  )
  if (now?.byCopy)
    return (
      <ByHand words={now.why ?? ''}>
        <GiveToken quit={quit} />
      </ByHand>
    )
  if (failed)
    return (
      <Line words={now.why ?? "Couldn't connect. Try again."} alert>
        <Button size="sm" onClick={() => void connectPlan(agent, { account: account ?? now.account })}>
          {now.late && byCode ? 'Get a new code' : 'Try again'}
        </Button>
        {quit}
      </Line>
    )
  const link = now?.link
  const page = link && (
    <Button size="sm" icon={ExternalLink} onClick={() => openSignIn(link)}>
      Open page
    </Button>
  )
  if (now?.code && !carries(link, now.code)) return <Code key={now.code + id} plan={plan} hint={maker.asksAgain ? 'New cloud machines ask for a code like this one.' : undefined} code={now.code} endsAt={now.codeEndsAt} page={page} quit={quit} />
  const send = () => {
    if (!now || !code.trim()) return
    sendPlanCode(now.id, code.trim())
    setCode('')
  }
  return (
    <>
      <Line words={renews ? 'Getting a new code…' : now?.state === 'reading' ? 'Checking your plan…' : now?.state === 'waiting' ? 'Continue in your browser' : `Opening ${plan}…`} waits>
        {page}
        {quit}
      </Line>
      {now?.takesCode && (
        <div className="flex gap-1.5 pb-3">
          <Input
            aria-label="Code from the page"
            placeholder="Paste code"
            autoComplete="off"
            value={code}
            onChange={(event) => setCode(event.target.value)}
            onKeyDown={(event) => {
              // It belongs to this row: the view around it does not go on.
              if (event.key !== 'Enter') return
              event.preventDefault()
              send()
            }}
          />
          <Button disabled={!code.trim()} onClick={send}>
            Send
          </Button>
        </div>
      )}
    </>
  )
}

export function Line({ words, waits, alert, children }: { words: string; waits?: boolean; alert?: boolean; children?: ReactNode }) {
  return (
    <div className="flex min-h-7 flex-wrap items-center gap-1.5 pb-3">
      <p role={alert ? 'alert' : 'status'} className={alert ? 'min-w-40 flex-1 text-sm text-pretty text-destructive' : 'flex min-w-40 flex-1 items-center gap-2 text-sm text-pretty text-muted-foreground'}>
        {waits && <Spinner size={14} />}
        {words}
      </p>
      <div className="flex flex-wrap gap-1.5">{children}</div>
    </div>
  )
}

/** Nexus cannot open Claude's page here: the command to run, and one press when its token is on the clipboard. */
function ByHand({ words, children }: { words: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2 pb-3">
      <p role="status" className="text-sm text-pretty text-muted-foreground">
        {words}
      </p>
      <TokenCommand />
      {children}
    </div>
  )
}

/** A code to type on the maker's page. Big, because the person reads it from here while they look there. */
export function Code({ plan, hint, code, endsAt, page, quit }: { plan: string; hint?: string; code: string; endsAt?: string; page: ReactNode; quit: ReactNode }) {
  const [left] = useState(() => (endsAt ? Math.max(0, Date.parse(endsAt) - Date.now()) : 0))
  return (
    <div className="flex flex-col gap-2 pb-3">
      <div className="overflow-hidden rounded-control bg-sunk shadow-sunk">
        <div className="flex items-center gap-2 py-2 pr-2.5 pl-4">
          <output aria-label="Code" className="selectable flex-1 font-mono text-xl tracking-[0.18em] text-strong">
            {code}
          </output>
          <CopyButton text={code} label="Copy the code" />
        </div>
        {left > 0 && <RunDown ms={left} />}
      </div>
      <div className="[&>div]:pb-0">
        <Line words={`Type it on ${plan}'s page`} waits>
          {page}
          {quit}
        </Line>
      </div>
      <p className="text-hint text-pretty text-muted-foreground">
        {/* A low window has no room for it. */}
        {hint && <span className="[@media(max-height:760px)]:hidden">{hint} </span>}
        Only approve this code if you started this <span className="whitespace-nowrap">sign-in</span> yourself.
      </p>
    </div>
  )
}
