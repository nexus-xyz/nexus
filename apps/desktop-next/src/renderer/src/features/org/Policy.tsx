import { useQuery, useQueryClient } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { useState } from 'react'
import { AskAdmin, confirm, FormRow, Loaded, Note, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button, Input, Select, Textarea } from '@/ui'
import type { Team } from '@shared/rest/teams'
import type { Agent, Model, PolicyView, Target } from '@shared/rest/policy'
import { Controls } from './PolicyControls'
import { differs, lines, modeOf, ruleOf, type Mode } from './policyWords'

const AGENTS: { agent: Agent; title: string; line?: string; surface?: string }[] = [
  { agent: 'chat', title: 'Organization', line: 'A model that any policy blocks stays blocked, even if another policy allows it.' },
  { agent: 'claude', title: 'Claude Code', line: 'Claude Code uses a Haiku model in the background, so keep one allowed.', surface: 'anthropic_messages' },
  { agent: 'codex', title: 'Codex', surface: 'openai_responses' },
]

/** A team's parents, nearest last, from the flat tree. */
const above = (teams: Team[], slug: string) => {
  const at = teams.findIndex((t) => t.slug === slug)
  const found: Team[] = []
  let depth = teams[at]?.depth ?? 0
  for (let i = at - 1; i >= 0 && depth > 0; i--)
    if (teams[i]!.depth < depth) {
      found.unshift(teams[i]!)
      depth = teams[i]!.depth
    }
  return found
}

export function Policy() {
  const access = useAccess()
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false, enabled: !access.personal })
  const [scope, setScope] = useState('org')
  return (
    <>
      {!access.can('policy.manage') && (
        <Note>
          Only organization admins can change this. You can read it and test it. <AskAdmin message="Could you change which models we can use in Nexus?" />
        </Note>
      )}
      {!!teams.data?.length && (
        <div className="mb-6">
          <Select label="Policy for" value={scope} onValueChange={setScope} options={[{ value: 'org', label: 'Organization' }, ...teams.data.map((t) => ({ value: t.slug, label: `Team ${t.name}` }))]} />
        </div>
      )}
      <Scope key={scope} team={scope === 'org' ? undefined : scope} />
    </>
  )
}

/** The organization's rules, or one team's: the rules, the temporary controls and the tester. */
export function Scope({ team }: { team?: string }) {
  const access = useAccess()
  const models = useQuery({ queryKey: ['models'], queryFn: () => call('policy.models') })
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false, enabled: !!team })
  const parents = team ? above(teams.data ?? [], team) : []
  const leads = !!team && access.teams.some((mine) => mine.lead && (mine.slug === team || parents.some((p) => p.slug === mine.slug)))
  const manage = access.can('policy.manage')
  const change = team ? manage || leads : manage || access.can('org.settings')
  const canSet = team ? manage || leads : manage
  return (
    <>
      <Loaded query={models} what="the model catalog">
        {(catalog) =>
          team ? (
            <Card
              target={{ team }}
              title="Allowed models"
              line={`Limited to the models that ${['the organization', ...parents.map((p) => p.name)].join(' and ')} ${parents.length ? 'allow' : 'allows'}.`}
              models={catalog}
              change={change}
            />
          ) : (
            AGENTS.map((a) => <Card key={a.agent} target={{ agent: a.agent }} title={a.title} line={a.line} models={catalog.filter((m) => !a.surface || m.surfaces.includes(a.surface))} change={change} />)
          )
        }
      </Loaded>
      <Controls team={team} canSet={canSet} canOverride={manage} models={models.data ?? []} />
      <Tester team={team} models={models.data ?? []} />
    </>
  )
}

interface CardProps {
  target: Target
  title: string
  line?: string
  models: Model[]
  change: boolean
}

function Card(props: CardProps) {
  const view = useQuery({ queryKey: ['policy', 'view', props.target], queryFn: () => call('policy.view', props.target) })
  const [saved, setSaved] = useState('')
  return (
    <Loaded query={view} what={`the ${props.title} policy`}>
      {(data) => <Editor key={JSON.stringify(data.rule)} {...props} view={data} saved={saved} setSaved={setSaved} />}
    </Loaded>
  )
}

function Editor({ target, title, line, models, change, view, saved, setSaved }: CardProps & { view: PolicyView; saved: string; setSaved(text: string): void }) {
  const client = useQueryClient()
  // A team has one rule, with the default for sessions of the Chat kind.
  const agent: Agent = 'agent' in target ? target.agent : 'chat'
  const known = (id: string) => models.some((m) => m.id === id)
  const stored = modeOf(view.allow, view.deny, known)
  const [mode, setMode] = useState<Mode>(stored)
  const [editing, setEditing] = useState(false)
  const [picked, setPicked] = useState(stored === 'except' ? view.deny : view.allow)
  const [allow, setAllow] = useState(view.allow.join(', '))
  const [deny, setDeny] = useState(view.deny.join(', '))
  const [model, setModel] = useState(view.defaults[agent] ?? '')
  const draft =
    mode === 'patterns'
      ? { allow: lines(allow), deny: lines(deny), defaultModel: model, only: false }
      : { allow: mode === 'only' ? picked : [], deny: mode === 'except' ? picked : [], defaultModel: model, only: mode === 'only' }
  const changed = differs(view, agent, draft)
  const nameOf = (id: string) => models.find((m) => m.id === id)?.name ?? id
  const wildcards = [...new Set(models.map((m) => `${m.provider}/*`))]
  const addable = [...wildcards, ...models.map((m) => m.id)].filter((id) => !picked.includes(id))
  const runs = view.effective[agent]
  const review = () =>
    confirm({
      title: 'Review changes',
      body: `Applies to ${'agent' in target ? title : 'this team'}. Allowed patterns: ${draft.allow.join(', ') || (draft.only ? 'none' : 'every model')}. Blocked patterns: ${draft.deny.join(', ') || 'none'}. Default model: ${model ? nameOf(model) : 'inherited'}.`,
      action: 'Apply changes',
      run: async () => {
        const next = await call('policy.save', { ...target, rule: ruleOf(view, agent, draft) })
        setSaved([`Saved. ${next.allowed.length} supported ${next.allowed.length === 1 ? 'model' : 'models'} allowed here.`, ...next.notes].join(' '))
        await client.invalidateQueries({ queryKey: ['policy'] })
      },
    })
  return (
    <Section title={title} foot={line} anchor={'agent' in target ? `rules-${agent}` : 'rules'} action={<Badge>{view.migrated ? 'From the agent policy' : view.custom ? 'Custom' : 'Inherited'}</Badge>}>
      <Row label="Models" hint={[`${view.allowed.length} allowed`, runs && `Auto uses ${nameOf(runs)}`].filter(Boolean).join(' · ')}>
        <Select
          label={`${title}: which models`}
          value={mode}
          disabled={!change}
          onValueChange={(v) => {
            const next = v as Mode
            if (next === 'patterns') {
              setAllow(draft.allow.join(', '))
              setDeny(draft.deny.join(', '))
            } else if (mode === 'patterns' || next === 'all') setPicked([])
            setMode(next)
          }}
          options={[
            { value: 'all', label: 'All models' },
            { value: 'only', label: 'Only these…' },
            { value: 'except', label: 'All except…' },
            { value: 'patterns', label: 'Patterns' },
          ]}
        />
      </Row>
      {(mode === 'only' || mode === 'except') && (
        <div className="flex flex-wrap items-center gap-2 py-3">
          {picked.map((id) => (
            <Button key={id} size="sm" icon={X} disabled={!change} aria-label={`Remove ${nameOf(id)}`} onClick={() => setPicked(picked.filter((p) => p !== id))}>
              {nameOf(id)}
            </Button>
          ))}
          {!picked.length && <span className="text-sm text-muted-foreground">{mode === 'only' ? 'No models added, so nothing is allowed.' : 'No models are blocked.'}</span>}
          {change && <Select label={`${title}: add a model`} value={undefined} placeholder="Add model" onValueChange={(id) => setPicked([...picked, id])} options={addable.map((id) => ({ value: id, label: nameOf(id) }))} />}
        </div>
      )}
      {mode === 'patterns' && !editing && (
        <Row
          label="Patterns"
          hint={
            <span className="selectable break-all">
              Allowed: {allow ? <span className="font-hint">{allow}</span> : 'inherited'}
              <span className="block">Blocked: {deny ? <span className="font-hint">{deny}</span> : 'nothing'}</span>
            </span>
          }
        >
          {change && (
            <Button size="sm" aria-label={`Edit the patterns of ${title}`} onClick={() => setEditing(true)}>
              Edit
            </Button>
          )}
        </Row>
      )}
      {mode === 'patterns' && editing && (
        <>
          <FormRow label="Allow" hint="Separate with commas, such as anthropic/*. Leave empty to inherit.">
            {(id) => <Textarea id={id} aria-label={`${title}: allow`} value={allow} readOnly={!change} onChange={(e) => setAllow(e.target.value)} className="font-hint text-sm" />}
          </FormRow>
          <FormRow label="Block" hint="A blocked model stays blocked, even if it is also allowed.">
            {(id) => <Textarea id={id} aria-label={`${title}: block`} value={deny} readOnly={!change} onChange={(e) => setDeny(e.target.value)} className="font-hint text-sm" />}
          </FormRow>
        </>
      )}
      <Row label="Default model" anchor="default-model">
        <Select
          label={`${title}: default model`}
          value={model || 'inherit'}
          disabled={!change}
          onValueChange={(v) => setModel(v === 'inherit' ? '' : v)}
          options={[{ value: 'inherit', label: runs && !model ? `Inherited (${nameOf(runs)})` : 'Inherited' }, ...models.map((m) => ({ value: m.id, label: m.name }))]}
        />
      </Row>
      {change && (changed || saved) && (
        <div className="flex flex-wrap items-center justify-end gap-2 py-3">
          <span role="status" className="flex-1 text-sm text-muted-foreground">
            {changed ? '' : saved}
          </span>
          {changed && (
            <>
              <Button
                onClick={() => {
                  setMode(stored)
                  setPicked(stored === 'except' ? view.deny : view.allow)
                  setAllow(view.allow.join(', '))
                  setDeny(view.deny.join(', '))
                  setModel(view.defaults[agent] ?? '')
                }}
              >
                Discard
              </Button>
              <Button variant="primary" onClick={review}>
                Review changes
              </Button>
            </>
          )}
        </div>
      )}
    </Section>
  )
}

function Tester({ team, models }: { team?: string; models: Model[] }) {
  const access = useAccess()
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false, enabled: !team && access.can('policy.manage') })
  const [model, setModel] = useState('nexus/auto')
  const [person, setPerson] = useState('me')
  const [agent, setAgent] = useState<Agent>('chat')
  const [asked, setAsked] = useState<{ model: string; team?: string; as?: string; agent?: Agent }>()
  const answer = useQuery({ queryKey: ['policy', 'test', asked], queryFn: () => call('policy.test', asked!), enabled: !!asked, staleTime: 0 })
  return (
    <Section title={team ? 'Test in this team' : 'Test a model'} anchor="test">
      <form
        className="flex flex-wrap items-center gap-2 py-3"
        onSubmit={(e) => {
          e.preventDefault()
          const next = { model: model.trim(), ...(team ? { team } : person !== 'me' && { as: person }), ...(agent !== 'chat' && { agent }) }
          if (JSON.stringify(next) === JSON.stringify(asked)) void answer.refetch()
          else setAsked(next)
        }}
      >
        {!team && <Select label="Who" value={person} onValueChange={setPerson} options={[{ value: 'me', label: 'You' }, ...(members.data ?? []).map((m) => ({ value: m.userId, label: m.name || m.email }))]} />}
        <Input aria-label="Model to test" list="policy-models" value={model} onChange={(e) => setModel(e.target.value)} className="min-w-52 flex-1 font-hint" />
        <datalist id="policy-models">
          {['nexus/auto', ...models.map((m) => m.id)].map((id) => (
            <option key={id} value={id} />
          ))}
        </datalist>
        <Select label="In" value={agent} onValueChange={(v) => setAgent(v as Agent)} options={[{ value: 'chat', label: 'Nexus' }, { value: 'claude', label: 'Claude Code' }, { value: 'codex', label: 'Codex' }]} />
        <Button type="submit" disabled={!model.trim()} loading={answer.isFetching}>
          Test
        </Button>
      </form>
      {asked && answer.data && (
        <Row label={<span className="font-hint text-sm">{answer.data.model}</span>} hint={[answer.data.reason, answer.data.rule && `From ${answer.data.rule}`, ...answer.data.warnings].filter(Boolean).join(' · ')}>
          <Badge tone={answer.data.allowed ? 'success' : 'danger'}>{answer.data.allowed ? 'Allowed' : 'Blocked'}</Badge>
        </Row>
      )}
      {asked && answer.error && <Row label={<span className="text-destructive">{answer.error.message}</span>} />}
    </Section>
  )
}
