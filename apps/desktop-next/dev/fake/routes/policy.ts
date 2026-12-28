import { part, Refused, type Request, type Routes } from '../routes'

const model = (id: string, name: string, context: number, input: string, output: string, description: string, ...surfaces: string[]) => ({ id, name, provider: id.split('/')[0], context_window: context, max_output_tokens: context / 8, pricing: { input: Number(input), output: Number(output) }, note: description, surfaces, ...(!id.startsWith('openai') && { web_search_usd: 0.01 }), allowed: !id.startsWith('xai') })
/** One of each other maker, for the world that lists them all. */
const MAKERS = [
  ['moonshot/kimi-k3.1-pro', 'Kimi K3.1 Pro'],
  ['zai/glm-5.4', 'GLM 5.4'],
  ['deepseek/deepseek-v4.1-flash', 'DeepSeek V4.1 Flash'],
  ['alibaba/qwen3.8-27b', 'Qwen3.8 27B'],
  ['google/gemini-4-carbon', 'Gemini 4 Carbon'],
  ['meta/muse-glimmer-30b', 'Muse Glimmer 30B'],
  ['mistral/mistral-nemo-instruct-2407', 'Mistral Nemo'],
  ['nvidia/nvidia-nemotron-3-ultra-550b-a55b', 'Nemotron 3 Ultra'],
  ['amazon/ergo-1.0-us', 'Amazon Ergo 1.0 (US)'],
  ['tencent/hy4', 'Hy4'],
  ['inclusionai/ling-3.2-flash', 'Ling 3.2 Flash'],
  ['thinkingmachines/inkling-2-small', 'Inkling 2 Small'],
  ['ibm/granite-5-small', 'Granite 5 Small'],
].map(([id, name]) => model(id!, name!, 256_000, '1', '4', 'Open weights.'))
/** Of which the catalog has a newer one, for the world that asks. */
const OLDER = [model('anthropic/claude-opus-5-5', 'Claude Opus 5.5', 1_000_000, '5', '25', 'The Opus before.', 'anthropic_messages'), model('anthropic/claude-sonnet-5', 'Claude Sonnet 5', 1_000_000, '3', '15', 'The Sonnet before.', 'anthropic_messages')]
const MODELS = [
  model('anthropic/claude-opus-5-6', 'Claude Opus 5.6', 1_000_000, '5', '25', 'The strongest Claude, for long and hard work.', 'anthropic_messages'),
  model('anthropic/claude-sonnet-5-6', 'Claude Sonnet 5.6', 1_000_000, '3', '15', 'Fast and capable, for everyday work.', 'anthropic_messages'),
  model('openai/gpt-5-codex', 'GPT-5 Codex', 400_000, '1.25', '10', 'For code.', 'openai_responses'),
  model('xai/grok-5', 'Grok 5', 256_000, '3', '15', 'From xAI.'),
]

type Rule = { allow?: string[]; deny?: string[]; defaults?: Record<string, string> }
type Rules = Record<string, Rule>
const make = (): Rules => ({ organization: { allow: ['anthropic/*', 'openai/*'], deny: ['openai/gpt-4*'], defaults: { chat: 'anthropic/claude-sonnet-5-6' } } })
const rules = ({ world }: Request) => part(world, 'policy', make)

const matches = (pattern: string, id: string) => (pattern.endsWith('*') ? id.startsWith(pattern.slice(0, -1)) : pattern === id)
const lets = (rule: Rule | undefined, id: string) => !rule || ((!rule.allow || rule.allow.some((p) => matches(p, id))) && !rule.deny?.some((p) => matches(p, id)))

function view(all: Rules, key: string) {
  const rule = all[key] ?? {}
  const allowed = MODELS.filter((m) => lets(all.organization, m.id) && lets(rule, m.id)).map((m) => m.id)
  return { rule, custom: !!all[key], migrated: false, effective: { allowed, defaults: { chat: { model: rule.defaults?.chat ?? all.organization?.defaults?.chat }, claude: { model: rule.defaults?.claude ?? 'anthropic/claude-sonnet-5-6' }, codex: { model: rule.defaults?.codex ?? 'openai/gpt-5-codex' } } }, notes: [] }
}
function save(request: Request, key: string) {
  const all = rules(request)
  const rule = request.body as Rule
  for (const [kind, id] of Object.entries(rule.defaults ?? {})) if (!lets(rule, id)) throw new Refused(422, 'default_not_allowed', `The default model for ${kind} is not allowed by this rule.`)
  all[key] = rule
  return view(all, key)
}

/** Bots and meeting notes, for the organization (`''`) or a team. */
const botRules = ({ world, query }: Request) => part(world, `botRules:${query.get('team') ?? ''}`, () => ({ enabled: true, trustCap: 'replies', crossOwnerMessaging: false }))
const meetingRules = ({ world, query }: Request) => part(world, `meetingRules:${query.get('team') ?? ''}`, () => ({ enabled: true, externalGuests: 'allowed', askBeforeExternals: true }))

interface Control {
  id: string
  kind: string
  subjectLevel: string
  subject: string
  models: string[]
  reason: string
  createdBy: string
  expiresAt: string
  team: string
}
const controls = ({ world }: Request) => part(world, 'controls', () => [] as Control[])
function add(request: Request, team: string) {
  const { kind, level, subject, models, reason, expiresAt } = request.body as { kind?: string; level?: string; subject?: string; models?: string[]; reason?: string; expiresAt?: string }
  const bad = (message: string) => new Refused(400, 'bad_request', message)
  if (!['pause', 'limit', 'override'].includes(kind ?? '')) throw bad('kind is required.')
  if (!['organization', 'team', 'person', 'key'].includes(level ?? '') || (team && level === 'organization')) throw bad('level is wrong.')
  if (level !== 'organization' && !subject) throw bad('subject is required.')
  if (!reason) throw bad('reason is required.')
  if (!expiresAt || !(Date.parse(expiresAt) > Date.now())) throw bad('expiresAt must be in the future.')
  if (kind !== 'pause' && !models?.length) throw bad('models are required.')
  const all = controls(request)
  all.push({ id: `ctl_${all.length + 1}`, kind: kind!, subjectLevel: level!, subject: subject ?? '', models: models ?? [], reason, createdBy: 'u_sam', expiresAt, team })
}
function end(request: Request) {
  const all = controls(request)
  const at = all.findIndex((c) => c.id === request.params.id)
  if (at < 0) throw new Refused(404, 'not_found', 'No such control.')
  all.splice(at, 1)
}

export default {
  'GET /v1/policies/organization': (r) => view(rules(r), 'organization'),
  'PUT /v1/policies/organization': (r) => save(r, 'organization'),
  'GET /v1/policies/agents/:agent': (r) => view(rules(r), r.params.agent!),
  'PUT /v1/policies/agents/:agent': (r) => save(r, r.params.agent!),
  'GET /v1/policies/teams/:slug': (r) => view(rules(r), `team:${r.params.slug}`),
  'PUT /v1/policies/teams/:slug': (r) => save(r, `team:${r.params.slug}`),
  'GET /v1/policies/bots': botRules,
  'PUT /v1/policies/bots': (r) => Object.assign(botRules(r), r.body),
  'GET /v1/policies/meetings': meetingRules,
  'PUT /v1/policies/meetings': (r) => Object.assign(meetingRules(r), r.body),
  'GET /v1/policies/controls': (r) => ({ controls: controls(r) }),
  'POST /v1/policies/controls': (r) => add(r, ''),
  'DELETE /v1/policies/controls/:id': end,
  'GET /v1/policies/teams/:slug/controls': (r) => ({ controls: controls(r).filter((c) => c.team === r.params.slug) }),
  'POST /v1/policies/teams/:slug/controls': (r) => add(r, r.params.slug!),
  'DELETE /v1/policies/teams/:slug/controls/:id': end,
  'POST /v1/policies/test': (r) => {
    const { model: asked, team, agent } = r.body as { model?: string; team?: string; agent?: string }
    if (!asked) throw new Refused(400, 'bad_request', 'model is required.')
    const all = rules(r)
    const id = asked === 'nexus/auto' ? view(all, agent ?? 'organization').effective.defaults.chat.model! : asked
    const paused = controls(r).find((c) => c.kind === 'pause' && (!c.team || c.team === team))
    if (paused) return { allowed: false, requested: asked, reason: paused.reason, rule: { level: paused.subjectLevel, subject: paused.subject } }
    const denied = [['organization', all.organization], [agent, all[agent ?? '']], [`team`, all[`team:${team}`]]].find(([, rule]) => rule && !lets(rule as Rule, id))
    if (!denied) return { allowed: true, requested: asked, model: id, rule: { level: 'none' } }
    const pattern = (denied[1] as Rule).deny?.find((p) => matches(p, id))
    return { allowed: false, requested: asked, rule: { level: denied[0], subject: denied[0] === 'team' ? team : undefined, list: pattern ? 'deny' : 'allow', pattern } }
  },
  'GET /v1/models': ({ world }) => ({ data: [...MODELS, ...(world.rest?.olderModels ? OLDER : []), ...(world.rest?.allMakers ? MAKERS : [])] }),
} satisfies Routes
