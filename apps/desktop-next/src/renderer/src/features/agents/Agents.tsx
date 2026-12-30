import { useQuery } from '@tanstack/react-query'
import { Fragment, useEffect, useState } from 'react'
import { LocalBanner } from '@/features/local-banner'
import { allLimits, readBefore } from '@/lib/limits'
import { AllowDevice, bareAgent, InstallStep, inOrder, isHere, type Manages, nameOf, openWhen, PlanRow, PlanWaiting, runsWhere, useConnecting } from '@/features/plans'
import { confirm, Row, Section } from '@/features/settings'
import { OWN_CLOUD } from '@shared/planLogins'
import { useCloudToo, useOwnCloud, useSignInAgain } from '@/models/cloudPlans'
import { useSignedIn } from '@/models/account'
import { changeAgent, checkAgent, lookAtAgents, namesAccounts, tellsOfAgents, useAgents } from '@/models/agents'
import { useConnection } from '@/models/connection'
import { failed, notify } from '@/models/notices'
import { disconnectPlan, type PlanAccount, type PlanMaker, usePlans } from '@/models/plans'
import { call, platform } from '@/services/platform'
import { AgentMark, Button } from '@/ui'
import { NexusBudget } from './NexusBudget'
import { OwnAgents } from './OwnAgents'
import { PlanDevices } from './PlanDevices'
import { SignInAgain } from './SignInAgain'
import { WebPlans } from './WebPlans'
import type { AgentChange } from '@shared/nexus-kit/protocol/types'
import { resetsOn } from '@shared/view-models'
import { optionalMillis } from '@shared/view-models/time'

/** The person's plans, on which devices they work, and the agents they added. Which of them pays is picked with the model. */
export function Agents() {
  const signedIn = !!useSignedIn()
  const allowed = useQuery({ queryKey: ['agents'], queryFn: () => call('agents.access'), enabled: signedIn }).data?.plansAllowed !== false
  return (
    <>
      {platform().has.localEngine ? <MyPlans allowed={allowed} /> : <WebPlans allowed={allowed} />}
      {signedIn && <PlanDevices />}
      <OwnAgents />
      {signedIn && <TerminalSetup />}
      {signedIn && <NexusBudget />}
    </>
  )
}

/** The person's own subscriptions, with every account of them. */
function MyPlans({ allowed }: { allowed: boolean }) {
  const signedIn = !!useSignedIn()
  const plans = usePlans()
  const cloudToo = useCloudToo((s) => s.agents)
  const makers = plans && inOrder(plans)
  const connects = useConnecting(makers)
  const signInAgain = useSignInAgain()
  const ownCloud = useOwnCloud()
  const cloud = signedIn && !signInAgain && !ownCloud
  const engine = useConnection((s) => s.state)
  const statuses = useAgents((s) => s.agents)
  /** Those that run on no plan of their own. */
  const bare = statuses?.filter(({ plan }) => !plan)
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    lookAtAgents()
    const again = setInterval(() => (lookAtAgents(), setNow(Date.now())), 60_000)
    return () => clearInterval(again)
  }, [])
  // A program that never answers leaves no list to wait for.
  const [slow, setSlow] = useState(false)
  const waits = !makers
  useEffect(() => {
    if (!waits || slow) return
    const timer = setTimeout(() => setSlow(true), 15_000)
    return () => clearTimeout(timer)
  }, [waits, slow])
  const off = !allowed || !!makers?.some(({ forbidden }) => forbidden)
  const accountOf = (maker: PlanMaker, account: PlanAccount) => (isHere(account) ? statuses?.find(({ agent }) => agent === maker.agent) : undefined)
  const manage: Manages = {
    left: (maker, account) => {
      const status = accountOf(maker, account)
      const own = status?.accounts?.find(({ id }) => id === account.id)
      const limits = allLimits(own?.limits, now)
      const state = !own ? undefined : own.problem ? 'failed' : limits.length ? undefined : status?.checking && !own.limitsAt ? 'reads' : 'none'
      return { limits, read: readBefore(own?.limitsAt ?? undefined, now), state, again: () => checkAgent(maker.agent) }
    },
    disconnect: !signedIn ? undefined : (maker, account) =>
      confirm({
        title: `Disconnect ${nameOf(maker, account)}?`,
        body: `Your cloud sessions can't use this ${maker.plan} plan until you connect it again.${isHere(account) ? ' Sessions on this computer still can.' : ''}`,
        action: 'Disconnect',
        danger: true,
        run: () => disconnectPlan(maker.agent, account.id),
      }),
    signOut: (maker, account) =>
      accountOf(maker, account)?.can?.includes('signOut')
        ? () =>
            confirm({
              title: `Sign ${nameOf(maker, account)} out on this computer?`,
              // The agent's own sign-in is the one of its terminal program too.
              body: `${account.id === '' ? `${maker.name} in a terminal is signed out too. ` : ''}${signedIn && account.connected ? 'Your cloud sessions stop using it too.' : 'Sessions here stop using it.'}`,
              action: 'Sign out',
              danger: true,
              run: async () => {
                if (signedIn && account.connected) await disconnectPlan(maker.agent, account.id)
                await changeAgent(maker.agent, { kind: 'signOut', account: account.id })
              },
            })
        : undefined,
    switches: ({ agent }) => {
      const status = statuses?.find((one) => one.agent === agent)
      if (status?.switchesAccounts == null || !status.can?.includes('switchAccounts')) return undefined
      const change = (what: AgentChange) => void changeAgent(agent, what).catch(failed("Couldn't change it"))
      return {
        on: status.switchesAccounts,
        keepsPicked: namesAccounts(),
        set: (on) => change({ kind: 'switchAccounts', on }),
        skipped: (account) => !!status.accounts?.find(({ id }) => id === account.id)?.skipped,
        skip: (account, skip) => change({ kind: 'skipAccount', account: account.id, skip }),
      }
    },
    resets: (maker, account) => {
      const status = accountOf(maker, account)
      const resets = status?.accounts?.find(({ id }) => id === account.id)?.resets
      if (!resets?.available || !status?.can?.includes('useReset')) return undefined
      const until = optionalMillis(resets.expiresAt)
      return {
        text: resets.available === 1 ? '1 reset' : `${resets.available} resets`,
        use: () =>
          confirm({
            title: `Use a reset for ${nameOf(maker, account)}?`,
            body: `It clears this account's ${maker.name} limits now and can't be undone. ${resets.available === 1 ? 'It is the only one.' : `You have ${resets.available}.`}${until && until > now ? ` ${resets.available === 1 ? 'It' : 'The first'} expires ${resetsOn(until, now)}.` : ''}`,
            action: 'Use reset',
            run: () => changeAgent(maker.agent, { kind: 'useReset', account: account.id }),
          }),
      }
    },
  }
  const up = engine === 'starting' || (engine === 'ready' && tellsOfAgents())
  return (
    <>
      <div className="mb-5 empty:hidden">
        <LocalBanner />
      </div>
      {up && (
        <Section title="Your plans" anchor="plans" foot={off ? "Your organization doesn't allow personal plans. An owner or admin can turn them on in General." : signedIn && ownCloud ? `Your sessions on this computer run on a connected plan. ${OWN_CLOUD}` : [runsWhere(makers, cloud), cloud && openWhen(makers, !platform().has.localEngine)].filter(Boolean).join(' ')}>
          {signInAgain && <SignInAgain />}
          <Allow />
          {waits && slow ? (
            <Row label="Couldn't load your plans" hint="Your coding agents didn't answer.">
              <Button size="sm" onClick={() => (setSlow(false), lookAtAgents())}>
                Try again
              </Button>
            </Row>
          ) : (
            <ul aria-label="Your plans" className="divide-y divide-border">
              {makers ? makers.map((maker) => <PlanRow key={maker.agent} maker={maker} connects={connects} locked={off} cloudToo={cloud && cloudToo.includes(maker.agent)} manage={manage} />) : [0, 1].map((one) => <PlanWaiting key={one} limits />)}
            </ul>
          )}
        </Section>
      )}
      {up && !!bare?.length && (
        <Section title="Other agents" anchor="other-agents">
          {bare.map((status) => {
            const { line, wrong, next } = bareAgent(status)
            return (
              <Row
                key={status.agent}
                lead={
                  <span className="flex w-7 shrink-0 justify-center">
                    <AgentMark of={status.agent} size={18} />
                  </span>
                }
                label={status.name}
                hint={wrong ? <span className="text-warning">{line}</span> : line}
              >
                {next?.kind === 'install' && <InstallStep name={status.name} command={next.command} />}
              </Row>
            )
          })}
        </Section>
      )}
    </>
  )
}

const Allow = () => (
  <AllowDevice>
    {({ label, hint }, button) => (
      <Row label={label} hint={hint}>
        {button}
      </Row>
    )}
  </AllowDevice>
)

function TerminalSetup() {
  const [agent, setAgent] = useState<'claude' | 'codex'>()
  const gateway = useSignedIn()?.gateway
  return (
    <Section title="Set up any terminal" anchor="terminal" foot="The test request goes through Nexus and may cost money.">
      {(['claude', 'codex'] as const).map((id) => (
        <Fragment key={id}>
          <Row label={id === 'claude' ? 'Claude Code' : 'Codex'} lead={<AgentMark of={id} />}>
            <Button size="sm" aria-expanded={agent === id} onClick={() => setAgent(agent === id ? undefined : id)}>
              {agent === id ? 'Hide steps' : 'Show steps'}
            </Button>
          </Row>
          {agent === id && <Commands agent={id} gateway={gateway} />}
        </Fragment>
      ))}
    </Section>
  )
}

function Commands({ agent, gateway }: { agent: 'claude' | 'codex'; gateway?: string }) {
  const claude = agent === 'claude'
  const origin = gateway && URL.canParse(gateway) ? new URL(gateway).origin : ''
  const steps: [string, string][] = [
    claude ? ['Install Claude Code', 'curl -fsSL https://claude.ai/install.sh | bash'] : ['Install Codex', 'npm install -g @openai/codex'],
    ['Sign in and approve the code in Nexus', 'nexus auth login'],
    ['Send a paid test request', claude
      ? 'nexus claude --api --model claude-haiku-5-5 -p "Reply with the single word pong"'
      : 'nexus codex --api exec -m gpt-6-luna --skip-git-repo-check "Reply with the single word pong"'],
    [`Look for ${agent} in your spending`, 'nexus spend'],
    ['Start through Nexus', `nexus ${agent} --api`],
    ['Go back to your usual settings', agent],
  ]
  if (origin.startsWith('https://') && !origin.includes("'")) steps.unshift(['Install Nexus with Node.js 22.6 or later', `curl -fsSL '${origin}/install.sh' | bash`])
  return steps.map(([label, text]) => (
    <Row key={label} nested label={label} hint={<code className="selectable break-words font-hint">{text}</code>}>
      <Button size="sm" aria-label={`Copy command: ${label}`} onClick={() => void navigator.clipboard.writeText(text).then(() => notify('Copied'), failed("Couldn't copy the command"))}>
        Copy
      </Button>
    </Row>
  ))
}
