import { useMemo, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { ReviewCustomAgentAnswer } from '@shared/nexus-kit/protocol/types'
import { showHidden } from '@shared/links'
import { approveOwnAgent, declineOwnAgent, reviewOwnAgent } from '@/models/ownAgentChanges'
import { useSessionRow } from '@/models/sessions'
import { Button } from '@/ui'
import { useAim } from '@/ui/aim'
import { askedAgent } from '../askedAgent'
import { useAll } from './Asked'
import { Card } from './Card'
import { Request } from './Request'

const code = (error: unknown) => (error as { code?: string } | null)?.code
const said = (error: unknown) => (error instanceof Error && error.message) || 'Something went wrong. Try again.'

/** The agent proposes a program of this computer as one of the person's own agents. A yes is to exactly what is shown. */
export function OwnAgent({ session, request, more }: { session: string; request: string; more: number }) {
  // Another look replaces the one before at the server, so nothing reads it again by itself.
  const { data, error, refetch, isFetching } = useQuery({ queryKey: ['own-agent-review', request], queryFn: () => reviewOwnAgent(request), staleTime: Infinity, gcTime: 0, retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false })
  const [sent, setSent] = useState(false)
  const [wrong, setWrong] = useState<string>()
  const busy = useRef(false)
  const act = (work: () => Promise<unknown>) => {
    if (busy.current) return
    busy.current = true
    setSent(true)
    setWrong(undefined)
    // The card goes when the server takes the request away.
    void work().catch(async (error: unknown) => {
      if (code(error) === 'review_changed') await refetch()
      busy.current = false
      setSent(false)
      setWrong(code(error) === 'review_changed' ? 'The proposal changed. Check it again before you add it.' : code(error) === 'prompt_not_open' ? 'This was already answered.' : said(error))
    })
  }
  const decline = (
    <Button disabled={sent} onClick={() => act(() => declineOwnAgent(request))}>
      Decline
    </Button>
  )
  if (!data)
    return (
      <Card title="Add an agent of your own?" more={more} error={wrong} footer={<>{decline}{error && <Button variant="primary" loading={isFetching} onClick={() => void refetch()}>Try again</Button>}</>}>
        <p role="status" className="text-sm text-muted-foreground">{error ? `Couldn't read the proposal. ${said(error)}` : 'Reading the proposal…'}</p>
      </Card>
    )
  return <Review key={data.review ?? 'none'} {...{ session, request, more, data, sent, wrong, decline }} onAdd={(review) => act(() => approveOwnAgent(review))} />
}

function Review({ session, request, more, data, sent, wrong, decline, onAdd }: { session: string; request: string; more: number; data: ReviewCustomAgentAnswer; sent: boolean; wrong?: string; decline: React.ReactNode; onAdd(review: string): void }) {
  const agent = useSessionRow(session)?.agent
  const { review, problem, proposed, warning } = data
  const input = useMemo(() => askedAgent(proposed), [proposed])
  const { region, whole, rest } = useAll(input)
  const adding = useAim(`${request} ${review}`, whole)
  return (
    <Card
      title={`Add “${showHidden(proposed.name)}” as your own agent?`}
      more={more}
      error={wrong}
      footer={
        <>
          {decline}
          {rest}
          {whole && review && (
            <Button variant="primary" disabled={sent} {...adding(() => onAdd(review))}>
              Add agent
            </Button>
          )}
        </>
      }
    >
      <p className="shrink-0 text-sm text-pretty text-muted-foreground">
        {problem ? <span className="text-warning">{problem} You can only decline it.</span> : <>It runs on this computer, outside of Nexus&apos;s control. {warning} Add it only if you know this program.</>}
      </p>
      <Request agent={agent} tool="request" input={input} region={region} />
    </Card>
  )
}
