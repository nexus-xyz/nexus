import { useQuery } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { useEffect, useState } from 'react'
import { LocalBanner } from '@/features/local-banner'
import { allLimits, readBefore } from '@/lib/limits'
import { AllowDevice, bareAgent, InstallStep, inOrder, isHere, type Manages, nameOf, openWhen, PlanRow, PlanWaiting, runsWhere, useConnecting } from '@/features/plans'
import { AskAdmin, confirm, Loaded, One, Options, Row, Section, Status, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { OWN_CLOUD } from '@shared/planLogins'
import { useCloudToo, useOwnCloud, useSignInAgain } from '@/models/cloudPlans'
import { useSignedIn } from '@/models/account'
import { changeAgent, checkAgent, lookAtAgents, namesAccounts, tellsOfAgents, useAgents } from '@/models/agents'
import { useConnection, useLocalReady } from '@/models/connection'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { disconnectPlan, type PlanAccount, type PlanMaker, usePlans } from '@/models/plans'
import { call, platform } from '@/services/platform'
import type { LocalAgent } from '@shared/contract'
import { AgentMark, Button, EmptyState } from '@/ui'
import { NexusBudget } from './NexusBudget'
import { OwnAgents } from './OwnAgents'
import { PlanDevices } from './PlanDevices'
import { SignInAgain } from './SignInAgain'
import { WebPlans } from './WebPlans'
import type { AgentChange } from '@shared/nexus-kit/protocol/types'
import type { Agent } from '@shared/rest/agents'
import { resetsOn } from '@shared/view-models'
import { optionalMillis } from '@shared/view-models/time'
import { paysLine, planLocked } from '@shared/rest/agentsWords'

/** The person's plans, and who pays for each coding agent. An agent opens on its own page. */
export function Agents() {
  const [open, setOpen] = useState<string>()
  // Back from one, its row takes the keyboard again.
  const [last, setLast] = useState<string>()
  const signedIn = !!useSignedIn()
  const local = useLocalReady()
  const access = useQuery({ queryKey: ['agents'], queryFn: () => call('agents.access'), enabled: signedIn })
  const found = useQuery({ queryKey: ['local-agents'], queryFn: () => call('local.agents'), enabled: local && platform().has.localEngine }).data
  /** Undefined: nobody knows (a browser, or the engine is not up). */
  const installed = ({ agent }: Agent) => {
    const status = statuses?.find((one) => one.agent === agent)
    return status?.checkedAt ? status.install.state !== 'missing' : found && found.some((one: LocalAgent) => one.agent === agent && one.installed)
  }
  const statuses = useAgents((s) => s.agents)
  const allowed = access.data?.plansAllowed !== false
  const one = access.data?.agents.find(({ agent }) => agent === open)
  if (one) return <Detail agent={one} plansAllowed={allowed} installed={installed(one)} back={() => (setLast(open), setOpen(undefined))} />
  return (
    <>
      {platform().has.localEngine ? <MyPlans allowed={allowed} /> : <WebPlans allowed={allowed} />}
      {signedIn && <PlanDevices />}
      <OwnAgents />
      {signedIn && (
        <Section title="Billing" anchor="who-pays">
          <Loaded query={access} what="your agents" rows={5} empty={<EmptyState title="No coding agents" description="This Nexus server offers no coding agents." />} isEmpty={({ agents }) => agents.length === 0}>
            {({ agents }) =>
              [...agents.filter((agent) => installed(agent) !== false), ...agents.filter((agent) => installed(agent) === false)].map((agent) => (
                <div key={agent.agent} data-anchor={agent.agent} ref={(row) => (agent.agent === last ? (row?.querySelector('button')?.focus(), setLast(undefined)) : undefined)}>
                  <Row lead={
                      // Its name stands under those of the plans.
                      <span className="flex w-7 shrink-0 justify-center">
                        <AgentMark of={agent.agent} size={18} />
                      </span>
                    } label={agent.name} open={() => setOpen(agent.agent)}>
                    {installed(agent) === false ? <span className="text-sm text-faint">Not installed</span> : needsKey(agent) ? <Status tone="waiting">Needs a key</Status> : <span className="text-sm text-muted-foreground">{payer(agent)}</span>}
                  </Row>
                </div>
              ))
            }
          </Loaded>
          <NexusBudget />
        </Section>
      )}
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
        <Section title="Your plans" anchor="plans" foot={off ? "Your organization doesn't allow personal plans. An owner or admin can turn them on in General." : signedIn && ownCloud ? `Your sessions on this computer run on a connected plan. ${OWN_CLOUD}` : [runsWhere(makers, signedIn), signedIn && openWhen(makers, !platform().has.localEngine)].filter(Boolean).join(' ')}>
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
              {makers ? makers.map((maker) => <PlanRow key={maker.agent} maker={maker} connects={connects} locked={off} cloudToo={signedIn && !ownCloud && cloudToo.includes(maker.agent)} manage={manage} />) : [0, 1].map((one) => <PlanWaiting key={one} limits />)}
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

/** Nexus refuses its calls until a provider's key is there. Who pays stays the person's choice. */
const needsKey = (agent: Agent) => agent.route === 'gateway' && agent.routes.some((r) => r.route === 'gateway' && !r.available)
const payerName = (r: Agent['routes'][number]) => (r.route === 'gateway' ? 'Nexus' : `Your ${r.plan || 'own'} plan`)
const payer = (agent: Agent) => {
  const route = agent.routes.find((r) => r.route === agent.route)
  return route && payerName(route)
}

const command = (text: string) => <code className="selectable break-all font-hint">{text}</code>
const CopyButton = ({ text, label }: { text: string; label?: string }) => (
  <Button size="sm" icon={Copy} aria-label={label} onClick={() => void navigator.clipboard.writeText(text).then(() => notify('Copied'), failed("Couldn't copy the command"))}>
    Copy
  </Button>
)

/** Saves who pays. An older Gateway has no way to. */
function usePays(agent: Agent) {
  const [unsupported, setUnsupported] = useState(false)
  const save = useSave(['agents'])
  const pick = (route: string) =>
    route !== agent.route &&
    void save.save(() =>
      call('agents.route', { agent: agent.agent, route: route as Agent['route'] }).catch((error: Error & { status?: number }) => {
        if (error.status === 404 || error.status === 405) setUnsupported(true)
        throw error
      }),
    )
  return { pick, status: save.status, busy: save.busy, refused: unsupported && `This Nexus server can't save billing for ${agent.name}. In a terminal, run nexus ${agent.agent} --subscription or nexus ${agent.agent} --api.` }
}

function Detail({ agent, plansAllowed, installed, back }: { agent: Agent; plansAllowed: boolean; installed?: boolean; back(): void }) {
  const gateway = useSignedIn()?.gateway
  const access = useAccess()
  const pays = usePays(agent)
  const locked = planLocked(agent, plansAllowed)
  return (
    <One from="Agents and plans" back={back} mark={<AgentMark of={agent.agent} size={28} />} title={agent.name}>
      <Section title="Billing" action={pays.status} foot={pays.refused || (agent.from === 'organization' && 'Set by your organization.')}>
        <Options
          label={`Billing for ${agent.name}`}
          value={agent.route}
          disabled={pays.busy}
          onPick={pays.pick}
          options={agent.routes.map((r) => {
            const line = paysLine({ ...agent, route: r.route })
            const off = r.route === agent.route ? '' : r.route === 'subscription' ? locked : r.available ? '' : line
            return { value: r.route, label: payerName(r), hint: r.route === 'subscription' && locked ? `Not available: ${locked}` : line, lock: off }
          })}
        />
        {needsKey(agent) && (
          <Row label="Provider key">
            {access.can('provider_keys.manage') ? (
              <Button size="sm" variant="primary" onClick={() => navigate('settings', { section: 'providers' })}>
                Add the key
              </Button>
            ) : (
              <AskAdmin message={`${agent.name} needs a provider key before Nexus can run it for us. Could you add one in Nexus, under Settings › Models › Provider keys?`} />
            )}
          </Row>
        )}
      </Section>
      <Section title="Terminal">
        {agent.install && !installed && (
          <Row label="Install" hint={command(agent.install)}>
            <CopyButton text={agent.install} label={`Copy the install command for ${agent.name}`} />
          </Row>
        )}
        <Row label="Start a session" hint={command(`nexus ${agent.agent}`)}>
          <CopyButton text={`nexus ${agent.agent}`} label={`Copy the start command for ${agent.name}`} />
        </Row>
      </Section>
      {agent.route === 'gateway' && (agent.agent === 'claude' || agent.agent === 'codex') && (
        <TerminalSetup agent={agent.agent} gateway={gateway} />
      )}
    </One>
  )
}

function TerminalSetup({ agent, gateway }: { agent: 'claude' | 'codex'; gateway?: string }) {
  const [shown, setShown] = useState(false)
  const claude = agent === 'claude'
  const origin = gateway && URL.canParse(gateway) ? new URL(gateway).origin : ''
  const steps = [
    ...(origin.startsWith('https://') && !origin.includes("'") ? [['Install Nexus with Node.js 22.6 or later', `curl -fsSL '${origin}/install.sh' | bash`]] : []),
    claude ? ['Install Claude Code', 'curl -fsSL https://claude.ai/install.sh | bash'] : ['Install Codex', 'npm install -g @openai/codex'],
    ['Sign in and approve the code in Nexus', 'nexus auth login'],
    ['Send a paid test request', claude
      ? 'nexus claude --api --model claude-haiku-5-5 -p "Reply with the single word pong"'
      : 'nexus codex --api exec -m gpt-6-luna --skip-git-repo-check "Reply with the single word pong"'],
    [`Look for ${agent} in your spending`, 'nexus spend'],
    ['Start through Nexus Gateway', `nexus ${agent} --api`],
    ['Go back to your usual settings', agent],
  ]
  return (
    <Section>
      <Row label="Set up any terminal">
        <Button size="sm" aria-expanded={shown} onClick={() => setShown(!shown)}>{shown ? 'Hide steps' : 'Show steps'}</Button>
      </Row>
      {shown && steps.map(([label, text]) => (
        <Row key={label} label={label} hint={command(text)}>
          <CopyButton text={text} label={`Copy command: ${label}`} />
        </Row>
      ))}
    </Section>
  )
}
