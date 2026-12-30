import { type ReactNode, useEffect, useState } from 'react'
import { isConnected } from '@/features/plans'
import { Corner, useJoined, useView } from '@/features/stage'
import { useSignedIn, useStanding } from '@/models/account'
import { lookAtAgents } from '@/models/agents'
import { usePlansView } from '@/models/cloudPlans'
import { useGithub } from '@/models/github'
import { usePlans } from '@/models/plans'
import { orgName, pickOrg, useOrgs, useStayPinned } from '@/models/orgs'
import { setSetupLeft, useSettings } from '@/models/settings'
import { Button, Select } from '@/ui'
import { useFinds } from './finds'
import { Github } from './Github'
import { Plans } from './Plans'
import { finish } from './StepFrame'
import { stepsNow } from './state'
import { at, owed, type Step } from './steps'
import { useAccounts } from './useWork'
import { joinedOf } from './sources'
import { Work } from './Work'

/** The first run after the first card. "Set up Nexus" in the person's menu opens it again. */
export function Onboarding({ step }: { step: Step | 'deciding' }) {
  return step === 'deciding' ? <Deciding /> : <Steps step={step} />
}

/** The place alone, for a moment. The first card comes into it, or the app opens. */
function Deciding() {
  useView(1, true)
  useJoined([])
  return null
}

function Steps({ step: saved }: { step: Step }) {
  useStanding()
  // Which plans connect in a browser comes from the server.
  usePlansView()
  const steps = stepsNow()
  const step = at(steps, saved)
  const Body = BODIES[step]
  useConnected(step)
  useFinds()
  return (
    <>
      <Body key={step} />
      <Corner>
        <Organization />
        <Button size="sm" onClick={() => (setSetupLeft(owed(steps, step, useSettings.getState().setupLeft)), finish())}>
          Set up later
        </Button>
      </Corner>
    </>
  )
}

/** What the person has connected stands around the mark, on every step. */
function useConnected(step: Step) {
  // The engine reads the agents while somebody looks.
  useEffect(() => {
    lookAtAgents()
    const again = setInterval(lookAtAgents, 60_000)
    return () => clearInterval(again)
  }, [])
  const makers = usePlans()
  // GitHub joins on its own step, where its row is, and then stays.
  const [came, setCame] = useState(step !== 'plan')
  if (!came && step !== 'plan') setCame(true)
  const github = useGithub(came)
  const has = came && (!!github.own || !!github.app.data?.repositories.length)
  // The same with the places of their work.
  const [worked, setWorked] = useState(step === 'work')
  if (!worked && step === 'work') setWorked(true)
  const { data: accounts } = useAccounts(worked)
  useJoined([...(makers ?? []).filter(isConnected).map(({ agent }) => agent), ...(has ? ['github'] : []), ...(worked && accounts ? joinedOf(accounts) : [])])
}

/** Which organization the person starts in: the browser's sign-in picked one. Nothing for somebody with one. */
function Organization() {
  const account = useSignedIn()
  const { data: orgs } = useOrgs()
  useStayPinned()
  if (!account || !orgs || orgs.length < 2) return null
  return <Select label="Organization" className="h-7! max-w-48 rounded-sm!" value={account.org ?? ''} options={orgs.map((org) => ({ value: org.id, label: orgName(org) }))} onValueChange={(org) => org !== account.org && pickOrg(org)} />
}

const BODIES: Record<Step, () => ReactNode> = { plan: Plans, github: Github, work: Work }
