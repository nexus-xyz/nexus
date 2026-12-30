import { ExternalLink } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { GiveToken, PlanCode, TokenCommand } from '@/features/plans'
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
  const page = link && (
    <Button size="sm" icon={ExternalLink} onClick={() => openSignIn(link)}>
      Open page
    </Button>
  )
  const quit = (
    <Button size="sm" variant="ghost" onClick={() => cancelPlan(agent)}>
      Cancel
    </Button>
  )
  return (
    <div className="scroll-y flex min-h-0 flex-1 flex-col">
      <div className={`m-auto flex w-full shrink-0 flex-col items-center gap-3 p-3 text-center text-sm ${runs && now.code ? 'max-w-80' : 'max-w-64'}`}>
        {runs && now.code ? (
          <PlanCode key={now.code + now.id} plan={plan} code={now.code} endsAt={now.codeEndsAt} page={page} quit={quit} />
        ) : runs ? (
          <>
            <AgentMark of={agent} size={24} />
            <p role="status" className="text-pretty text-foreground">
              {now.state === 'reading' ? 'Checking your plan…' : now.state === 'waiting' ? 'Continue in your browser' : `Opening ${plan}…`}
            </p>
            <Spinner />
            <div className="flex flex-wrap justify-center gap-1.5">
              {page}
              {quit}
            </div>
          </>
        ) : (
          <>
            <AgentMark of={agent} size={24} />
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
        {runs && now.takesCode && (
          <form className="flex w-full gap-1.5" onSubmit={(event) => (event.preventDefault(), send())}>
            <Input aria-label="Code from the page" placeholder="Paste code" autoComplete="off" value={code} onChange={(event) => setCode(event.target.value)} />
            <Button type="submit" disabled={!code.trim()}>
              Send
            </Button>
          </form>
        )}
      </div>
    </div>
  )
}
