import { useEffect, useRef, useState } from 'react'
import { GiveToken, TokenCommand } from '@/features/plans'
import { openSignIn } from '@/models/agents'
import { cancelPlan, connectPlan, pastePlan, sendPlanCode, takeCopiedPlan, usePlans } from '@/models/plans'
import { AgentMark, Button, Input, Spinner } from '@/ui'

interface Props {
  agent: string
  /** "ChatGPT" */
  plan: string
  /** The account of this computer to connect. Undefined: a new one. */
  account?: string
  onDone?(): void
}

/** A plan that is being connected, in the person's browser: signing in here if nobody is, then the approval for the cloud. */
export function Connect({ agent, plan, account, onDone }: Props) {
  const maker = usePlans()?.find((one) => one.agent === agent)
  const now = maker?.connecting
  const [code, setCode] = useState('')
  const connected = !!maker?.accounts.some((one) => one.connected)
  const runs = !!now && now.state !== 'failed'
  const was = useRef(runs)
  useEffect(() => {
    if (was.current && !now && connected) onDone?.()
    was.current = runs
  }, [now, runs, connected, onDone])
  const link = now?.link
  const send = () => {
    if (now && code.trim()) sendPlanCode(now.id, code.trim())
    setCode('')
  }
  return (
    <div className="m-auto flex w-full max-w-64 flex-col items-center gap-3 px-3 text-center text-sm">
      <AgentMark of={agent} size={24} />
      {runs ? (
        <>
          <p role="status" className="text-pretty text-foreground">
            {now.code ? 'Type this code on the page that opened:' : now.state === 'reading' ? 'Loading your plan…' : now.state === 'waiting' ? 'Approve it in your browser.' : `Opening ${plan}…`}
          </p>
          {now.code ? <p className="selectable font-mono text-md text-foreground">{now.code}</p> : <Spinner />}
          {now.code && <p className="text-xs text-pretty text-muted-foreground">Only approve this code if you started this sign-in yourself.</p>}
          {now.takesCode && (
            <form className="flex w-full gap-1.5" onSubmit={(event) => (event.preventDefault(), send())}>
              <Input aria-label="Code from the page" placeholder="Code from the page" autoComplete="off" value={code} onChange={(event) => setCode(event.target.value)} />
              <Button type="submit" disabled={!code.trim()}>
                Send
              </Button>
            </form>
          )}
          <div className="flex gap-1.5">
            {link && (
              <Button size="sm" onClick={() => openSignIn(link)}>
                Open the page again
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => cancelPlan(agent)}>
              Cancel
            </Button>
          </div>
        </>
      ) : (
        <>
          <p role={now ? 'alert' : undefined} className="text-pretty text-muted-foreground">
            {now?.why ?? `Use your ${plan} plan for your sessions. You sign in with ${plan}, not with Nexus.`}
          </p>
          {now?.byCopy ? (
            <>
              <div className="w-full text-left">
                <TokenCommand />
              </div>
              {pastePlan() ? <GiveToken /> : <Button onClick={takeCopiedPlan}>I copied the token</Button>}
            </>
          ) : (
            <Button onClick={() => void connectPlan(agent, { account })}>
              {now ? 'Try again' : `Connect ${plan}`}
            </Button>
          )}
        </>
      )}
    </div>
  )
}
