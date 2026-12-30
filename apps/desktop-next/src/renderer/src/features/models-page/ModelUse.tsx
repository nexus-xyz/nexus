import { useQuery } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { Bars, everyDay, Facts } from '@/features/org'
import { Note, One, Row, Section, Waiting } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import type { Agent, Model } from '@shared/rest/policy'
import { maker, price, tokens } from './format'

const DAY = 86_400_000
const money = (usd: number) => `$${usd.toFixed(usd > 0 && usd < 0.01 ? 4 : 2)}`
/** The latest calls that the people are counted from. */
const LATEST = 200

/** One model: what it cost in the last 30 days, who used it and who may. */
export function ModelUse({ model }: { model: Model }) {
  const access = useAccess()
  const admin = access.can('spend.read_all')
  const to = new Date().toISOString().slice(0, 10)
  const from = new Date(Date.parse(to) - 29 * DAY).toISOString().slice(0, 10)
  return (
    <One from="Catalog" back={() => navigate('settings', { section: 'models' })} title={model.name} hint={maker(model.provider)}>
      <Section>
        <Row label={`${price(model.inputUsd)} in, ${price(model.outputUsd)} out`} hint={`Per million tokens · ${tokens(model.context)} tokens of context`}>
          {!model.comingSoon && <Badge tone={model.allowed ? undefined : 'warning'}>{model.allowed ? 'Allowed for you' : 'Blocked for you'}</Badge>}
          <Button size="sm" icon={Copy} onClick={() => void navigator.clipboard.writeText(model.id).then(() => notify('Copied'))}>
            Copy model ID
          </Button>
        </Row>
      </Section>
      {!model.comingSoon && (
        <>
          <Spent model={model} from={from} to={to} admin={admin} />
          {admin && <People model={model} from={from} to={to} />}
          <WhoCanUse model={model} />
        </>
      )}
    </One>
  )
}

function Spent({ model, from, to, admin }: { model: Model; from: string; to: string; admin: boolean }) {
  const report = useQuery({ queryKey: ['usage', 'model', from, to], queryFn: () => call('usage.report', { from, to, groupBy: 'model' }), retry: false })
  const mine = report.data?.groups.find((group) => group.key === model.id)
  const days = report.data && everyDay(from, to, report.data.days.map((d) => ({ date: d.date, spentUsd: d.by?.[model.id] ?? 0 })))
  return (
    <Section title={admin ? 'Spend, last 30 days' : 'Your spend, last 30 days'}>
      {report.isError ? (
        <p className="py-3 text-sm text-muted-foreground">Spend is unavailable.</p>
      ) : !days ? (
        <Waiting what="spend" />
      ) : (
        <>
          <div className="py-3">
            <Bars days={days} say={money} none="No calls in the last 30 days." />
          </div>
          {mine && <Facts facts={[['Spent', money(mine.spentUsd)], ['Calls', mine.calls.toLocaleString()], ['Share of spend', `${Math.round(mine.share * 100)}%`]]} />}
        </>
      )}
    </Section>
  )
}

function People({ model, from, to }: { model: Model; from: string; to: string }) {
  const calls = useQuery({ queryKey: ['usage', 'model-calls', model.id, from, to], queryFn: () => call('usage.calls', { model: model.id, from, to, limit: LATEST }), retry: false })
  const budgets = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets'), retry: false })
  if (!calls.data) return null
  const sums = new Map<string, { usd: number; calls: number }>()
  for (const one of calls.data.calls) {
    if (!one.userId || one.status === 'released') continue
    const sum = sums.get(one.userId) ?? { usd: 0, calls: 0 }
    sums.set(one.userId, { usd: sum.usd + (Number(one.costUsd) || 0), calls: sum.calls + 1 })
  }
  const top = [...sums].sort((a, b) => b[1].usd - a[1].usd || b[1].calls - a[1].calls).slice(0, 5)
  if (!top.length) return null
  const nameOf = (userId: string) => {
    if (!budgets.data) return budgets.isError ? 'Name unavailable' : 'Loading name…'
    return budgets.data.people.find((p) => p.userId === userId)?.name || 'Someone who left'
  }
  return (
    <Section title="Top people" hint={calls.data.nextCursor ? `From the latest ${LATEST} calls.` : undefined}>
      {top.map(([userId, sum]) => (
        <Row key={userId} label={nameOf(userId)} hint={`${sum.calls} ${sum.calls === 1 ? 'call' : 'calls'}`}>
          <span className="text-sm text-secondary tabular-nums">{money(sum.usd)}</span>
        </Row>
      ))}
    </Section>
  )
}

/** The agent that speaks the model's own format: the others never run it. */
const agentOf = (model: Model): Agent | undefined => (model.surfaces.includes('anthropic_messages') ? 'claude' : model.surfaces.includes('openai_responses') ? 'codex' : undefined)

function WhoCanUse({ model }: { model: Model }) {
  const access = useAccess()
  const agent = agentOf(model)
  const who = useQuery({
    queryKey: ['policy', 'model-use', model.id],
    retry: false,
    queryFn: async () => {
      const allows = (view: { allowed: string[] }) => view.allowed.includes(model.id)
      const teams = access.personal ? [] : await call('teams.tree').catch(() => [])
      const [organization, own, blocked] = await Promise.all([
        call('policy.view', { agent: 'chat' }).then(allows),
        agent ? call('policy.view', { agent }).then(allows) : undefined,
        Promise.all(teams.map((team) => call('policy.view', { team: team.slug }).then((view) => (allows(view) ? '' : team.name), () => ''))),
      ])
      return { organization, own, blocked: blocked.filter(Boolean) }
    },
  })
  if (!who.data) return who.isError ? <Note>Who can use it is unavailable.</Note> : null
  const word = (allowed: boolean) => <span className="text-sm text-secondary">{allowed ? 'Allowed' : 'Blocked'}</span>
  return (
    <Section title="Who can use it" action={access.can('policy.manage') && <Button size="sm" onClick={() => navigate('settings', { section: 'model-policy' })}>Change in Model policy</Button>}>
      <Row label="Organization">{word(who.data.organization)}</Row>
      {who.data.own !== undefined && <Row label={agent === 'claude' ? 'Claude Code' : 'Codex'}>{word(who.data.own)}</Row>}
      {who.data.blocked.length > 0 && <Row label="Blocked for teams" hint={who.data.blocked.join(', ')} />}
    </Section>
  )
}
