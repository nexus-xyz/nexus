import { useState } from 'react'
import { cancelPlan, connectPlan, type PlanMaker } from '@/models/plans'

/** A plan that the person connects from this view. `account`: one that is known here. */
interface Asked {
  agent: string
  account?: string
  /** It began. Before that, "nothing runs" does not mean that it is over. */
  ran?: boolean
}
export interface Connects {
  /** The maker whose approval is open, under its row. */
  agent?: string
  account?: string
  connect(maker: PlanMaker, account?: string): void
  close(): void
}

/** One approval at a time for a list of plans. It closes by itself once the plan is connected, or somebody said no. */
export function useConnecting(makers: readonly PlanMaker[] | undefined): Connects {
  const [asked, setAsked] = useState<Asked>()
  const now = asked && makers?.find(({ agent }) => agent === asked.agent)
  if (asked && now) {
    if (now.connecting && !asked.ran) setAsked({ ...asked, ran: true })
    if (!now.connecting && asked.ran) setAsked(undefined)
  }
  // One that was begun elsewhere shows here too. What went wrong elsewhere does not.
  const other = asked ? undefined : makers?.find(({ connecting }) => connecting && connecting.state !== 'failed')
  return {
    agent: asked?.agent ?? other?.agent,
    account: asked?.account,
    connect(maker, account) {
      if (asked) cancelPlan(asked.agent)
      setAsked({ agent: maker.agent, account })
      // One that never began was said why.
      void connectPlan(maker.agent, { account }).then((runs) => runs || setAsked((one) => (one?.agent === maker.agent && !one.ran ? undefined : one)))
    },
    close: () => setAsked(undefined),
  }
}
